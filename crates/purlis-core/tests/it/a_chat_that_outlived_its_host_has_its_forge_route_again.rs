// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A chat that outlived its host reaches the forge again as it did, or not at all** (#10465): the
//! next host opens its route behind the socket, the sentinel and the certificate file the chat
//! holds, for no more repos than it had, and leaves no folder of it once the chat has ended.

use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::time::Duration;

use purlis_core::forge::hostroute::credential::{self, Given, HostRepo, Token};
use purlis_core::forge::hostroute::route::{HostRoute, Run};
use purlis_core::forge::proxy::listener::{ForwardAll, Wiring};
use purlis_core::forge::reopened::{self, Again, Held, Kept, Reopened};
use purlis_core::forgewire::{self, ExposeSecret as _, Inputs};
use purlis_session_protocol::forge::{Door, Forwarded, Opens};

use crate::support::forge_listener::{Answer, Fake};

const PROJECT: &str = "01JGFJJZ000000000000000000";
const EGRESS: &str = "http://127.0.0.1:50811";

/// Of a fine-grained token's shape, and worth nothing.
fn token() -> String {
    format!("{}{}", "github_pat_", "a".repeat(82))
}

/// This machine, and the folders both hosts keep there.
struct Machine {
    _dir: tempfile::TempDir,
    config: PathBuf,
    project: PathBuf,
    routes: PathBuf,
    forge: Arc<Fake>,
}

/// What a chat holds for as long as it runs, whichever host holds it.
struct Chat {
    socket: PathBuf,
    sentinel: String,
    ca: PathBuf,
    kept: serde_json::Value,
}

impl Machine {
    fn new() -> Self {
        // Short: a unix socket's path is.
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let [config, project] = ["config", "project"].map(|name| {
            let at = root.join(name);
            std::fs::create_dir_all(&at).unwrap();
            at
        });
        Self {
            _dir: dir,
            config,
            project,
            routes: root.join("routes"),
            forge: Arc::default(),
        }
    }

    /// Its credential for the project names `repos` from now on.
    fn holds_a_credential_for(&self, repos: &[&str]) {
        let repos = repos.iter().zip(7..).map(|(path, repo_id)| HostRepo {
            path: (*path).to_owned(),
            repo_id,
            default_branch: "main".to_owned(),
            node_id: None,
        });
        let given = Given {
            project: PROJECT.to_owned(),
            kind: "github".to_owned(),
            host: "github.com".to_owned(),
            token: Token::new(token()),
            repos: repos.collect(),
        };
        credential::set(&self.config, given).unwrap();
    }

    /// A chat on this machine's own route, whose host is then killed: the route's folder and its
    /// dead socket stay, and nothing answers.
    fn a_chat_on_its_own_route(&self) -> Chat {
        let run = Run {
            config_root: &self.config,
            project: PROJECT,
            root: &self.project,
            chat: "a-chat",
            run: "a-run",
            desktop: None,
            exe: "/usr/bin/purlis".into(),
            routes: &self.routes,
        };
        let (route, inputs) = HostRoute::open_with(run, Arc::new(ForwardAll), |wiring| wiring)
            .unwrap()
            .unwrap();
        let kept = Kept::of_host(&route, &inputs, None);
        self.its_host_is_killed(&inputs, kept, route)
    }

    /// A chat on its desktop's route, whose host is then killed.
    fn a_chat_on_its_desktops_route(&self, forwarded: &Forwarded) -> Chat {
        let (doors, inputs) = purlis_core::forge::forwarding::route_for(
            forwarded,
            no_window(),
            &self.routes,
            "/usr/bin/purlis".into(),
        )
        .unwrap();
        let kept = Kept::of_desktop(forwarded, &inputs);
        self.its_host_is_killed(&inputs, kept, doors)
    }

