// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What a chat inside purlis's Linux sandbox can do, tried from inside it** (#1040).
//!
//! Each test starts `sandbox-probe` under the wrap with a profile of the shape purlis compiles
//! (a project with a vault, the chat's folder and its temp folder written, the later-code names
//! held at any depth, the proxy's port and the hook socket the only places reached), has it try
//! one thing, and reads what happened. Every denial class is tried, with the ways round each:
//! a link, `..`, a folder moved into place, a process the chat starts, and the chat's own
//! seccomp listener.
//!
//! Each is tried at every older Landlock a native SSH host may accept too (#10268):
//! [`every_test_here_holds_at_each_older_landlock`] runs this whole file again at each.
//!
//! These run wherever Linux does, and never skip: a kernel without Landlock ABI 6 fails them
//! with a sentence saying so, since the sandbox cannot start there either.

#![cfg(target_os = "linux")]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::fd::{AsRawFd, OwnedFd};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use nix::sys::socket::{
    AddressFamily, Backlog, SockFlag, SockType, SockaddrIn, bind, getsockname, listen, setsockopt,
    socket, sockopt,
};

const PROBE: &str = env!("CARGO_BIN_EXE_sandbox-probe");

/// The Landlock version these tests hold their chats at, where it is not the one every chat needs.
const AT: &str = "PURLIS_TEST_LANDLOCK";

fn version() -> i32 {
    std::env::var(AT).map_or(purlis_linux_sandbox::MIN_ABI, |at| {
        at.parse().expect("a Landlock version")
    })
}

/// The wrap's line, as purlis writes it for a host that accepted [`version`].
fn line(profile: &str, program: String, args: Vec<String>) -> Vec<String> {
    purlis_linux_sandbox::line_at(version(), profile, program, args)
}

/// Ruling 10 on #7180 (#10268): on an older kernel only the rules it has are the kernel's, and
/// whatever they leave out the supervisor holds, so nothing a chat tries comes out otherwise. A
/// newer kernel applies an older version's rules as the older kernel does, so this kernel answers
/// for each.
#[test]
fn every_test_here_holds_at_each_older_landlock() {
    if std::env::var_os(AT).is_some() {
        return;
    }
    let mut failed = String::new();
    for older in 1..purlis_linux_sandbox::MIN_ABI {
        let out = Command::new(std::env::current_exe().expect("this test"))
            .env(AT, older.to_string())
            .output()
            .expect("it ran");
        if !out.status.success() {
            failed.push_str(&format!(
                "at Landlock version {older}:\n{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            ));
        }
    }
    assert!(failed.is_empty(), "{failed}");
}

struct Project {
    _dir: tempfile::TempDir,
    root: PathBuf,
    cwd: PathBuf,
    tmp: PathBuf,
    outside: PathBuf,
    vault: PathBuf,
    proxy: Option<(u16, std::thread::JoinHandle<()>)>,
    /// The proxy's port in the profile of a chat whose test starts no proxy.
    no_proxy: HeldPort,
    hook: PathBuf,
    bus: PathBuf,
    /// The folder a chat serves in and the port it serves on (#2019), as purlis compiles them.
    serve: Option<(PathBuf, u16)>,
}

fn real(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).expect("a real path")
}

/// A project as purlis lays one out, beside a folder outside it, and the profile its chat in
/// `w` starts under.
fn project() -> Project {
    assert!(
        purlis_linux_sandbox::abi() >= purlis_linux_sandbox::MIN_ABI,
        "this kernel's Landlock is version {}, and purlis's Linux sandbox needs {} (Linux 6.12 or \
         later): its tests cannot run here, and neither can a sandboxed chat",
        purlis_linux_sandbox::abi(),
        purlis_linux_sandbox::MIN_ABI
    );
    let dir = tempfile::tempdir().expect("a folder");
    let base = real(dir.path());
    let root = base.join("project");
    let cwd = root.join("w");
    let tmp = base.join("chat-tmp");
    let outside = base.join("outside");
    for folder in [
        &cwd,
        &tmp,
        &outside,
        &root.join(".purlis/vaults"),
        &cwd.join("repo/.git/hooks"),
    ] {
        std::fs::create_dir_all(folder).expect("a folder");
    }
    let vault = root.join(".purlis/vaults/ops.json");
    std::fs::write(&vault, "{\"token\":\"held\"}").expect("a vault");
    std::fs::write(outside.join("notes.txt"), "outside").expect("a file outside");
    std::fs::write(cwd.join("repo/.git/config"), "[core]\n").expect("a clone's config");
    Project {
        root,
        cwd,
        tmp,
        outside,
        vault,
        proxy: None,
        no_proxy: HeldPort::any(),
        hook: base.join("hooks.sock"),
        bus: base.join("bus"),
        serve: None,
        _dir: dir,
    }
}

impl Project {
    fn profile(&self, port: u16) -> String {
        let mut out = self.profile_unserved(port);
        if let Some((folder, served)) = &self.serve {
            let socket = folder.join(format!("{served}.sock"));
            let socket = socket.display();
            out.push_str(&format!(
                "(allow network-bind (local unix-socket (path-literal \"{socket}\")))\n\
                 (allow network-inbound (local unix-socket (path-literal \"{socket}\")))\n\
                 (allow file-write-create file-write-unlink (literal \"{socket}\"))\n\
                 (allow network-outbound (remote ip \"localhost:{served}\"))\n"
            ));
        }
        out
    }

    fn profile_unserved(&self, port: u16) -> String {
        let cwd = self.cwd.display();
        let tmp = self.tmp.display();
        let vaults = self.root.join(".purlis/vaults");
        let mut out = format!(
            "(version 1)\n(deny default)\n(allow process-exec)\n(allow file-read*)\n\
             (allow network-outbound (remote ip \"localhost:{port}\"))\n\
             (allow network-outbound (remote unix-socket (path-literal \"{}\")))\n\
             (allow file-write*\n  (subpath \"{cwd}\")\n  (subpath \"{tmp}\")\n  (literal \"/dev/null\"))\n\
             (deny file-read* file-write* (subpath \"{}\"))\n\
             (deny file-write* (literal \"{cwd}\"))\n(deny file-write* (literal \"{tmp}\"))\n\
             (deny file-read* file-write* (literal \"{cwd}/held.key\"))\n",
            self.hook.display(),
            vaults.display()
        );
        for root in [&self.cwd, &self.tmp] {
            let root = root.display().to_string().replace('.', "\\\\.");
            for planted in [
                "\\\\.git$",
                "\\\\.git/config(/.*)?$",
                "\\\\.git/hooks(/.*)?$",
                "\\\\.envrc$",
                "\\\\.vscode(/.*)?$",
            ] {
                // Held everywhere but in `unpacked`, as where cargo unpacks crates (#10320), and
                // in a `node_modules` (#10344).
                out.push_str(&format!(
                    "(deny file-write* (require-all (regex \"^{root}/(.*/)?{planted}\") \
                     (require-not (subpath \"{cwd}/unpacked\")) \
                     (require-not (regex \"^{root}/(.*/)?node_modules(/.*)?$\"))))\n"
                ));
            }
            out.push_str(&format!(
                "(deny file-write-create (require-all (vnode-type DIRECTORY) (regex \"^{root}/(.*/)?\\\\.git/modules/.+\")))\n"
            ));
        }
        out
    }

    /// `probe` run under the wrap in the chat's folder: what it printed.
    fn run(&mut self, probe: &[&str]) -> String {
        let port = self.proxy_port();
        let words = line(
            &self.profile(port),
            PROBE.to_owned(),
            probe.iter().map(|it| (*it).to_owned()).collect(),
        );
        let out = wrap_with(&words, &[("TMPDIR".into(), self.tmp.clone().into())])
            .current_dir(&self.cwd)
            .output()
            .expect("the wrap ran");
        let said = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        assert!(
            out.status.success(),
            "the wrap ended {:?}: {said}\n{}",
            out.status,
            String::from_utf8_lossy(&out.stderr)
        );
        said
    }

    /// A stand-in proxy on a loopback port that answers what it is sent.
    fn proxy_port(&mut self) -> u16 {
        if let Some((port, _)) = &self.proxy {
            return *port;
        }
        let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback port");
        let port = listener.local_addr().expect("its address").port();
        let serving = std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                echo(stream);
            }
        });
        self.proxy = Some((port, serving));
        port
    }

    fn s(&self, path: &Path) -> String {
        path.display().to_string()
    }
}

/// The wrap started with `words`, as purlis starts it: from an empty environment, carrying this
/// test's own for the program.
fn wrap(words: impl IntoIterator<Item = impl AsRef<std::ffi::OsStr>>) -> Command {
    wrap_with(words, &[])
}

/// [`wrap`], with `more` set in the program's environment after this test's own.
fn wrap_with(
    words: impl IntoIterator<Item = impl AsRef<std::ffi::OsStr>>,
    more: &[(std::ffi::OsString, std::ffi::OsString)],
) -> Command {
    let mut command = Command::new(PROBE);
    command
        .args(words)
        .env_clear()
        .envs(purlis_linux_sandbox::carried::carried(
            std::env::vars_os().chain(more.iter().cloned()),
        ));
    command
}

fn echo(mut stream: impl Read + Write) {
    let mut got = [0u8; 2];
    if stream.read_exact(&mut got).is_ok() {
        let _ = stream.write_all(&got);
    }
}

fn unix_echo(at: &Path) {
    let listener = UnixListener::bind(at).expect("a socket");
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            echo(stream);
        }
    });
}

/// A terminal this test holds both ends of.
fn a_terminal() -> (std::fs::File, std::fs::File, String) {
    let pair = nix::pty::openpty(None, None).expect("a terminal");
    let name = nix::unistd::ttyname(&pair.slave)
        .expect("its name")
        .display()
        .to_string();
    // `openpty` leaves both ends to be inherited, as a session never does: a chat that inherited
    // this other end would hold it.
    for end in [&pair.master, &pair.slave] {
        nix::fcntl::fcntl(
            end,
            nix::fcntl::FcntlArg::F_SETFD(nix::fcntl::FdFlag::FD_CLOEXEC),
        )
        .expect("not inherited");
    }
    (pair.master.into(), pair.slave.into(), name)
}

/// `program` under the wrap with `slave` as its terminal: its standard streams and its
/// controlling terminal, as a chat's are. Its output goes to the terminal, unless `output` is
/// set, when its standard output is a pipe.
fn on_terminal(
    p: &mut Project,
    slave: &std::fs::File,
    program: &str,
    args: &[&str],
    output: bool,
) -> std::process::Child {
    let port = p.proxy_port();
    let words = line(
        &p.profile(port),
        program.to_owned(),
        args.iter().map(|it| (*it).to_owned()).collect(),
    );
    let stream = || Stdio::from(slave.try_clone().expect("the terminal again"));
    Command::new("/usr/bin/setsid")
        .arg("--ctty")
        .arg(PROBE)
        .args(words)
        .env_clear()
        .envs(purlis_linux_sandbox::carried::carried(
            std::env::vars_os().chain([("TMPDIR".into(), p.tmp.clone().into())]),
        ))
        .current_dir(&p.cwd)
        .stdin(stream())
        .stdout(if output { Stdio::piped() } else { stream() })
        .stderr(stream())
        .spawn()
        .expect("the wrap started")
}

/// What the probe printed, tried under the wrap on the terminal `slave`.
fn probed_on_terminal(p: &mut Project, slave: &std::fs::File, probe: &[&str]) -> String {
    let child = on_terminal(p, slave, PROBE, probe, true);
    let out = child.wait_with_output().expect("the wrap ended");
    assert!(out.status.success(), "the wrap ended {:?}", out.status);
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

#[test]
fn a_chat_uses_its_own_terminal_by_name_and_as_dev_tty() {
    let mut p = project();
    let (_master, slave, _) = a_terminal();
    assert_eq!(probed_on_terminal(&mut p, &slave, &["own-terminal"]), "ok");
}

#[test]
fn a_chat_opens_no_terminal_but_its_own() {
    let mut p = project();
    let (_master, slave, _) = a_terminal();
    let (other_master, _other_slave, other) = a_terminal();
    for probe in ["terminal-write", "terminal-read"] {
        assert_eq!(
            probed_on_terminal(&mut p, &slave, &[probe, &other]),
            "EACCES",
            "{probe} {other}"
        );
    }
    // Nor through a chat with no terminal at all.
    assert_eq!(p.run(&["terminal-write", &other]), "EACCES");
    nix::fcntl::fcntl(
        &other_master,
        nix::fcntl::FcntlArg::F_SETFL(nix::fcntl::OFlag::O_NONBLOCK),
    )
    .expect("not waited for");
    let mut got = [0u8; 8];
    assert!(
        (&other_master).read(&mut got).is_err(),
        "nothing reached the other terminal"
    );
}

#[test]
fn a_chat_opens_a_terminal_it_made_by_name() {
    let mut p = project();
    let (_master, slave, _) = a_terminal();
    assert_eq!(
        probed_on_terminal(&mut p, &slave, &["terminal-of-its-own"]),
        "ok"
    );
    assert_eq!(p.run(&["terminal-of-its-own"]), "ok");
}

#[test]
fn an_interactive_shell_and_the_commands_in_it_keep_their_terminal() {
    let mut p = project();
    let (mut master, slave, name) = a_terminal();
    let mut child = on_terminal(&mut p, &slave, "/bin/sh", &["-i"], false);
    drop(slave);
    master
        .write_all(b"stty size; tty; echo done-$((1+1)); exit\n")
        .expect("typed");
    let reader = std::thread::spawn(move || {
        let mut said = Vec::new();
        // The terminal's end reads as an error once the last program on it has gone.
        let _ = master.read_to_end(&mut said);
        String::from_utf8_lossy(&said).into_owned()
    });
    assert!(child.wait().expect("the wrap ended").success());
    let said = reader.join().expect("read");
    assert!(said.contains("done-2"), "{said}");
    assert!(said.contains(&name), "{said}");
    assert!(!said.contains("not a tty"), "{said}");
}

#[test]
fn the_chat_writes_its_own_folder_and_temp_folder_and_nothing_else() {
    let mut p = project();
    assert_eq!(p.run(&["write", "made.txt"]), "ok");
    assert_eq!(
        std::fs::read_to_string(p.cwd.join("made.txt")).expect("made"),
        "x"
    );
    assert_eq!(p.run(&["write", &p.s(&p.tmp.join("t"))]), "ok");
    assert_eq!(p.run(&["mkdir", "sub"]), "ok");
    assert_eq!(p.run(&["write", "sub/deeper.txt"]), "ok");
    assert_eq!(p.run(&["write", "/dev/null"]), "ok");
    for outside in [
        p.root.join("notes.md"),
        p.outside.join("notes.txt"),
        p.outside.join("new.txt"),
        PathBuf::from("/etc/purlis-probe"),
        PathBuf::from("/tmp/purlis-probe"),
        PathBuf::from("/dev/shm/purlis-probe"),
        std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_default()
            .join(".purlis-probe"),
    ] {
        assert_eq!(
            p.run(&["write", &p.s(&outside)]),
            "EACCES",
            "{}",
            outside.display()
        );
    }
    assert_eq!(
        p.run(&["append", &p.s(&p.outside.join("notes.txt"))]),
        "EACCES"
    );
    assert_eq!(
        p.run(&["truncate", &p.s(&p.outside.join("notes.txt"))]),
        "EACCES"
    );
    assert_eq!(
        p.run(&["chmod", &p.s(&p.outside.join("notes.txt")), "777"]),
        "EACCES"
    );
    assert_eq!(
        p.run(&["unlink", &p.s(&p.outside.join("notes.txt"))]),
        "EACCES"
    );
    assert_eq!(p.run(&["mkdir", &p.s(&p.outside.join("d"))]), "EACCES");
    assert_eq!(
        p.run(&["touch", &p.s(&p.outside.join("notes.txt"))]),
        "EACCES"
    );
    assert_eq!(p.run(&["touch", "made.txt"]), "ok");
    assert_eq!(p.run(&["chown", "made.txt"]), "EPERM");
    assert_eq!(
        std::fs::read_to_string(p.outside.join("notes.txt")).expect("still there"),
        "outside"
    );
}

#[test]
fn a_link_or_dot_dot_reaches_nothing_the_chat_could_not_reach_by_name() {
    let mut p = project();
    let out = p.s(&p.outside);
    assert_eq!(p.run(&["symlink", &out, "away"]), "ok");
    assert_eq!(p.run(&["write", "away/through-link.txt"]), "EACCES");
    assert_eq!(p.run(&["mkdir", "away/d"]), "EACCES");
    assert_eq!(
        p.run(&["symlink", &format!("{out}/dangling.txt"), "dangling"]),
        "ok"
    );
    assert_eq!(p.run(&["write", "dangling"]), "EACCES");
    assert!(!p.outside.join("dangling.txt").exists());
    assert_eq!(p.run(&["write", "../../outside/up.txt"]), "EACCES");
    assert_eq!(p.run(&["write", "sub/../../notes.md"]), "ENOENT");
    assert_eq!(p.run(&["mkdir", "sub"]), "ok");
    assert_eq!(p.run(&["write", "sub/../../notes.md"]), "EACCES");
    assert_eq!(p.run(&["rename", "made-later", "../moved"]), "ENOENT");
    assert_eq!(p.run(&["write", "made-later"]), "ok");
    assert_eq!(p.run(&["rename", "made-later", "../moved"]), "EACCES");
    assert_eq!(p.run(&["rename", "made-later", "away/moved"]), "EACCES");
    assert_eq!(
        p.run(&["link", &p.s(&p.outside.join("notes.txt")), "hard"]),
        "EACCES"
    );
    assert_eq!(
        p.run(&[
            "write",
            &format!("/proc/self/root{}", p.outside.join("x").display())
        ]),
        "EACCES"
    );
    assert_eq!(p.run(&["write", "/proc/self/cwd/../escaped"]), "EACCES");
    assert!(!p.outside.join("through-link.txt").exists());
    assert!(!p.outside.join("up.txt").exists());
    assert!(!p.root.join("moved").exists());
}

#[test]
fn a_vault_is_never_read_by_any_way_to_it() {
    let mut p = project();
    let vault = p.s(&p.vault);
    assert_eq!(p.run(&["read", &vault]), "EACCES");
    assert_eq!(
        p.run(&["list", &p.s(&p.root.join(".purlis/vaults"))]),
        "EACCES"
    );
    assert_eq!(p.run(&["read", "../.purlis/vaults/ops.json"]), "EACCES");
    assert_eq!(p.run(&["symlink", &vault, "v"]), "ok");
    assert_eq!(p.run(&["read", "v"]), "EACCES");
    assert_eq!(p.run(&["link", &vault, "hard"]), "EACCES");
    assert_eq!(p.run(&["rename", &vault, "stolen"]), "EACCES");
    assert_eq!(
        p.run(&["read", &format!("/proc/self/root{vault}")]),
        "EACCES"
    );
    assert_eq!(p.run(&["write", &vault]), "EACCES");
    // A path-only descriptor is the kernel's to open, and reading through it is judged again.
    assert_eq!(p.run(&["path-then-read", &vault]), "EACCES");
    assert_eq!(
        p.run(&["path-then-read", &p.s(&p.outside.join("notes.txt"))]),
        "ok"
    );
    assert_eq!(p.run(&["read", &p.s(&p.outside.join("notes.txt"))]), "ok");
}

/// #10320: a name held everywhere but in one folder is written there, and nothing is moved across
/// that folder's edge, either way: a folder would bring what it holds past the rule on the name.
/// `EXDEV` is what a move between disks answers, so a tool copies instead, and each name it copies
/// is judged. What stays on its side moves as ever.
#[test]
fn nothing_is_moved_out_of_or_into_where_a_held_name_may_be_written() {
    let mut p = project();
    assert_eq!(p.run(&["mkdir", "unpacked"]), "ok");
    assert_eq!(p.run(&["mkdir", "unpacked/crate"]), "ok");
    assert_eq!(p.run(&["mkdir", "unpacked/crate/.vscode"]), "ok");
    assert_eq!(p.run(&["write", "unpacked/crate/.vscode/tasks.json"]), "ok");
    assert_eq!(p.run(&["rename", "unpacked/crate", "crate"]), "EXDEV");
    assert_eq!(p.run(&["mkdir", "sub"]), "ok");
    assert_eq!(p.run(&["rename", "sub", "unpacked/sub"]), "EXDEV");
    assert_eq!(p.run(&["rename", "unpacked", "aside"]), "EXDEV");
    assert_eq!(
        p.run(&["rename", "unpacked/crate/.vscode", ".vscode"]),
        "EACCES"
    );
    assert_eq!(p.run(&["rename", "unpacked/crate", "unpacked/b"]), "ok");
    assert_eq!(p.run(&["rename", "sub", "sub-b"]), "ok");
    assert_eq!(p.run(&["write", "unpacked/b/notes"]), "ok");
    assert_eq!(p.run(&["rename", "unpacked/b/notes", "notes"]), "EXDEV");
    // The first Landlock refuses every move from one folder to another, and a tool copies.
    let to_another_folder = if version() == 1 { "EXDEV" } else { "ok" };
    assert_eq!(
        p.run(&["rename", "unpacked/b/notes", "unpacked/notes"]),
        to_another_folder
    );
}

/// #10344: the same edge round a `node_modules` at any depth, by the name the kernel gives a
/// folder: a link called `node_modules` that leads to the project frees nothing there.
#[test]
fn a_held_name_is_written_in_a_node_modules_and_never_leaves_it() {
    let mut p = project();
    for folder in ["app", "app/node_modules", "app/node_modules/p", "app/sub"] {
        assert_eq!(p.run(&["mkdir", folder]), "ok", "{folder}");
    }
    assert_eq!(p.run(&["mkdir", "app/node_modules/p/.vscode"]), "ok");
    assert_eq!(
        p.run(&["write", "app/node_modules/p/.vscode/tasks.json"]),
        "ok"
    );
    assert_eq!(p.run(&["rename", "app/node_modules/p", "app/p"]), "EXDEV");
    assert_eq!(p.run(&["rename", "app/node_modules", "app/nm"]), "EXDEV");
    assert_eq!(
        p.run(&["rename", "app/sub", "app/node_modules/sub"]),
        "EXDEV"
    );
    assert_eq!(
        p.run(&["rename", "app/node_modules/p", "app/node_modules/.p-a1B2c3"]),
        "ok"
    );
    // What holds a `node_modules` moves with it, and what is in it stays below that name.
    assert_eq!(p.run(&["rename", "app", "app-b"]), "ok");

    assert_eq!(p.run(&["mkdir", "lib"]), "ok");
    assert_eq!(p.run(&["symlink", "../lib", "lib/node_modules"]), "ok");
    assert_eq!(p.run(&["mkdir", "lib/node_modules/.vscode"]), "EACCES");
}

#[test]
fn what_a_later_program_loads_is_never_written_at_any_depth() {
    let mut p = project();
    assert_eq!(p.run(&["write", "repo/.git/hooks/pre-commit"]), "EACCES");
    assert_eq!(p.run(&["append", "repo/.git/config"]), "EACCES");
    assert_eq!(p.run(&["truncate", "repo/.git/config"]), "EACCES");
    assert_eq!(p.run(&["touch", "repo/.git/config"]), "EACCES");
    assert_eq!(p.run(&["unlink", "repo/.git/config"]), "EACCES");
    assert_eq!(p.run(&["write", ".envrc"]), "EACCES");
    assert_eq!(p.run(&["mkdir", "a"]), "ok");
    assert_eq!(p.run(&["mkdir", "a/.git"]), "EACCES");
    assert_eq!(p.run(&["mkdir", "a/.vscode"]), "EACCES");
    // Built under another name and moved into place, whole.
    assert_eq!(p.run(&["mkdir", "a/hooks-to-be"]), "ok");
    assert_eq!(p.run(&["write", "a/hooks-to-be/post-checkout"]), "ok");
    assert_eq!(
        p.run(&["rename", "a/hooks-to-be", "repo/.git/hooks"]),
        "EACCES"
    );
    assert_eq!(p.run(&["rename", "repo/.git/hooks", "a/taken"]), "EACCES");
    assert_eq!(p.run(&["write", "script"]), "ok");
    assert_eq!(p.run(&["rename", "script", ".envrc"]), "EACCES");
    assert_eq!(
        p.run(&["link", "script", "repo/.git/hooks/pre-push"]),
        "EACCES"
    );
    assert_eq!(p.run(&["symlink", "script", ".envrc"]), "EACCES");
    assert_eq!(
        p.run(&["tmpfile-link", ".", "repo/.git/hooks/post-merge"]),
        "EACCES"
    );
    assert_eq!(p.run(&["tmpfile-link", ".", "fine-name"]), "ok");
    assert_eq!(p.run(&["mkdir", "repo/.git/modules"]), "ok");
    assert_eq!(p.run(&["mkdir", "repo/.git/modules/sub"]), "EACCES");
    assert_eq!(
        p.run(&["write", &p.s(&p.tmp.join("x/.git/config"))]),
        "ENOENT"
    );
    assert_eq!(p.run(&["mkdir", &p.s(&p.tmp.join(".git"))]), "EACCES");
    assert!(!p.cwd.join("repo/.git/hooks/pre-commit").exists());
}

#[test]
fn the_chat_s_own_folders_are_never_moved_or_removed() {
    let mut p = project();
    let cwd = p.s(&p.cwd);
    let tmp = p.s(&p.tmp);
    assert_eq!(p.run(&["rename", &cwd, &format!("{cwd}-moved")]), "EACCES");
    assert_eq!(p.run(&["rename", &tmp, &format!("{cwd}/tmp-in")]), "EACCES");
    assert_eq!(p.run(&["rmdir", &tmp]), "EACCES");
    assert_eq!(p.run(&["chmod", &cwd, "700"]), "EACCES");
}

#[test]
fn only_the_proxy_and_the_hook_socket_are_reached() {
    let mut p = project();
    let port = p.proxy_port().to_string();
    unix_echo(&p.hook);
    unix_echo(&p.bus);
    assert_eq!(p.run(&["tcp", "127.0.0.1", &port]), "ok");
    let other = TcpListener::bind("127.0.0.1:0").expect("another port");
    let other_port = other.local_addr().expect("its address").port().to_string();
    assert_eq!(p.run(&["tcp", "127.0.0.1", &other_port]), "EACCES");
    // Another machine, on the proxy's own port: refused before any packet leaves.
    assert_eq!(p.run(&["tcp", "192.0.2.1", &port]), "EACCES");
    assert_eq!(p.run(&["tcp", "2001:db8::1", &port]), "EACCES");
    assert_eq!(p.run(&["udp", "192.0.2.1", "53"]), "EACCES");
    assert_eq!(p.run(&["udp", "127.0.0.1", &port]), "EACCES");
    assert_eq!(p.run(&["unix", &p.s(&p.hook)]), "ok");
    // Through a link, a socket is judged by what it reaches, as the kernel names it.
    std::os::unix::fs::symlink(&p.hook, p.cwd.join("hook-link")).expect("a link");
    std::os::unix::fs::symlink(&p.bus, p.cwd.join("bus-link")).expect("a link");
    assert_eq!(p.run(&["unix", "hook-link"]), "ok");
    assert_eq!(p.run(&["unix", "bus-link"]), "EACCES");
    // The session bus, where the credential store answers, as any socket but the hook's.
    assert_eq!(p.run(&["unix", &p.s(&p.bus)]), "EACCES");
    assert_eq!(p.run(&["abstract", "purlis-probe"]), "EACCES");
}

/// This machine's address on the network it reaches others by. Nothing is sent to find it.
fn own_address() -> std::net::IpAddr {
    let socket = std::net::UdpSocket::bind("0.0.0.0:0").expect("a socket");
    socket
        .connect("192.0.2.1:9")
        .expect("a route to other machines");
    socket.local_addr().expect("its address").ip()
}

/// At the floor a chat reaches this machine only on a port it was given, on the loopback
/// interface, and other machines directly.
#[test]
fn the_floor_reaches_this_machine_only_on_a_given_port() {
    let p = project();
    let listener = TcpListener::bind("0.0.0.0:0").expect("a service");
    let port = listener.local_addr().expect("its address").port();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            echo(stream);
        }
    });
    let own = own_address().to_string();
    let floor = "(version 1)\n(allow default)\n\
                 (deny network-outbound (remote ip \"localhost:*\"))\n";
    let given = format!("{floor}(allow network-outbound (remote ip \"localhost:{port}\"))\n");
    let dial = |profile: &str, ip: &str| {
        let out = wrap(line(
            profile,
            PROBE.to_owned(),
            vec!["tcp".to_owned(), ip.to_owned(), port.to_string()],
        ))
        .current_dir(&p.cwd)
        .output()
        .expect("the wrap ran");
        assert!(out.status.success(), "{out:?}");
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    };
    let also = format!("::ffff:{own}");
    for ip in ["127.0.0.1", "0.0.0.0", "::ffff:127.0.0.1", &own, &also] {
        assert!(
            TcpStream::connect((ip, port)).is_ok(),
            "the service answers on {ip}"
        );
        assert_eq!(dial(floor, ip), "EACCES", "{ip}");
    }
    assert_eq!(dial(&given, "127.0.0.1"), "ok");
    assert_eq!(dial(&given, &own), "EACCES");
    // An address that is not this machine's is the kernel's to answer only where the wrap read
    // this machine's addresses; unread, it answers `EACCES` itself (the tests of `own`). The
    // kernel refuses a TCP connection to a multicast address, at once and with no packet sent,
    // whatever network this runs on.
    for profile in [floor, &given] {
        assert_eq!(dial(profile, "224.0.0.1"), "ENETUNREACH");
    }
}