    fn its_host_is_killed<T>(&self, inputs: &Inputs, kept: Kept, route: T) -> Chat {
        let wiring = forgewire::compose(&inputs.route(EGRESS.to_owned()), &self.project).unwrap();
        let ca = wiring
            .env
            .iter()
            .find(|(name, _)| name == "GLAB_CA_CERT")
            .map(|(_, at)| PathBuf::from(at))
            .unwrap();
        let kept = kept
            .wired_by(&wiring.env, &self.project)
            .to_value()
            .unwrap();
        // A killed host removes nothing: its folder is put back as it was, with a socket nobody
        // answers on.
        let dir = inputs.gh_socket.parent().unwrap().to_path_buf();
        drop(route);
        assert!(!dir.exists());
        std::fs::create_dir(&dir).unwrap();
        private(&dir);
        drop(UnixListener::bind(&inputs.gh_socket).unwrap());
        Chat {
            socket: inputs.gh_socket.clone(),
            sentinel: inputs.sentinel.expose_secret().to_owned(),
            ca,
            kept,
        }
    }

    /// The next host takes `chat` back, with `opens` toward its window.
    fn takes_back(&self, chat: &Chat, opens: Option<Opens>) -> (Held, Result<Reopened, String>) {
        let again = Again {
            config_root: Some(&self.config),
            project: PROJECT,
            root: &self.project,
            chat: "a-chat",
            run: "a-run",
            opens,
            exe: "/usr/bin/purlis".into(),
            routes: &self.routes,
        };
        let forge = self.forge.clone();
        reopened::open_with(
            again,
            &chat.kept,
            Some(Arc::new(ForwardAll)),
            move |wiring| Wiring {
                upstream: forge,
                ..wiring
            },
        )
    }

    /// Notes `process` as the program of the chat whose route `kept` opens again.
    fn notes_who_uses(&self, kept: &serde_json::Value, process: u32) -> std::io::Result<()> {
        reopened::note_used(&self.routes, &self.project, kept, process)
    }

    /// The host that took `chat` back is killed too: what it held is let go of by nobody, and the
    /// chat is the next one's as that host kept it.
    fn it_is_killed_as_well(chat: &mut Chat, held: Held) {
        chat.kept = held.to_keep().expect("it keeps the chat's route").clone();
        std::mem::forget(held);
    }

    /// `chat`'s folders, as a host that is no process any more made them.
    fn made_by_a_host_that_is_gone(&self, chat: &mut Chat) {
        let pid = a_process_that_ended();
        let dir = self.routes.join(format!("{pid}-0a0b0c0d"));
        std::fs::rename(chat.socket.parent().unwrap(), &dir).unwrap();
        let wire = forgewire::wire_folder(&self.project).join(format!("chat-{pid}-0a0b0c0d"));
        std::fs::rename(chat.ca.parent().unwrap(), &wire).unwrap();
        chat.socket = dir.join(chat.socket.file_name().unwrap());
        chat.ca = wire.join(chat.ca.file_name().unwrap());
        chat.kept["dir"] = serde_json::json!(dir);
        chat.kept["socket"] = serde_json::json!(chat.socket);
        chat.kept["wire"] = serde_json::json!(wire);
    }

    /// How many folders of routes are left, the runs' and the chats' wiring.
    fn folders(&self) -> usize {
        [&self.routes, &forgewire::wire_folder(&self.project)]
            .into_iter()
            .map(|at| std::fs::read_dir(at).map_or(0, Iterator::count))
            .sum()
    }
}

/// The pid of a process that ran and has ended.
fn a_process_that_ended() -> u32 {
    let mut gone = purlis_core::forklock::spawn(&mut std::process::Command::new("true")).unwrap();
    let pid = gone.id();
    gone.wait().unwrap();
    pid
}

/// A program that runs until its input is closed, as it is once this test ends however it does.
fn a_program_that_runs() -> std::process::Child {
    let mut program = std::process::Command::new("cat");
    program.stdin(std::process::Stdio::piped());
    purlis_core::forklock::spawn(&mut program).unwrap()
}

fn private(dir: &Path) {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)).unwrap();
}

fn no_window() -> Opens {
    Arc::new(|_| Err(std::io::Error::other("the link has ended")))
}

fn a_desktops_route() -> Forwarded {
    Forwarded {
        sentinel: format!("purlis-sentinel-{}", "b".repeat(64)),
        ca: "-----BEGIN CERTIFICATE-----\nthe desktop's\n-----END CERTIFICATE-----\n".to_owned(),
        hosts: vec!["github.com".to_owned()],
        repos: Vec::new(),
    }
}

/// What the chat's `gh` is answered on the socket it has always had.
fn asked(chat: &Chat, target: &str) -> String {
    let mut gh = UnixStream::connect(&chat.socket).unwrap();
    gh.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    write!(
        gh,
        "GET {target} HTTP/1.1\r\nHost: api.github.localhost\r\nAuthorization: token {}\r\n\
         Connection: close\r\n\r\n",
        chat.sentinel
    )
    .unwrap();
    let mut answer = String::new();
    gh.read_to_string(&mut answer).unwrap();
    answer
}

#[test]
fn on_the_hosts_own_token_it_reaches_the_forge_by_what_it_holds_already() {
    purlis_core::unsteered!();
    let machine = Machine::new();
    machine.holds_a_credential_for(&["acme/app"]);
    let chat = machine.a_chat_on_its_own_route();
    let trusted = std::fs::read_to_string(&chat.ca).unwrap();
    machine.forge.answer(Answer::ok("[]"));

    let (held, opened) = machine.takes_back(&chat, None);
    let opened = opened.map(|opened| opened.door).unwrap();

    assert!(opened.ip().is_loopback());
    let answer = asked(&chat, "/repos/acme/app/pulls");
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    let now = std::fs::read_to_string(&chat.ca).unwrap();
    assert!(now.starts_with("-----BEGIN CERTIFICATE-----"), "{now}");
    assert_ne!(
        now, trusted,
        "the last host's authority went with its key, and the chat trusts the new one"
    );

    drop(held);
    assert!(UnixStream::connect(&chat.socket).is_err());
    assert_eq!(machine.folders(), 0, "none is left once its chat has ended");
}

/// Its credential may have been given again meanwhile, for other repos.
#[test]
fn on_the_hosts_own_token_it_reaches_no_repo_it_did_not_have() {
    purlis_core::unsteered!();
    let machine = Machine::new();
    machine.holds_a_credential_for(&["acme/app"]);
    let chat = machine.a_chat_on_its_own_route();
    machine.holds_a_credential_for(&["acme/app", "acme/other"]);

    let (_held, opened) = machine.takes_back(&chat, None);
    assert!(opened.is_ok());

    let answer = asked(&chat, "/repos/acme/other/pulls");
    assert!(answer.starts_with("HTTP/1.1 403"), "{answer}");
    assert!(machine.forge.requests().is_empty());
}

/// Not even the desktop's, which a chat started now would have instead.
#[test]
fn with_its_credential_gone_it_has_no_route_and_no_other_in_its_place() {
    purlis_core::unsteered!();
    let machine = Machine::new();
    machine.holds_a_credential_for(&["acme/app"]);
    let chat = machine.a_chat_on_its_own_route();
    credential::revoke_all(&machine.config).unwrap();
    let (tell, told) = mpsc::channel::<Door>();
    let window: Opens = Arc::new(move |door| {
        let _ = tell.send(door);
        Err(std::io::Error::other("not asked for"))
    });

    let (held, opened) = machine.takes_back(&chat, Some(window));

    assert!(opened.is_err());
    assert!(UnixStream::connect(&chat.socket).is_err());
    assert!(told.try_recv().is_err(), "the desktop is not asked");
    drop(held);
    assert_eq!(machine.folders(), 0);
}

#[test]
fn over_the_link_its_connections_reach_its_window_as_before() {
    purlis_core::unsteered!();
    let machine = Machine::new();
    let chat = machine.a_chat_on_its_desktops_route(&a_desktops_route());
    let trusted = std::fs::read_to_string(&chat.ca).unwrap();
    let (tell, told) = mpsc::channel();
    let window: Opens = Arc::new(move |door| {
        let (near, far) = UnixStream::pair()?;
        let _ = tell.send((door, far));
        Ok(near)
    });

    let (held, opened) = machine.takes_back(&chat, Some(window));
    assert!(opened.is_ok());

    let mut gh = UnixStream::connect(&chat.socket).unwrap();
    gh.write_all(b"GET /user HTTP/1.1\r\n\r\n").unwrap();
    let (door, mut far) = told.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(door, Door::Plain);
    let mut request = [0; 14];
    far.read_exact(&mut request).unwrap();
    assert_eq!(&request, b"GET /user HTTP");
    assert_eq!(std::fs::read_to_string(&chat.ca).unwrap(), trusted);

    drop((gh, far, held));
    assert_eq!(machine.folders(), 0);
}