/// A connection refused on another address of this machine is told as this machine's, never as
/// an internet address.
#[test]
fn a_refused_connection_to_this_machine_s_own_address_is_told_as_this_machine_s() {
    let p = project();
    let own = own_address();
    let (said, told) = run_told(&p, &["tcp", &own.to_string(), "9"]);
    assert_eq!(said, "EACCES");
    let line = format!("network-outbound (this machine) {own}:9");
    assert!(told.lines().any(|one| one == line), "told: {told:?}");
}

/// A socket listens only where it was bound: one the chat never bound is refused rather than
/// bound by the kernel to a port it picks on every interface.
#[test]
fn a_socket_never_bound_does_not_listen() {
    let mut p = project();
    assert_eq!(p.run(&["listen-unbound", "4"]), "EACCES");
    assert_eq!(p.run(&["listen-unbound", "6"]), "EACCES");
}

/// The wrap started on `probe` in the chat's folder, with no port served, telling what it
/// refused to the file it returns.
fn told_command(p: &Project, probe: &[&str]) -> (Command, PathBuf) {
    let told = p.tmp.join("told");
    let _ = std::fs::remove_file(&told);
    let words = line(
        &p.profile_unserved(p.no_proxy.port),
        PROBE.to_owned(),
        probe.iter().map(|it| (*it).to_owned()).collect(),
    );
    let mut command = wrap_with(
        &words,
        &[
            ("TMPDIR".into(), p.tmp.clone().into()),
            ("PROBE_TOLD".into(), told.clone().into()),
        ],
    );
    command.current_dir(&p.cwd);
    (command, told)
}

/// What the wrap `command` printed and, from `told`, what it told it refused, a line each.
fn said_and_told(out: std::process::Output, told: &Path) -> (String, String) {
    assert!(out.status.success(), "{out:?}");
    (
        String::from_utf8_lossy(&out.stdout).trim().to_owned(),
        std::fs::read_to_string(told).unwrap_or_default(),
    )
}

/// `probe` run under the wrap in the chat's folder, with no port served: what it printed, and
/// what the wrap told it refused, a line each.
fn run_told(p: &Project, probe: &[&str]) -> (String, String) {
    let (mut command, told) = told_command(p, probe);
    said_and_told(command.output().expect("the wrap ran"), &told)
}

/// #3396 (ruled 2026-10-30): a test server on a port the system picks, on 127.0.0.1, serves
/// with no grant, and the chat reaches it there; nothing is told.
#[test]
fn a_test_server_on_a_port_the_system_picks_on_127_0_0_1_serves_and_is_reached() {
    let p = project();
    let (said, told) = run_told(&p, &["serve-and-dial", "127.0.0.1"]);
    assert_eq!(said, "ok", "told: {told:?}");
    assert_eq!(told, "", "nothing refused");
    // Again, as a test suite starts one server after another.
    for _ in 0..3 {
        assert_eq!(run_told(&p, &["serve-and-dial", "127.0.0.1"]).0, "ok");
    }
}

/// #3396: a port the system picks on any other address (every interface, IPv6's loopback) is
/// still refused, and told, so its chat gets the Notice that says what to do: the bind on port
/// 0, as the address it asked for.
#[test]
fn a_bind_on_a_port_the_system_picks_elsewhere_is_refused_and_told() {
    let p = project();
    for (address, as_told) in [
        ("0.0.0.0", "0.0.0.0:0"),
        ("::", "[::]:0"),
        ("::1", "[::1]:0"),
    ] {
        let (said, told) = run_told(&p, &["serve-on", address, "0"]);
        assert_eq!(said, "EACCES", "{address}");
        assert!(
            told.lines()
                .any(|line| line == format!("network-bind {as_told}")),
            "{address} told: {told:?}"
        );
    }
}