/// The host's own token is there, and is not what the chat was given.
#[test]
fn a_desktops_route_no_window_can_carry_stays_closed() {
    purlis_core::unsteered!();
    let machine = Machine::new();
    machine.holds_a_credential_for(&["acme/app"]);
    let chat = machine.a_chat_on_its_desktops_route(&a_desktops_route());

    let (held, opened) = machine.takes_back(&chat, None);

    assert!(opened.is_err());
    assert!(UnixStream::connect(&chat.socket).is_err());
    drop(held);
    assert_eq!(machine.folders(), 0);
}

/// A repo deleted and made again at the same path is another one, which it never had.
#[test]
fn on_the_hosts_own_token_it_has_no_other_repo_at_the_path_of_its_own() {
    purlis_core::unsteered!();
    let machine = Machine::new();
    machine.holds_a_credential_for(&["acme/app"]);
    let chat = machine.a_chat_on_its_own_route();
    // The forge's id of it is by its place here, so it has another now.
    machine.holds_a_credential_for(&["acme/other", "acme/app"]);

    let (_held, opened) = machine.takes_back(&chat, None);

    assert!(opened.is_err());
    assert!(UnixStream::connect(&chat.socket).is_err());
}

/// #10603: each host has it for what the one just before had, not what the first did.
#[test]
fn on_the_hosts_own_token_a_repo_lost_at_one_restart_is_not_back_at_the_next() {
    purlis_core::unsteered!();
    let machine = Machine::new();
    machine.holds_a_credential_for(&["acme/app", "acme/other"]);
    let mut chat = machine.a_chat_on_its_own_route();
    machine.holds_a_credential_for(&["acme/app"]);
    let (held, opened) = machine.takes_back(&chat, None);
    assert!(opened.is_ok());
    Machine::it_is_killed_as_well(&mut chat, held);
    machine.holds_a_credential_for(&["acme/app", "acme/other"]);
    machine.forge.answer(Answer::ok("[]"));

    let (_held, opened) = machine.takes_back(&chat, None);
    assert!(opened.is_ok());

    let lost = asked(&chat, "/repos/acme/other/pulls");
    assert!(lost.starts_with("HTTP/1.1 403"), "{lost}");
    assert!(machine.forge.requests().is_empty());
    let kept = asked(&chat, "/repos/acme/app/pulls");
    assert!(kept.starts_with("HTTP/1.1 200"), "{kept}");
}

/// #10603: the same for a branch protected at one restart and no more at the next.
#[test]
fn on_the_hosts_own_token_a_branch_protected_at_one_restart_is_at_the_next() {
    purlis_core::unsteered!();
    let machine = Machine::new();
    machine.holds_a_credential_for(&["acme/app"]);
    let protects = |branch: &str| {
        let settings = format!("schema = 1\n[risk]\nprotected_branches = [\"{branch}\"]\n");
        std::fs::write(machine.project.join("charter.toml"), settings).unwrap();
    };
    protects("release");
    let mut chat = machine.a_chat_on_its_own_route();
    for branch in ["hotfix", "next"] {
        protects(branch);
        let (held, opened) = machine.takes_back(&chat, None);
        assert!(opened.is_ok());
        Machine::it_is_killed_as_well(&mut chat, held);
    }

    let protected = &chat.kept["route"]["Host"]["repos"][0]["protected"];
    let mut protected: Vec<String> = serde_json::from_value(protected.clone()).unwrap();
    protected.sort_unstable();
    protected.dedup();
    assert_eq!(protected, ["hotfix", "main", "next", "release"]);
}

/// #10603: with its credential back it would have what it did not have just before.
#[test]
fn on_the_hosts_own_token_one_that_stayed_closed_is_not_opened_at_the_next_restart() {
    purlis_core::unsteered!();
    let machine = Machine::new();
    machine.holds_a_credential_for(&["acme/app"]);
    let mut chat = machine.a_chat_on_its_own_route();
    credential::revoke_all(&machine.config).unwrap();
    let (held, opened) = machine.takes_back(&chat, None);
    assert!(opened.is_err());
    Machine::it_is_killed_as_well(&mut chat, held);
    machine.holds_a_credential_for(&["acme/app"]);

    let (held, opened) = machine.takes_back(&chat, None);

    let why = opened.err().expect("it stays closed");
    assert!(why.contains("stayed closed"), "{why}");
    drop(held);
    assert_eq!(machine.folders(), 0, "its folders are held all the same");
}