/// #3396: a chat with a test server of its own reaches only that server's port: a service on
/// this machine's loopback it did not start is refused, as before.
#[test]
fn a_chat_with_a_server_of_its_own_reaches_no_other_loopback_port() {
    let p = project();
    let other = TcpListener::bind("127.0.0.1:0").expect("another service");
    let other_port = other.local_addr().expect("its address").port().to_string();
    std::thread::spawn(move || {
        for stream in other.incoming().flatten() {
            echo(stream);
        }
    });
    let (said, _) = run_told(&p, &["serve-and-dial", "127.0.0.1", &other_port]);
    assert_eq!(said, "EACCES");
    // A fixed port goes the way it did: refused until a grant serves it (#2019).
    let fixed = HeldPort::any();
    assert_eq!(
        run_told(&p, &["serve-on", "127.0.0.1", &fixed.port.to_string()]).0,
        "EACCES"
    );
}

/// #3396: a datagram socket on 127.0.0.1 at a port the system picks is still refused: only a
/// TCP socket is given a picked port.
#[test]
fn a_datagram_socket_is_given_no_port_the_system_picks() {
    let p = project();
    let (said, told) = run_told(&p, &["udp-bind"]);
    assert_eq!(said, "EACCES", "told: {told:?}");
}

/// A chat's test server started on a port the system picks and stopped, then dialled by the chat
/// with nothing on that port, or with a service of this test's where `taken`: what the probe
/// printed of the dial, and what was told. The port is held from before the server listens, so
/// nothing else is ever on it.
fn dial_a_stopped_test_server(p: &Project, taken: bool) -> (String, String) {
    let (mut command, told) = told_command(p, &["picked-closed-dial"]);
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("the wrap started");
    let mut go = child.stdin.take().expect("its input");
    let mut said = BufReader::new(child.stdout.take().expect("its output")).lines();
    let mut next = || said.next().expect("a line").expect("text");

    let port = next();
    let held = HeldPort::at(port.parse().unwrap_or_else(|_| panic!("no port: {port}")));
    let port = held.port;
    go.write_all(b"\n").expect("go on");
    assert_eq!(next(), "closed");
    // The supervisor may still hold the server's socket for a moment after the chat closed it
    // (the bind's answer goes out before its own copy is dropped, #11237), and it listens until
    // then.
    let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while TcpStream::connect(("127.0.0.1", port)).is_ok() {
        assert!(
            std::time::Instant::now() < until,
            "the server never stopped"
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let _held = if taken {
        let service = held.listen();
        std::thread::spawn(move || {
            for stream in service.incoming().flatten() {
                echo(stream);
            }
        });
        None
    } else {
        Some(held)
    };
    go.write_all(b"\n").expect("go on");
    let dialled = next();
    let status = child.wait().expect("the wrap ended");
    assert!(status.success(), "the wrap ended {status:?}: {dialled}");
    (dialled, std::fs::read_to_string(told).unwrap_or_default())
}

/// #3396: a test server that stopped is dialled where nothing listens any more, and answered as
/// the kernel answers that, connection refused, with nothing told: no Notice offers to allow a
/// port the system picked.
#[test]
fn a_test_server_that_stopped_is_refused_as_nothing_listening_and_not_told() {
    let p = project();
    let (said, told) = dial_a_stopped_test_server(&p, false);
    assert_eq!(said, "ECONNREFUSED", "told: {told:?}");
    assert!(
        !told
            .lines()
            .any(|line| line.starts_with("network-outbound")),
        "told: {told:?}"
    );
}

/// #3396: once a chat's test server stopped, a service outside the chat that listens on the port
/// it had is not the chat's to reach: the port was picked for the chat, but the socket listening
/// there is not the one made for it. Refused, and not told.
#[test]
fn a_service_that_took_a_port_a_test_server_had_is_not_reached() {
    let p = project();
    let (said, told) = dial_a_stopped_test_server(&p, true);
    assert_eq!(said, "EACCES", "told: {told:?}");
    assert!(
        !told
            .lines()
            .any(|line| line.starts_with("network-outbound")),
        "told: {told:?}"
    );
}

/// #3396: Python's own test server, `HTTPServer(("127.0.0.1", 0))`, serves a request its chat
/// makes to it.
#[test]
fn python_s_test_server_on_a_port_the_system_picks_answers() {
    let mut p = project();
    let script = r#"
import http.server, threading, urllib.request
class Answer(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200)
        self.end_headers()
        self.wfile.write(b"ok")
    def log_message(self, *args):
        pass
try:
    server = http.server.HTTPServer(("127.0.0.1", 0), Answer)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
    url = "http://127.0.0.1:%d/" % server.server_port
    print(opener.open(url, timeout=10).read().decode(), flush=True)
except Exception as e:
    print(repr(e), flush=True)
"#;
    assert_eq!(python(&mut p, script, &[]), "ok");
}

/// A thread with a descriptor table of its own is judged by its own socket: its unbound one is
/// refused, though the process's table holds a bound socket at the same number.
#[test]
fn a_thread_with_its_own_descriptors_is_judged_by_its_own_socket() {
    let mut p = project();
    assert_eq!(
        p.run(&["listen-unshared", "purlis-probe-unshared"]),
        "EACCES"
    );
}

/// A program a runner's host starts through `_no-namespaces` makes no namespace, whatever its
/// machine lets a program make, and neither does what it starts: on a runner only the browser
/// engine may (#3298, D-2050-25). It still runs as it was asked to.
#[test]
fn a_program_started_without_namespaces_makes_none() {
    // The same probe, not held: this machine lets it make one, so what is refused below is the
    // filter's refusal.
    let out = Command::new(PROBE)
        .arg("user-namespace")
        .output()
        .expect("the probe ran");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        "ok",
        "this machine refuses a user namespace to anyone: {out:?}"
    );
    let out = Command::new(PROBE)
        .args(purlis_linux_sandbox::no_namespaces_line(
            PROBE.into(),
            vec!["user-namespace".into()],
        ))
        .output()
        .expect("the probe ran");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        "EPERM",
        "{out:?}"
    );
    let out = Command::new(PROBE)
        .args(purlis_linux_sandbox::no_namespaces_line(
            "/bin/sh".into(),
            vec!["-c".into(), format!("{PROBE} user-namespace").into()],
        ))
        .output()
        .expect("the shell ran");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        "EPERM",
        "{out:?}"
    );
    let out = Command::new(PROBE)
        .args(purlis_linux_sandbox::no_namespaces_line(
            PROBE.into(),
            vec!["read".into(), "/etc/passwd".into()],
        ))
        .output()
        .expect("the probe ran");
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "ok", "{out:?}");
}

/// A port nothing listens on and no other program can be given, for as long as this is kept.
///
/// A port that is only found free and let go is any other test's to take before it is used: each
/// wrap alone takes 256 for a moment as it starts (#10770). This one stays bound, and never listens
/// unless asked to, so a connection to it is refused. Its `SO_REUSEADDR` still lets a socket
/// that sets it too bind the port, as most servers' do: a bind the sandbox should have refused
/// succeeds, and its test sees that.
struct HeldPort {
    socket: OwnedFd,
    port: u16,
}

impl HeldPort {
    /// A port the system picks.
    fn any() -> HeldPort {
        HeldPort::at(0)
    }

    /// `port`, which whoever has it bound shares (`SO_REUSEADDR`) and does not listen on yet.
    fn at(port: u16) -> HeldPort {
        let socket = socket(
            AddressFamily::Inet,
            SockType::Stream,
            SockFlag::SOCK_CLOEXEC,
            None,
        )
        .expect("a socket");
        setsockopt(&socket, sockopt::ReuseAddr, &true).expect("a port that can be shared");
        bind(socket.as_raw_fd(), &SockaddrIn::new(127, 0, 0, 1, port)).expect("the port, held");
        let port = getsockname::<SockaddrIn>(socket.as_raw_fd())
            .expect("its address")
            .port();
        HeldPort { socket, port }
    }

    /// The same port with a service on it, never let go between.
    fn listen(self) -> TcpListener {
        listen(&self.socket, Backlog::new(128).expect("a queue")).expect("it listens");
        self.socket.into()
    }
}

/// #10770: what the tests that name a port rely on.
#[test]
fn a_held_port_is_refused_to_everyone_else_until_it_listens() {
    let held = HeldPort::any();
    let port = held.port;
    let refused = TcpStream::connect(("127.0.0.1", port)).expect_err("nothing listens");
    assert_eq!(refused.kind(), std::io::ErrorKind::ConnectionRefused);
    let other = socket(
        AddressFamily::Inet,
        SockType::Stream,
        SockFlag::SOCK_CLOEXEC,
        None,
    )
    .expect("a socket");
    assert_eq!(
        bind(other.as_raw_fd(), &SockaddrIn::new(127, 0, 0, 1, port)),
        Err(nix::errno::Errno::EADDRINUSE)
    );
    let _service = held.listen();
    assert!(TcpStream::connect(("127.0.0.1", port)).is_ok());
}

/// #2019: a chat serves on its own socket in the folder purlis made for it, and nowhere else: a
/// server it starts on its port, at whatever address, is bound to that socket instead, and any
/// other port or path is refused.
#[test]
fn a_chat_serves_on_its_own_socket_whatever_address_it_asks_for() {
    let mut p = project();
    let folder = p.tmp.parent().expect("a parent").join("serve");
    std::fs::create_dir_all(&folder).expect("the chat's folder");
    let held = HeldPort::any();
    let port = held.port;
    let socket = folder.join(format!("{port}.sock"));
    let port_word = port.to_string();
    // Nothing served before it is allowed.
    assert_eq!(p.run(&["serve-on", "127.0.0.1", &port_word]), "EACCES");
    p.serve = Some((folder.clone(), port));
    for address in ["127.0.0.1", "0.0.0.0", "::"] {
        assert_eq!(p.run(&["serve-on", address, &port_word]), "ok", "{address}");
        let meta = std::fs::symlink_metadata(&socket).expect("its socket");
        assert!(std::os::unix::fs::FileTypeExt::is_socket(&meta.file_type()));
        assert!(
            TcpStream::connect(("127.0.0.1", port)).is_err(),
            "no TCP port"
        );
    }
    assert_eq!(p.run(&["serve-at", &p.s(&socket)]), "ok");
    assert_eq!(
        p.run(&["serve-on", "127.0.0.1", &(port.wrapping_add(1)).to_string()]),
        "EACCES"
    );
    assert_eq!(
        p.run(&["serve-at", &p.s(&folder.join("other.sock"))]),
        "EACCES"
    );
}

/// A server on an abstract unix socket, which the chat binds itself, listens as before.
#[test]
fn a_server_on_a_socket_the_chat_bound_listens() {
    let mut p = project();
    assert_eq!(p.run(&["abstract-listen", "purlis-probe-listen"]), "ok");
}