/// #10603: another purlis sweeps after its host crashed and before the next one starts.
#[test]
fn a_sweep_between_its_hosts_crash_and_the_next_start_leaves_its_route() {
    purlis_core::unsteered!();
    let machine = Machine::new();
    machine.holds_a_credential_for(&["acme/app"]);
    let mut chat = machine.a_chat_on_its_own_route();
    machine.made_by_a_host_that_is_gone(&mut chat);
    let mut program = a_program_that_runs();
    machine.notes_who_uses(&chat.kept, program.id()).unwrap();

    reopened::sweep(Some(&machine.routes), &[&machine.project], &[]);

    let (held, opened) = machine.takes_back(&chat, None);
    let opened = opened.map(|opened| opened.door);
    assert!(opened.is_ok(), "{opened:?}");
    drop(program.stdin.take());
    program.wait().unwrap();
    std::mem::forget(held);

    // That host is gone for good, and so is the chat: this process is the one it noted.
    for folder in [chat.socket.parent().unwrap(), chat.ca.parent().unwrap()] {
        std::fs::remove_file(folder.join("held-by")).unwrap();
    }
    reopened::sweep(Some(&machine.routes), &[&machine.project], &[]);
    assert_eq!(machine.folders(), 0, "a route whose chat has ended goes");
}

/// Its host's log says why a route stays closed, and the sentinel is in what is kept of it.
#[test]
fn why_it_stays_closed_never_says_what_the_chat_proves_itself_with() {
    purlis_core::unsteered!();
    let machine = Machine::new();
    machine.holds_a_credential_for(&["acme/app"]);
    let mut chat = machine.a_chat_on_its_own_route();
    // Kept where something else is read: what a reader names as it refuses it.
    let sentinel = chat.sentinel.clone();
    chat.kept["route"]["Host"]["repos"] = serde_json::json!(sentinel);

    let (_held, opened) = machine.takes_back(&chat, None);

    let why = opened.err().unwrap();
    assert!(!why.contains(&sentinel), "it says the sentinel");
}

/// The first host's too, where no restart ever comes: and nothing another variable names goes.
#[test]
fn the_wire_folder_of_a_chat_goes_with_it_from_its_first_host_on() {
    purlis_core::unsteered!();
    let machine = Machine::new();
    let mine = machine.project.join("mine");
    std::fs::create_dir(&mine).unwrap();
    let (doors, inputs) = purlis_core::forge::forwarding::route_for(
        &a_desktops_route(),
        no_window(),
        &machine.routes,
        "/usr/bin/purlis".into(),
    )
    .unwrap();
    let kept = Kept::of_desktop(&a_desktops_route(), &inputs);
    let held = (doors, kept.wire_folder());
    let wiring = forgewire::compose(&inputs.route(EGRESS.to_owned()), &machine.project).unwrap();
    let mut env = vec![(
        "GLAB_CA_CERT".to_owned(),
        mine.join("ca.pem").to_str().unwrap().to_owned(),
    )];
    env.extend(wiring.env);
    let _kept = kept.wired_by(&env, &machine.project);
    assert_eq!(machine.folders(), 2);

    drop(held);

    assert_eq!(machine.folders(), 0);
    assert!(mine.exists());
}

/// What is kept is sealed, and still names only what purlis makes in the places it makes it.
#[test]
fn what_is_kept_removes_no_folder_that_is_not_a_routes() {
    purlis_core::unsteered!();
    let machine = Machine::new();
    let mine = machine.project.join("1234-0a0b0c0d");
    std::fs::create_dir(&mine).unwrap();
    std::fs::create_dir_all(&machine.routes).unwrap();
    let linked = machine.routes.join("1234-0a0b0c0d");
    std::os::unix::fs::symlink(&mine, &linked).unwrap();
    let notes = machine.routes.join("notes");
    std::fs::create_dir(&notes).unwrap();

    for dir in [&mine, &linked, &notes] {
        let chat = Chat {
            socket: dir.join("gh.sock"),
            sentinel: String::new(),
            ca: PathBuf::new(),
            kept: serde_json::json!({
                "by": env!("CARGO_PKG_VERSION"),
                "dir": dir,
                "socket": dir.join("gh.sock"),
                "wire": null,
                "route": {"Desktop": a_desktops_route()},
            }),
        };
        let (held, opened) = machine.takes_back(&chat, Some(no_window()));
        assert!(opened.is_err(), "{}", dir.display());
        drop(held);
        assert!(dir.exists(), "{} was removed", dir.display());
    }
}

#[test]
fn what_an_ended_chats_route_left_is_swept_and_a_held_ones_is_not() {
    purlis_core::unsteered!();
    let machine = Machine::new();
    let wires = forgewire::wire_folder(&machine.project);
    // A process that has ended made each of them, as a host before this one did.
    let pid = a_process_that_ended();
    let [left, held, used] = ["0a0b0c0d", "0e0f0a0b", "0c0d0e0f"].map(|id| {
        [
            machine.routes.join(format!("{pid}-{id}")),
            wires.join(format!("chat-{pid}-{id}")),
        ]
    });
    for at in left.iter().chain(&held).chain(&used) {
        std::fs::create_dir_all(at).unwrap();
    }
    for at in &held {
        forgewire::note_held(at).unwrap();
    }
    // A host's crash leaves its chat's program running (#10603).
    let mut program = a_program_that_runs();
    for at in &used {
        forgewire::note_used(at, program.id()).unwrap();
    }
    let sweep = |ended: &[u32]| {
        reopened::sweep(Some(&machine.routes), &[&machine.project], ended);
    };

    sweep(&[]);

    assert!(left.iter().all(|at| !at.exists()), "{left:?}");
    assert!(held.iter().all(|at| at.exists()), "{held:?}");
    assert!(used.iter().all(|at| at.exists()), "{used:?}");

    // One its host has just ended may take a moment to go, and uses nothing.
    sweep(&[program.id()]);

    assert!(used.iter().all(|at| !at.exists()), "{used:?}");
    assert!(held.iter().all(|at| at.exists()), "{held:?}");
    drop(program.stdin.take());
    program.wait().unwrap();
}

/// A program a host ended is told by its pid, and a folder's maker and its holder are other
/// processes: one of them that runs under that number keeps its folder (#10603).
#[test]
fn a_folder_made_or_held_by_a_process_that_runs_stays_though_its_pid_is_said_to_have_ended() {
    purlis_core::unsteered!();
    let machine = Machine::new();
    let wires = forgewire::wire_folder(&machine.project);
    let gone = a_process_that_ended();
    let mut runs = a_program_that_runs();
    let [made, held] = [(runs.id(), "0a0b0c0d"), (gone, "0e0f0a0b")].map(|(maker, id)| {
        [
            machine.routes.join(format!("{maker}-{id}")),
            wires.join(format!("chat-{maker}-{id}")),
        ]
    });
    for at in made.iter().chain(&held) {
        std::fs::create_dir_all(at).unwrap();
    }
    for at in &held {
        std::fs::write(at.join("held-by"), runs.id().to_string()).unwrap();
    }

    reopened::sweep(Some(&machine.routes), &[&machine.project], &[runs.id()]);

    let left = |folders: &[PathBuf]| folders.iter().filter(|at| at.exists()).count();
    let stayed = (left(&made), left(&held));
    drop(runs.stdin.take());
    runs.wait().unwrap();
    assert_eq!(stayed, (2, 2), "of those it made, and those it holds");
}

/// #10781: after a reboot, or once the chat's program has ended, its number may be anyone's.
#[test]
fn a_folder_whose_users_pid_is_another_process_now_is_swept() {
    purlis_core::unsteered!();
    let machine = Machine::new();
    let wires = forgewire::wire_folder(&machine.project);
    let gone = a_process_that_ended();
    let mut runs = a_program_that_runs();
    let made = ["0a0b0c0d", "0e0f0a0b", "0c0d0e0f"].map(|id| {
        [
            machine.routes.join(format!("{gone}-{id}")),
            wires.join(format!("chat-{gone}-{id}")),
        ]
    });
    for at in made.iter().flatten() {
        std::fs::create_dir_all(at).unwrap();
        forgewire::note_used(at, runs.id()).unwrap();
    }
    let [the_same, another_boot, another_start] = &made;
    for (folders, field) in [(another_boot, "boot"), (another_start, "process_started")] {
        for at in folders {
            let note = at.join("used-by");
            let said = std::fs::read(&note).unwrap();
            let mut said: serde_json::Value = serde_json::from_slice(&said).unwrap();
            assert!(said.is_object(), "it names no more than a pid: {said}");
            said[field] = serde_json::json!("another");
            std::fs::write(&note, said.to_string()).unwrap();
        }
    }

    reopened::sweep(Some(&machine.routes), &[&machine.project], &[]);

    let left = [the_same, another_boot, another_start]
        .map(|folders| folders.iter().filter(|at| at.exists()).count());
    drop(runs.stdin.take());
    runs.wait().unwrap();
    assert_eq!(left, [2, 0, 0], "the same, another boot, another start");
}