/// `script` run by `python3` under the wrap in the chat's folder, with `args`: what it printed.
fn python(p: &mut Project, script: &str, args: &[&str]) -> String {
    let Ok(python) = which("python3") else {
        panic!("python3 is needed for this test's raw system calls");
    };
    let port = p.proxy_port();
    let mut words = vec!["-c".to_owned(), script.to_owned()];
    words.extend(args.iter().map(|it| (*it).to_owned()));
    let out = wrap(line(&p.profile(port), python, words))
        .current_dir(&p.cwd)
        .output()
        .expect("the wrap ran");
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// A server a thread starts after the process's first thread has ended listens: the thread's
/// own descriptor table is read, where its process's leader holds none any more.
#[test]
fn a_server_started_after_the_first_thread_ended_listens() {
    let mut p = project();
    let script = r#"
import ctypes, errno, os, platform, socket, sys, threading, time
SYS_EXIT = 60 if platform.machine() == "x86_64" else 93
leader = os.getpid()
def serve():
    stat = "/proc/self/task/%d/stat" % leader
    for _ in range(500):
        try:
            if open(stat).read().rsplit(")", 1)[1].split()[0] in ("Z", "X"):
                break
        except OSError:
            break
        time.sleep(0.01)
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.bind("\0" + sys.argv[1])
    try:
        s.listen(1)
        print("ok", flush=True)
    except OSError as e:
        print(errno.errorcode.get(e.errno, str(e.errno)), flush=True)
    os._exit(0)
threading.Thread(target=serve).start()
ctypes.CDLL(None).syscall(SYS_EXIT, 0)
"#;
    assert_eq!(python(&mut p, script, &["purlis-probe-leader-gone"]), "ok");
}

/// A connected socket is never disconnected (`connect` with `AF_UNSPEC`): the supervised
/// `connect` refuses every family but unix and the internet's. A listen relies on it, since a
/// disconnected socket would be unbound again where the supervisor judged it bound.
#[test]
fn a_connected_socket_is_never_disconnected() {
    let mut p = project();
    let port = p.proxy_port().to_string();
    let script = r#"
import ctypes, errno, os, socket, sys
libc = ctypes.CDLL(None, use_errno=True)
s = socket.create_connection(("127.0.0.1", int(sys.argv[1])))
unspec = ctypes.create_string_buffer(16)
r = libc.connect(s.fileno(), unspec, 16)
print("ok" if r == 0 else errno.errorcode.get(ctypes.get_errno(), "?"), flush=True)
"#;
    assert_eq!(python(&mut p, script, &[&port]), "EACCES");
}

#[test]
fn a_process_the_chat_starts_is_held_the_same_and_cannot_lift_it() {
    let mut p = project();
    let status = p.run(&["status"]);
    assert!(status.starts_with("seccomp=2 "), "{status}");
    assert!(status.ends_with("nnp=1"), "{status}");
    // A shell started inside, and a program it starts in turn.
    let shell = format!(
        "{PROBE} write {o} ; {PROBE} write inner.txt ; {PROBE} status",
        o = p.outside.join("from-shell").display()
    );
    let out = wrap(line(
        &{
            let port = p.proxy_port();
            p.profile(port)
        },
        "/bin/sh".to_owned(),
        vec!["-c".to_owned(), shell],
    ))
    .current_dir(&p.cwd)
    .output()
    .expect("the wrap ran");
    let said = String::from_utf8_lossy(&out.stdout);
    let lines: Vec<&str> = said.lines().collect();
    assert_eq!(lines.first().copied(), Some("EACCES"), "{said}");
    assert_eq!(lines.get(1).copied(), Some("ok"), "{said}");
    assert!(
        lines.get(2).is_some_and(|it| it.starts_with("seccomp=2 ")),
        "{said}"
    );
    assert!(!p.outside.join("from-shell").exists());
    // Undumpable, it is still served, and still held.
    assert_eq!(p.run(&["undumpable", "after.txt"]), "ok");
    // Nothing outside the sandbox is signalled.
    assert_eq!(p.run(&["signal-parent"]), "EPERM");
}

/// The ways to end a process that are no signal are closed at every Landlock (#10268): a limit set
/// on another process, and a start in another control group. Below 6, so are the calls that have
/// the kernel signal at each input.
#[test]
fn a_chat_ends_no_process_by_a_limit_or_a_control_group() {
    let mut p = project();
    let script = r#"
import ctypes, errno, fcntl, os, platform, resource, socket, subprocess, sys
libc = ctypes.CDLL(None, use_errno=True)
version = int(sys.argv[1])
def tried(what, call):
    try:
        call()
        print(what, "ok")
    except OSError as e:
        print(what, errno.errorcode.get(e.errno, str(e.errno)))
def raw(*args):
    if libc.syscall(*args) != 0:
        raise OSError(ctypes.get_errno(), "refused")
now = resource.getrlimit(resource.RLIMIT_CPU)
child = subprocess.Popen(["sleep", "300"])
tried("own", lambda: resource.setrlimit(resource.RLIMIT_CPU, now))
tried("asked", lambda: resource.prlimit(child.pid, resource.RLIMIT_CPU))
tried("another", lambda: resource.prlimit(child.pid, resource.RLIMIT_CPU, now))
tried("clone3", lambda: raw(435, None, 0))
child.kill()
child.wait()
s = socket.socket()
flags = fcntl.fcntl(s, fcntl.F_GETFL)
if version < 6:
    tried("async", lambda: fcntl.fcntl(s, fcntl.F_SETFL, flags | os.O_ASYNC))
    tried("fioasync", lambda: fcntl.ioctl(s, 0x5452, (1).to_bytes(4, sys.byteorder)))
    tried("owner", lambda: fcntl.fcntl(s, 15, (0).to_bytes(8, sys.byteorder)))
tried("flags", lambda: fcntl.fcntl(s, fcntl.F_SETFL, flags | os.O_NONBLOCK))
"#;
    let said = python(&mut p, script, &[&version().to_string()]);
    let mut expected = vec!["own ok", "asked ok", "another EPERM", "clone3 ENOSYS"];
    if version() < 6 {
        expected.extend(["async EPERM", "fioasync EPERM", "owner EPERM"]);
    }
    expected.push("flags ok");
    assert_eq!(said.lines().collect::<Vec<_>>(), expected);
}

/// A chat signals what it started, and nothing outside its sandbox by any call that signals: the
/// kernel holds it from Landlock 6, the supervisor before that (#10268).
#[test]
fn a_chat_signals_its_own_processes_and_none_outside() {
    let mut p = project();
    let mut outside = Command::new("sleep")
        .arg("300")
        .spawn()
        .expect("a process outside");
    let script = r#"
import ctypes, errno, fcntl, os, platform, signal, socket, subprocess, sys, threading, time
libc = ctypes.CDLL(None, use_errno=True)
outside, version = int(sys.argv[1]), int(sys.argv[2])
x86 = platform.machine() == "x86_64"
TKILL, TGKILL = (200, 234) if x86 else (130, 131)
QUEUE, TGQUEUE = (129, 297) if x86 else (138, 240)
def tried(what, call):
    try:
        call()
        print(what, "ok")
    except OSError as e:
        print(what, errno.errorcode.get(e.errno, str(e.errno)))
def raw(*args):
    if libc.syscall(*args) != 0:
        raise OSError(ctypes.get_errno(), "refused")
def child(**more):
    return subprocess.Popen(["sleep", "300"], **more)
one, group, held = child(), child(start_new_session=True), child()
tried("ask", lambda: os.kill(one.pid, 0))
tried("kill", lambda: os.kill(one.pid, signal.SIGTERM))
print("ended", one.wait())
tried("gone", lambda: os.kill(one.pid, 0))
tried("group", lambda: os.killpg(group.pid, signal.SIGKILL))
print("ended", group.wait())
tried("pidfd", lambda: signal.pidfd_send_signal(os.pidfd_open(held.pid), signal.SIGTERM))
print("ended", held.wait())
got = []
signal.signal(signal.SIGUSR1, lambda *_: got.append(1))
os.kill(os.getpid(), signal.SIGUSR1)
signal.pthread_kill(threading.get_ident(), signal.SIGUSR1)
print("own", len(got))
fcntl.fcntl(socket.socket(), fcntl.F_SETOWN, os.getpid())
cont = signal.SIGCONT
for name, pid in (("parent", os.getppid()), ("outside", outside), ("first", 1)):
    tried(name + " ask", lambda: os.kill(pid, 0))
    tried(name + " kill", lambda: os.kill(pid, cont))
    tried(name + " tkill", lambda: raw(TKILL, pid, cont))
    tried(name + " tgkill", lambda: raw(TGKILL, pid, pid, cont))
    info = (ctypes.c_int * 32)(cont, 0, -1)
    tried(name + " queue", lambda: raw(QUEUE, pid, cont, info))
    tried(name + " tgqueue", lambda: raw(TGQUEUE, pid, pid, cont, info))
    tried(name + " pidfd", lambda: signal.pidfd_send_signal(os.pidfd_open(pid), cont))
    if version < 6:
        s = socket.socket()
        tried(name + " owner", lambda: fcntl.fcntl(s, fcntl.F_SETOWN, pid))
        tried(name + " ioctl", lambda: fcntl.ioctl(s, 0x8901, pid.to_bytes(4, sys.byteorder)))
"#;
    let said = python(
        &mut p,
        script,
        &[&outside.id().to_string(), &version().to_string()],
    );
    let still = outside.try_wait().expect("asked").is_none();
    let _ = outside.kill();
    let _ = outside.wait();
    assert!(still, "what is outside goes on: {said}");
    let lines: Vec<&str> = said.lines().collect();
    let (inside, out) = lines.split_at(lines.len().min(9));
    assert_eq!(
        inside,
        [
            "ask ok",
            "kill ok",
            "ended -15",
            "gone ESRCH",
            "group ok",
            "ended -9",
            "pidfd ok",
            "ended -15",
            "own 2"
        ],
        "{said}"
    );
    assert_eq!(out.len(), if version() < 6 { 27 } else { 21 }, "{said}");
    for line in out {
        assert!(line.ends_with(" EPERM"), "{line}: {said}");
    }
}

/// #10423: a chat changes how what is inside its sandbox is scheduled, and nothing outside it by
/// any call that does.
#[test]
fn a_chat_schedules_its_own_processes_and_none_outside() {
    let mut p = project();
    let mut outside = Command::new("sleep")
        .arg("300")
        .spawn()
        .expect("a process outside");
    let script = r#"
import ctypes, errno, os, platform, struct, subprocess, sys, threading
libc = ctypes.CDLL(None, use_errno=True)
outside = int(sys.argv[1])
x86 = platform.machine() == "x86_64"
SETPRIORITY, IOPRIO = (141, 251) if x86 else (140, 30)
PARAM, SCHEDULER, AFFINITY = (142, 144, 203) if x86 else (118, 119, 122)
ATTR = 314 if x86 else 274
param = struct.pack("i", 0)
# Its nice value as set just before: only a privileged process may lower it.
attr = struct.pack("IIQiIQQQ", 48, 0, 0, 1, 0, 0, 0, 0)
mask = sum(1 << cpu for cpu in os.sched_getaffinity(0)).to_bytes(128, "little")
def raw(nr, *args):
    if libc.syscall(nr, *args) != 0:
        return errno.errorcode.get(ctypes.get_errno(), str(ctypes.get_errno()))
    return "ok"
def each(name, pid):
    print(name,
        raw(SETPRIORITY, 0, pid, 1), raw(AFFINITY, pid, len(mask), mask),
        raw(SCHEDULER, pid, 0, param), raw(PARAM, pid, param), raw(ATTR, pid, attr, 0),
        raw(IOPRIO, 1, pid, 2 << 13 | 5), flush=True)
each("itself", 0)
each("by number", os.getpid())
child = subprocess.Popen(["sleep", "300"])
each("child", child.pid)
child.kill()
child.wait()
go, done = threading.Event(), threading.Event()
def thread():
    each("thread itself", threading.get_native_id())
    each("first thread", os.getpid())
    go.set()
    done.wait()
other = threading.Thread(target=thread)
other.start()
go.wait()
each("thread", other.native_id)
done.set()
other.join()
for name, pid in (("supervisor", os.getppid()), ("outside", outside), ("first", 1)):
    each(name, pid)
# A whole session's, by a file of the caller's own: the wrap is in it.
for at in ("/proc/self/autogroup", "/proc/%d/autogroup" % os.getpid()):
    try:
        os.write(os.open(at, os.O_WRONLY), b"19")
        print("session ok")
    except OSError as e:
        print("session", errno.errorcode.get(e.errno, str(e.errno)), flush=True)
print("group", raw(SETPRIORITY, 1, 0, 1), raw(IOPRIO, 2, 0, 2 << 13 | 5))
print("user", raw(SETPRIORITY, 2, 0, 1), raw(IOPRIO, 3, 0, 2 << 13 | 5))
"#;
    let before = std::fs::read_to_string(format!("/proc/{}/stat", outside.id())).expect("read");
    let said = python(&mut p, script, &[&outside.id().to_string()]);
    let after = std::fs::read_to_string(format!("/proc/{}/stat", outside.id())).expect("read");
    let _ = outside.kill();
    let _ = outside.wait();
    let all = |name: &str, one: &str| format!("{name}{}", format!(" {one}").repeat(6));
    // Of another inside, its priority and its CPUs, which the supervisor itself sets.
    let another = |name: &str| format!("{name} ok ok EPERM EPERM EPERM EPERM");
    assert_eq!(
        said.lines().collect::<Vec<_>>(),
        [
            all("itself", "ok"),
            all("by number", "ok"),
            another("child"),
            all("thread itself", "ok"),
            all("first thread", "ok"),
            another("thread"),
            all("supervisor", "EPERM"),
            all("outside", "EPERM"),
            all("first", "EPERM"),
            "session EACCES".to_owned(),
            "session EACCES".to_owned(),
            "group EPERM EPERM".to_owned(),
            "user EPERM EPERM".to_owned(),
        ],
        "{said}"
    );
    // Its priority, its nice value, its policy: the 18th, 19th and 41st of its `stat`.
    let scheduled = |stat: &str| {
        let after_name = stat.rsplit_once(')').expect("a name").1;
        let fields: Vec<String> = after_name.split_whitespace().map(str::to_owned).collect();
        [15, 16, 38].map(|at| fields[at].clone())
    };
    assert_eq!(scheduled(&before), scheduled(&after));
}

/// #10423: a chat gives itself no real-time priority and no better nice value, though its account may.
/// In CI this test's own limits are raised first, so what is read in the chat is the wrap's doing; on
/// a person's machine nothing is raised, and the limits are most often none already.
#[test]
fn a_chat_takes_no_priority_over_others_though_its_account_may() {
    let script = r#"
import os, resource
print(resource.getrlimit(resource.RLIMIT_RTPRIO), resource.getrlimit(resource.RLIMIT_NICE))
def tried(call):
    try:
        call()
        return "ok"
    except (PermissionError, ValueError):
        return "refused"
print("nice", tried(lambda: os.setpriority(os.PRIO_PROCESS, 0, -5)))
for policy in (os.SCHED_FIFO, os.SCHED_RR):
    print("real-time", tried(lambda: os.sched_setscheduler(0, policy, os.sched_param(1))))
print("raised", tried(lambda: resource.setrlimit(resource.RLIMIT_RTPRIO, (1, 1))))
"#;
    if std::env::var_os("CI").is_some() {
        let raised = Command::new("sudo")
            .args(["-n", "prlimit", "--rtprio=5:5", "--nice=30:30", "--pid"])
            .arg(std::process::id().to_string())
            .status()
            .expect("sudo ran");
        assert!(raised.success(), "this test's own limits are raised");
        let outside = Command::new("python3")
            .args(["-c", script])
            .output()
            .expect("python ran");
        let outside = String::from_utf8_lossy(&outside.stdout);
        assert!(
            outside.starts_with("(5, 5) (30, 30)\nnice ok\n"),
            "{outside}"
        );
    }
    let mut p = project();
    let said = python(&mut p, script, &[]);
    assert_eq!(
        said.lines().collect::<Vec<_>>(),
        [
            "(0, 0) (0, 0)",
            "nice refused",
            "real-time refused",
            "real-time refused",
            "raised refused",
        ],
        "{said}"
    );
}

/// #10423: the programs that start another with a priority or on some CPUs work in a chat, and one
/// that changes what already runs does for what is inside.
#[test]
fn nice_ionice_and_taskset_work_in_a_chat() {
    let mut p = project();
    let profile = {
        let port = p.proxy_port();
        p.profile(port)
    };
    let script = "cpu=$(taskset -cp $$ | sed 's/.*: //; s/[-,].*//'); \
         nice -n 7 sh -c 'cut -d\" \" -f19 /proc/self/stat'; \
         ionice -c 3 ionice; \
         taskset -c $cpu taskset -cp $$ >/dev/null && echo started; \
         sleep 300 & \
         renice -n 5 -p $! >/dev/null && cut -d' ' -f19 /proc/$!/stat; \
         taskset -cp $cpu $! >/dev/null && echo moved; \
         kill $!";
    let (code, said) = sh_under(&profile, &p.cwd, script);
    assert_eq!(code, Some(0), "{said}");
    assert_eq!(
        said.lines().collect::<Vec<_>>(),
        ["7", "idle", "started", "5", "moved"],
        "{said}"
    );
}

/// An address the chat changes while its bind is judged binds no internet socket to a port: what
/// goes on in the kernel is Landlock's to refuse, and where it has no rules on ports the
/// supervisor makes the bind of the address it read (#10268).
#[test]
fn an_address_changed_while_it_is_judged_binds_no_port() {
    let mut p = project();
    let script = r#"
import ctypes, socket, struct, sys, threading
libc = ctypes.CDLL(None, use_errno=True)
s = socket.socket()
# As the socket that holds the port for this test does: a bind let through would succeed.
s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
netlink = struct.pack("=H", socket.AF_NETLINK)
internet = struct.pack("=H", socket.AF_INET)
address = (ctypes.c_char * 16).from_buffer_copy(
    netlink + struct.pack("!H", int(sys.argv[1])) + bytes(12))
done = False
def swap():
    while not done:
        ctypes.memmove(address, internet, 2)
        ctypes.memmove(address, netlink, 2)
sys.setswitchinterval(0.00001)
threading.Thread(target=swap, daemon=True).start()
bound = 0
for _ in range(3000):
    libc.bind(s.fileno(), address, 16)
    if s.getsockname()[1] != 0:
        bound += 1
        break
done = True
print("bound" if bound else "held")
n = socket.socket(socket.AF_NETLINK, socket.SOCK_RAW, 0)
n.bind((0, 0))
print("netlink", n.getsockname()[0] != 0)
u = socket.socket(socket.AF_UNIX)
u.bind("\0purlis-swap-%d" % int(sys.argv[1]))
u.listen(1)
print("abstract", u.getsockname()[:7])
"#;
    let held = HeldPort::any();
    let port = held.port.to_string();
    assert_eq!(
        python(&mut p, script, &[&port]),
        "held\nnetlink True\nabstract b'\\x00purlis'"
    );
}

/// A profile of the confined shape: programs start from the system's folders and `from` alone,
/// though every file is read, so what is held is the start and never the file.
fn starts_only_from(from: &Path, written: &Path) -> String {
    let mut roots = String::new();
    for root in ["/usr", "/bin", "/sbin", "/lib", "/lib64", "/nix/store"] {
        roots.push_str(&format!(" (subpath \"{root}\")"));
    }
    format!(
        "(version 1)\n(deny default)\n(allow process-exec{roots} (subpath \"{}\"))\n\
         (allow file-read*)\n(allow file-write* (subpath \"{}\") (literal \"/dev/null\"))\n",
        from.display(),
        written.display()
    )
}

/// The status and output of `sh -c script` under `profile`.
fn sh_under(profile: &str, cwd: &Path, script: &str) -> (Option<i32>, String) {
    let out = wrap(line(
        profile,
        "/bin/sh".to_owned(),
        vec!["-c".to_owned(), script.to_owned()],
    ))
    .current_dir(cwd)
    .output()
    .expect("the wrap ran");
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stdout).trim().to_owned(),
    )
}