/// #10781: as the host that takes the chat back writes through none ([`reopened::open`]).
#[test]
fn who_uses_a_route_is_noted_through_no_link() {
    purlis_core::unsteered!();
    let machine = Machine::new();
    let elsewhere = machine.project.join("elsewhere");
    let its_own = elsewhere.join("chat-1234-0a0b0c0d");
    std::fs::create_dir_all(&its_own).unwrap();
    let run = machine.routes.join("1234-0a0b0c0d");
    std::fs::create_dir_all(&run).unwrap();
    let linked_run = machine.routes.join("1234-0e0f0a0b");
    std::os::unix::fs::symlink(&elsewhere, &linked_run).unwrap();
    // The folder of every chat's wiring is the link, and the chat's own in it is a real one.
    let wires = forgewire::wire_folder(&machine.project);
    std::fs::create_dir_all(wires.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(&elsewhere, &wires).unwrap();
    let wire = wires.join("chat-1234-0a0b0c0d");

    for (dir, wire) in [(&run, Some(&wire)), (&linked_run, None)] {
        let kept = serde_json::json!({
            "by": env!("CARGO_PKG_VERSION"),
            "dir": dir,
            "socket": dir.join("gh.sock"),
            "wire": wire,
            "route": {"Desktop": a_desktops_route()},
        });
        let noted = machine.notes_who_uses(&kept, std::process::id());
        assert!(noted.is_err(), "{}", dir.display());
    }

    for at in [&elsewhere, &its_own, &run] {
        assert!(!at.join("used-by").exists(), "{}", at.display());
    }
}

/// #10603: a route one host could not even hold the folder of is the next one's for no repo.
#[test]
fn a_route_whose_folder_could_not_be_held_is_given_on_with_no_repo() {
    purlis_core::unsteered!();
    let machine = Machine::new();
    let dir = machine.routes.join("1234-0a0b0c0d");
    let had = serde_json::json!({
        "host": "github.com", "port": 443, "path": "acme/app", "id": 7, "github": true,
        "protected": ["main"],
    });
    let chat = Chat {
        socket: dir.join("gh.sock"),
        sentinel: String::new(),
        ca: PathBuf::new(),
        kept: serde_json::json!({
            "by": env!("CARGO_PKG_VERSION"),
            "dir": dir,
            "socket": dir.join("gh.sock"),
            "wire": null,
            "route": {"Host": {"sentinel": "its own", "repos": [had], "desktop": null}},
        }),
    };

    let (held, opened) = machine.takes_back(&chat, None);

    assert!(opened.is_err(), "its folder is not there");
    let given_on = held.to_keep().expect("it reads back");
    assert_eq!(given_on["route"]["Host"]["repos"], serde_json::json!([]));
}

/// A project's own files are read as it is opened, so a note there is never followed elsewhere.
#[test]
fn a_note_that_is_a_link_holds_no_folder() {
    purlis_core::unsteered!();
    let machine = Machine::new();
    let pid = a_process_that_ended();
    let note = machine.project.join("note");
    std::fs::write(&note, std::process::id().to_string()).unwrap();
    let left = [
        machine.routes.join(format!("{pid}-0a0b0c0d")),
        forgewire::wire_folder(&machine.project).join(format!("chat-{pid}-0a0b0c0d")),
    ];
    for at in &left {
        std::fs::create_dir_all(at).unwrap();
        std::os::unix::fs::symlink(&note, at.join("held-by")).unwrap();
    }

    reopened::sweep(Some(&machine.routes), &[&machine.project], &[]);

    assert!(left.iter().all(|at| !at.exists()), "{left:?}");
    assert!(note.exists());
}