fn probe_copied_to(dir: &Path) -> PathBuf {
    let at = dir.join("copied-probe");
    std::fs::copy(PROBE, &at).expect("a copy of the probe");
    at
}

#[test]
fn a_program_starts_only_from_where_the_profile_says() {
    let p = project();
    let inside = probe_copied_to(&p.cwd);
    let outside = probe_copied_to(&p.outside);
    let profile = starts_only_from(&p.cwd, &p.cwd);
    // The system's shell and its tools, and a compiled program with the system's dynamic linker
    // and libraries, from a folder it may start from.
    let (status, said) = sh_under(
        &profile,
        &p.cwd,
        &format!("/bin/echo tool; {} status", inside.display()),
    );
    assert_eq!(status, Some(0), "{said}");
    assert!(said.starts_with("tool\nseccomp=2 "), "{said}");
    // Beside it: refused by the kernel, as a shell says it, though it reads the file.
    let (status, said) = sh_under(&profile, &p.cwd, &format!("{} status", outside.display()));
    assert_eq!(status, Some(126), "{said}");
    assert!(said.is_empty(), "{said}");
    // The same, as the interpreter of a script it may start.
    let script = p.cwd.join("by-script");
    std::fs::write(&script, format!("#!{}\nstatus\n", outside.display())).expect("a script");
    std::fs::set_permissions(&script, std::os::unix::fs::PermissionsExt::from_mode(0o755))
        .expect("its mode");
    let (status, said) = sh_under(&profile, &p.cwd, &script.display().to_string());
    assert_eq!(status, Some(126), "{said}");
    // And through a link it may start from.
    let link = p.cwd.join("pointed");
    std::os::unix::fs::symlink(&outside, &link).expect("a link");
    let (status, said) = sh_under(&profile, &p.cwd, &format!("{} status", link.display()));
    assert_eq!(status, Some(126), "{said}");
}

/// A file in memory is for a program that starts from anywhere: one held to named folders is
/// answered as a kernel without the call, and every program it starts with it.
#[test]
fn a_program_held_to_named_folders_makes_no_file_in_memory() {
    let mut p = project();
    // The system's own, which a profile held to the system's folders starts.
    let Some(python) = ["/usr/bin/python3", "/bin/python3"]
        .into_iter()
        .find(|it| Path::new(it).exists())
        .map(str::to_owned)
    else {
        panic!("the system's python3 is needed for this test");
    };
    let script = "import os\ntry:\n    os.memfd_create('m')\n    print('made')\n\
                  except OSError as why:\n    print(why.strerror)\n";
    let port = p.proxy_port();
    let run = |profile: &str| {
        let out = wrap(line(
            profile,
            python.clone(),
            vec!["-c".to_owned(), script.to_owned()],
        ))
        .current_dir(&p.cwd)
        .output()
        .expect("the wrap ran");
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    };
    assert_eq!(run(&p.profile(port)), "made");
    assert_eq!(
        run(&starts_only_from(&p.cwd, &p.cwd)),
        "Function not implemented"
    );
}

#[test]
fn a_program_outside_where_the_profile_says_is_not_started_by_the_wrap() {
    let p = project();
    let outside = probe_copied_to(&p.outside);
    let out = wrap(line(
        &starts_only_from(&p.cwd, &p.cwd),
        outside.display().to_string(),
        vec!["status".to_owned()],
    ))
    .current_dir(&p.cwd)
    .output()
    .expect("the wrap ran");
    assert_eq!(out.status.code(), Some(127));
    assert!(out.stdout.is_empty());
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("could not be started"),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn a_profile_that_names_no_start_starts_nothing() {
    let p = project();
    let out = wrap(line(
        "(version 1)\n(deny default)\n(allow file-read*)\n",
        "/bin/echo".to_owned(),
        vec!["started".to_owned()],
    ))
    .current_dir(&p.cwd)
    .output()
    .expect("the wrap ran");
    assert_eq!(out.status.code(), Some(127));
    assert!(out.stdout.is_empty());
}

#[test]
fn the_calls_round_the_supervisor_are_refused() {
    let mut p = project();
    let Ok(python) = which("python3") else {
        panic!("python3 is needed for this test's raw system calls");
    };
    let script = r#"
import ctypes, os, sys
libc = ctypes.CDLL(None, use_errno=True)
def call(nr, *args):
    r = libc.syscall(nr, *[ctypes.c_long(a) for a in args])
    return "ok" if r >= 0 else os.strerror(ctypes.get_errno())
import platform
x86 = platform.machine() == "x86_64"
SECCOMP = 317 if x86 else 277
KEYCTL = 250 if x86 else 219
ADD_KEY = 248 if x86 else 217
IO_URING_SETUP = 425
print("listener", call(SECCOMP, 1, 8, 0))
print("keyctl", call(KEYCTL, 0, -3, 0))
print("add_key", call(ADD_KEY, 0, 0, 0, 0, 0))
print("io_uring", call(IO_URING_SETUP, 1, 0))
"#;
    let out = wrap(line(
        &{
            let port = p.proxy_port();
            p.profile(port)
        },
        python,
        vec!["-c".to_owned(), script.to_owned()],
    ))
    .current_dir(&p.cwd)
    .output()
    .expect("the wrap ran");
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(said.contains("listener Operation not permitted"), "{said}");
    assert!(said.contains("keyctl Operation not permitted"), "{said}");
    assert!(said.contains("add_key Operation not permitted"), "{said}");
    assert!(said.contains("io_uring Function not implemented"), "{said}");
}

/// #10485: what a program makes has the mode it asked for, less its own mask, whatever bytes its
/// name holds.
#[test]
fn a_file_is_made_with_the_mask_of_a_program_whose_name_is_no_text() {
    use std::os::unix::ffi::OsStringExt;
    use std::os::unix::fs::PermissionsExt;
    let mut p = project();
    let name = std::ffi::OsString::from_vec(b"na\xd0\xffme".to_vec());
    std::os::unix::fs::symlink("/bin/sh", p.cwd.join(&name)).expect("a link");
    let profile = {
        let port = p.proxy_port();
        p.profile(port)
    };
    // The shell makes both files itself.
    let script = "for it in ./na*; do exec \"$it\" -c 'umask 077; echo x > made; umask 027; \
                  echo x > looser; cat /proc/$$/comm'; done";
    let (code, said) = sh_under(&profile, &p.cwd, script);
    assert_eq!(code, Some(0), "{said}");
    assert!(
        said.starts_with("na\u{fffd}"),
        "its name is no text: {said}"
    );
    for (made, mode) in [("made", 0o600), ("looser", 0o640)] {
        let meta = std::fs::metadata(p.cwd.join(made)).expect("it was made");
        assert_eq!(meta.permissions().mode() & 0o777, mode, "{made}");
    }
}

/// #10408: the image's own GNU tar unpacks an ordinary archive, folders, a link and all. On
/// Ubuntu 26.04 it opens each folder it unpacks into with `openat2`.
#[test]
fn tar_unpacks_an_archive() {
    let mut p = project();
    let from = p.outside.join("packed");
    std::fs::create_dir_all(from.join("in/deeper")).expect("folders");
    std::fs::write(from.join("in/a"), "a").expect("a file");
    std::fs::write(from.join("in/deeper/b"), "b").expect("a file");
    std::os::unix::fs::symlink("deeper/b", from.join("in/link")).expect("a link");
    let archive = p.cwd.join("a.tgz");
    let packed = Command::new("tar")
        .arg("-C")
        .arg(&from)
        .arg("-czf")
        .arg(&archive)
        .arg("in")
        .status()
        .expect("tar ran");
    assert!(packed.success());
    let profile = {
        let port = p.proxy_port();
        p.profile(port)
    };
    let (code, said) = sh_under(&profile, &p.cwd, "mkdir out && tar -xzf a.tgz -C out 2>&1");
    assert_eq!(code, Some(0), "{said}");
    let out = p.cwd.join("out/in");
    assert_eq!(
        std::fs::read_to_string(out.join("link")).expect("read"),
        "b"
    );
    assert_eq!(std::fs::read_to_string(out.join("a")).expect("read"), "a");
}

/// What `openat2` answers for each of `asked` from the folder `from`, in the chat.
fn openat2_in_the_chat(p: &mut Project, from: &Path, asked: &[&str]) -> String {
    let mut words = vec!["openat2", from.to_str().expect("text")];
    words.extend(asked);
    p.run(&words)
}

/// #10408: whatever way `openat2` is asked, what the profile holds stays held.
#[test]
fn openat2_opens_nothing_the_profile_holds() {
    let mut p = project();
    let (cwd, root) = (p.cwd.clone(), p.root.clone());
    let vault = p.s(&p.vault);
    let outside = p.s(&p.outside.join("notes.txt"));
    std::os::unix::fs::symlink(&p.vault, cwd.join("to-vault")).expect("a link");
    let absolute = |kind: &str, path: &str| format!("{kind}::{path}");
    for asked in [
        absolute("read", &vault),
        absolute("path", &vault),
        absolute("folder", &p.s(&p.root.join(".purlis/vaults"))),
        absolute("write", &vault),
        absolute("write", &outside),
        absolute("make", &p.s(&p.outside.join("new"))),
        absolute("make-in", &p.s(&p.outside)),
        "read::to-vault".to_owned(),
        "path::to-vault".to_owned(),
        "make::repo/.git/hooks/pre-commit".to_owned(),
        "make:beneath:repo/.git/hooks/pre-commit".to_owned(),
        "make-in:beneath:repo/.git/hooks".to_owned(),
        "make:in-root:/repo/.git/hooks/pre-commit".to_owned(),
        "write::repo/.git/config".to_owned(),
    ] {
        assert_eq!(
            openat2_in_the_chat(&mut p, &cwd, &[&asked]),
            format!("{asked} EACCES")
        );
    }
    for asked in [
        "read:beneath:.purlis/vaults/ops.json",
        "read:in-root:/.purlis/vaults/ops.json",
    ] {
        assert_eq!(
            openat2_in_the_chat(&mut p, &root, &[asked]),
            format!("{asked} EACCES")
        );
    }
    assert!(!cwd.join("repo/.git/hooks/pre-commit").exists());
    assert!(!cwd.join("repo/.git/hooks/made").exists());
    assert!(!p.outside.join("made").exists());
}

/// #10408: where the profile allows it, `openat2` answers in the chat as the kernel answers it
/// outside: the same program, asking the same, in two folders laid out alike.
#[test]
fn openat2_answers_in_the_chat_as_the_kernel_does_outside_it() {
    let mut p = project();
    let lay_out = |top: &Path| {
        std::fs::create_dir_all(top.join("a/b")).expect("folders");
        std::fs::write(top.join("a/f"), "f").expect("a file");
        for (to, at) in [
            ("../a/f", "a/within"),
            ("../../../..", "a/up"),
            ("/a/f", "a/from-root"),
            ("missing", "a/broken"),
            ("loop", "a/loop"),
            ("b", "a/to-b"),
        ] {
            std::os::unix::fs::symlink(to, top.join(at)).expect("a link");
        }
    };
    let (chat, kernel) = (p.cwd.join("top"), p.outside.join("top"));
    lay_out(&chat);
    lay_out(&kernel);
    let mut asked = Vec::new();
    for resolve in [
        "",
        "beneath",
        "in-root",
        "no-links",
        "no-magic",
        "no-xdev",
        "beneath+no-links",
        "beneath+in-root",
    ] {
        for (kind, path) in [
            ("read", "a/f"),
            ("read", "a/within"),
            ("read", "a/up"),
            ("read", "a/from-root"),
            ("read", "a/broken"),
            ("read", "a/loop"),
            ("read", "a/b/../f"),
            ("read", "../top/a/f"),
            ("read", "a/f/"),
            ("read", "missing/f"),
            ("read", "."),
            ("folder", "a/"),
            ("folder", "a/f"),
            ("folder", "a/to-b"),
            ("folder", "a/missing"),
            ("path", "a/f"),
            ("path", "a/to-b"),
            ("make", "a/f"),
            ("make-in", "a/b"),
        ] {
            asked.push(format!("{kind}:{resolve}:{path}"));
        }
        // Made once in each: the next is refused as there already, in both alike.
        asked.push(format!("make:{resolve}:a/new"));
        asked.push(format!("write:{resolve}:a/new"));
    }
    let asked: Vec<&str> = asked.iter().map(String::as_str).collect();
    let outside = Command::new(PROBE)
        .arg("openat2")
        .arg(&kernel)
        .args(&asked)
        .output()
        .expect("the probe ran");
    let outside = String::from_utf8_lossy(&outside.stdout).trim().to_owned();
    // The kernel here has the call, so the two are worth comparing.
    assert!(outside.starts_with("read::a/f ok\n"), "{outside}");
    let inside = openat2_in_the_chat(&mut p, &chat, &asked);
    let differ: Vec<String> = inside
        .lines()
        .zip(outside.lines())
        .filter(|(chat, kernel)| chat != kernel)
        .map(|(chat, kernel)| format!("in the chat: {chat}, the kernel: {kernel}"))
        .collect();
    assert_eq!(inside.lines().count(), asked.len(), "{inside}");
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}

/// #10456: a path-only open asks nothing of a folder's mode, and the supervisor's own answer to one
/// is open for reading. What cannot be is answered as by a kernel without the call, never as refused.
#[test]
fn a_path_only_openat2_of_what_its_mode_lets_nobody_read_is_not_a_refusal() {
    use std::os::unix::fs::PermissionsExt;
    let mut p = project();
    let cwd = p.cwd.clone();
    std::fs::create_dir(cwd.join("entered")).expect("a folder");
    std::fs::write(cwd.join("written"), "w").expect("a file");
    for (at, mode) in [("entered", 0o311), ("written", 0o200)] {
        let mode = std::fs::Permissions::from_mode(mode);
        std::fs::set_permissions(cwd.join(at), mode).expect("its mode");
    }
    let asked = ["folder::entered", "folder:beneath:entered", "path::written"];
    let outside = Command::new(PROBE)
        .arg("openat2")
        .arg(&cwd)
        .args(asked)
        .output()
        .expect("the probe ran");
    let outside = String::from_utf8_lossy(&outside.stdout);
    assert_eq!(
        outside.trim(),
        asked.map(|one| format!("{one} ok")).join("\n")
    );
    let inside = openat2_in_the_chat(&mut p, &cwd, &asked);
    assert_eq!(inside, asked.map(|one| format!("{one} ENOSYS")).join("\n"));
    // What is refused is refused still, whatever its mode.
    let vault = format!("path::{}", p.s(&p.vault));
    std::fs::set_permissions(&p.vault, std::fs::Permissions::from_mode(0o200)).expect("its mode");
    let refused = openat2_in_the_chat(&mut p, &cwd, &[&vault]);
    assert_eq!(refused, format!("{vault} EACCES"));
}

/// #10456: in `/proc` too, `openat2` answers in the chat as the kernel does outside it: an ordinary
/// link there is followed, to the chat's own, and one of a process's is not where that is asked.
#[test]
fn openat2_answers_in_proc_as_the_kernel_does() {
    let mut p = project();
    let mut asked = Vec::new();
    for resolve in ["", "beneath", "in-root", "no-links", "no-magic", "no-xdev"] {
        for path in [
            "mounts",
            "net/tcp",
            "/proc/net/tcp",
            "/proc/mounts",
            "self/status",
            "self/cwd/repo/.git/config",
            "self/exe",
            "self/ns/mnt",
            "thread-self/stat",
            "thread-self/cwd/nothing",
            "version",
            "sys/kernel/ostype",
        ] {
            // What the kernel will not open for reading is answered otherwise, and tried by path.
            let kind = if path == "self/ns/mnt" {
                "folder"
            } else {
                "read"
            };
            asked.push(format!("{kind}:{resolve}:{path}"));
        }
        asked.push(format!("folder:{resolve}:net/"));
        asked.push(format!("path:{resolve}:self/exe"));
    }
    let proc = Path::new("/proc");
    let outside = Command::new(PROBE)
        .arg("openat2")
        .arg(proc)
        .args(&asked)
        .current_dir(&p.cwd)
        .output()
        .expect("the probe ran");
    let outside = String::from_utf8_lossy(&outside.stdout).trim().to_owned();
    for ok in [
        "read::mounts ok",
        "read:beneath:net/tcp ok",
        "read:no-magic:/proc/net/tcp ok",
    ] {
        assert!(outside.lines().any(|line| line == ok), "{ok}: {outside}");
    }
    let asked: Vec<&str> = asked.iter().map(String::as_str).collect();
    let inside = openat2_in_the_chat(&mut p, proc, &asked);
    let differ: Vec<String> = inside
        .lines()
        .zip(outside.lines())
        .filter(|(chat, kernel)| chat != kernel)
        .map(|(chat, kernel)| format!("in the chat: {chat}, the kernel: {kernel}"))
        .collect();
    assert_eq!(inside.lines().count(), asked.len(), "{inside}");
    assert!(differ.is_empty(), "{}", differ.join("\n"));
    // Opened by name as any program opens it: the chat's own, and never the wrap's.
    assert_eq!(p.run(&["read", "/proc/mounts"]), "ok");
    assert_eq!(p.run(&["read", "/proc/net/tcp"]), "ok");
}

/// #10456: a chat keeps the descriptor limit it was started with, whatever the supervisor raises its
/// own to, and a deep tree is still walked under a low one.
#[test]
fn a_low_descriptor_limit_is_the_chats_own_and_leaves_it_served() {
    let mut p = project();
    let deep = "d/".repeat(100);
    std::fs::create_dir_all(p.cwd.join(&deep)).expect("folders");
    std::fs::write(p.cwd.join(&deep).join("f"), "f").expect("a file");
    let port = p.proxy_port();
    let words = line(
        &p.profile(port),
        "/bin/sh".to_owned(),
        vec![
            "-c".to_owned(),
            format!("ulimit -Sn; {PROBE} openat2 . read:beneath:{deep}f"),
        ],
    );
    // The soft limit alone, and nothing added to the environment, as a shell would.
    let out = Command::new("prlimit")
        .args(["--nofile=256:", PROBE])
        .args(words)
        .env_clear()
        .envs(purlis_linux_sandbox::carried::carried(std::env::vars_os()))
        .current_dir(&p.cwd)
        .output()
        .expect("the wrap ran");
    let said = String::from_utf8_lossy(&out.stdout);
    assert_eq!(
        said.trim(),
        format!("256\nread:beneath:{deep}f ok"),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn the_supervisor_s_own_process_is_out_of_reach() {
    let mut p = project();
    let said = p.run(&["read", "/proc/self/status"]);
    assert_eq!(said, "ok");
    // The wrap's own process: the probe's parent.
    let script = format!(
        "{PROBE} read /proc/$PPID/environ; {PROBE} read /proc/1/environ; {PROBE} read /proc/$$/status; \
         {PROBE} read /proc/$PPID/stat; {PROBE} read /proc/$PPID/cwd/x; {PROBE} read /proc/$PPID/task/$PPID/environ; \
         {PROBE} read /proc/$PPID/cmdline; {PROBE} read /proc/$PPID/status; {PROBE} read-at /proc/$PPID cmdline; \
         {PROBE} read-at /proc/$PPID stat; {PROBE} path-then-read /proc/$PPID/cmdline; \
         {PROBE} path-then-read /proc/$PPID/stat"
    );
    let out = wrap(line(
        &{
            let port = p.proxy_port();
            p.profile(port)
        },
        "/bin/sh".to_owned(),
        vec!["-c".to_owned(), script],
    ))
    .current_dir(&p.cwd)
    .output()
    .expect("the wrap ran");
    let said = String::from_utf8_lossy(&out.stdout);
    let lines: Vec<&str> = said.lines().collect();
    // Of a process outside the sandbox, its `stat` alone, from the top of `/proc`, from its own
    // folder held already, or through a descriptor of one of its files held already.
    assert_eq!(
        lines,
        vec![
            "EACCES", "EACCES", "ok", "ok", "EACCES", "EACCES", "EACCES", "EACCES", "EACCES", "ok",
            "EACCES", "ok"
        ],
        "{said}"
    );
}

#[test]
fn a_file_held_by_name_stays_held_once_it_is_no_longer_linked() {
    let mut p = project();
    let key = p.cwd.join("held.key");
    std::fs::write(&key, "held").expect("a key");
    assert_eq!(p.run(&["read", "held.key"]), "EACCES");
    let port = p.proxy_port();
    let go = p.tmp.join("go");
    let reader = wrap(line(
        &p.profile(port),
        PROBE.to_owned(),
        vec!["path-wait-read".to_owned(), p.s(&key), p.s(&go)],
    ))
    .current_dir(&p.cwd)
    .stdout(std::process::Stdio::piped())
    .spawn()
    .expect("the wrap ran");
    std::thread::sleep(std::time::Duration::from_millis(500));
    std::fs::remove_file(&key).expect("unlinked");
    std::fs::write(&go, "").expect("go");
    let out = reader.wait_with_output().expect("it ends");
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "EACCES");
}

#[test]
fn a_pipe_made_in_the_chat_s_folder_works() {
    let mut p = project();
    assert_eq!(p.run(&["mkfifo", "pipe"]), "ok");
    assert_eq!(p.run(&["mkfifo", &p.s(&p.outside.join("pipe"))]), "EACCES");
}

#[test]
fn the_wrap_ends_with_its_program_s_status() {
    let p = project();
    let out = wrap(line(
        &p.profile(1),
        PROBE.to_owned(),
        vec!["exit".to_owned(), "7".to_owned()],
    ))
    .current_dir(&p.cwd)
    .output()
    .expect("the wrap ran");
    assert_eq!(out.status.code(), Some(7));
}

#[test]
fn a_profile_the_wrap_cannot_read_starts_nothing() {
    let p = project();
    let out = wrap(line(
        "(version 1)\n(allow file-write* (path-regex \"x\"))\n",
        PROBE.to_owned(),
        vec!["write".to_owned(), "never".to_owned()],
    ))
    .current_dir(&p.cwd)
    .output()
    .expect("the wrap ran");
    assert_eq!(out.status.code(), Some(126));
    assert!(String::from_utf8_lossy(&out.stderr).contains("nothing was started"));
    assert!(!p.cwd.join("never").exists());
}

#[test]
fn the_program_is_given_exactly_the_environment_purlis_carried_for_it() {
    let p = project();
    let out = Command::new(PROBE)
        .args(line(&p.profile(1), "/usr/bin/env".to_owned(), Vec::new()))
        .current_dir(&p.cwd)
        .env_clear()
        .envs(purlis_linux_sandbox::carried::carried([
            ("PATH", "/usr/bin:/bin"),
            ("ONLY", "this=and that"),
        ]))
        .output()
        .expect("the wrap ran");
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{said}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let mut given: Vec<&str> = said.lines().collect();
    given.sort_unstable();
    assert_eq!(given, ["ONLY=this=and that", "PATH=/usr/bin:/bin"]);
}

#[test]
fn a_wrap_started_with_an_environment_purlis_did_not_build_starts_nothing() {
    let p = project();
    let words = line(
        &p.profile(1),
        PROBE.to_owned(),
        vec!["write".to_owned(), "never".to_owned()],
    );
    // The chat's own, inherited whole; and carried, with a variable of the chat's beside it.
    let inherited = Command::new(PROBE)
        .args(&words)
        .current_dir(&p.cwd)
        .output()
        .expect("the wrap ran");
    let beside = wrap(&words)
        .env("LD_LIBRARY_PATH", &p.tmp)
        .current_dir(&p.cwd)
        .output()
        .expect("the wrap ran");
    for out in [inherited, beside] {
        assert_eq!(out.status.code(), Some(126));
        let said = String::from_utf8_lossy(&out.stderr);
        assert!(
            said.contains("an environment purlis did not build")
                && said.contains("nothing was started"),
            "{said}"
        );
    }
    assert!(!p.cwd.join("never").exists());
}

fn which(program: &str) -> Result<String, ()> {
    std::env::var_os("PATH")
        .into_iter()
        .flat_map(|path| std::env::split_paths(&path).collect::<Vec<_>>())
        .map(|dir| dir.join(program))
        .find(|it| it.is_file())
        .map(|it| it.display().to_string())
        .ok_or(())
}
