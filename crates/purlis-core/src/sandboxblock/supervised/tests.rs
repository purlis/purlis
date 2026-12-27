// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A call the Linux wrap's supervisor refused becomes the block macOS's kernel line of the same
//! refusal becomes: the same operation, kind, target and owner, so the window offers the same.

use super::*;
use crate::sandboxblock::denial::Denial;
use std::path::Path;

const ROOT: &str = "/home/dev/plane";
const CHAT: &str = "/home/dev/plane/workspaces/alpha/repo";
const HOME: &str = "/home/dev";

fn place() -> Place<'static> {
    Place {
        root: Path::new(ROOT),
        chat: Path::new(CHAT),
        cwd: Path::new(CHAT),
        home: Some(Path::new(HOME)),
    }
}

fn refused(operation: &'static str, target: &str, process: &str) -> Refusal {
    Refusal {
        operation,
        target: target.to_owned(),
        process: Some(process.to_owned()),
    }
}

/// What macOS's kernel line of the same refusal sorts to.
fn as_seatbelt_says_it(line: &str) -> (Block, Option<String>) {
    Denial::of_line(line)
        .expect("a kernel line")
        .block(&place())
}

#[test]
fn a_refused_write_outside_the_project_is_the_block_seatbelt_s_line_of_it_is() {
    let told = block_of(
        &refused("file-write-create", "/home/dev/outside", "touch"),
        &place(),
    );
    assert_eq!(
        told,
        Some((
            Block {
                operation: Operation::Write,
                kind: Kind::Home,
                ours: false,
            },
            Some("/home/dev/outside".to_owned()),
        ))
    );
    assert_eq!(
        told,
        Some(as_seatbelt_says_it(
            "Sandbox: touch(4120) deny(1) file-write-create /home/dev/outside"
        ))
    );
}

#[test]
fn a_refused_write_of_the_project_s_own_files_names_the_path_a_grant_would() {
    let told = block_of(
        &refused(
            "file-write-data",
            "/home/dev/plane/workspaces/beta/notes.md",
            "sh",
        ),
        &place(),
    );
    assert_eq!(
        told,
        Some((
            Block {
                operation: Operation::Write,
                kind: Kind::ProjectFiles,
                ours: false,
            },
            Some("/home/dev/plane/workspaces/beta/notes.md".to_owned()),
        ))
    );
}

#[test]
fn a_refused_file_no_longer_linked_is_named_by_the_name_it_had() {
    // The kernel names such a file with " (deleted)" after its last name.
    for (operation, named, kind, had) in [
        (
            "file-write-data",
            "/home/dev/plane/workspaces/beta/notes.md (deleted)",
            Kind::ProjectFiles,
            "/home/dev/plane/workspaces/beta/notes.md",
        ),
        (
            "file-write-data",
            "/home/dev/outside.log (deleted)",
            Kind::Home,
            "/home/dev/outside.log",
        ),
    ] {
        let told = block_of(&refused(operation, named, "sh"), &place());
        assert_eq!(
            told,
            Some((
                Block {
                    operation: Operation::Write,
                    kind,
                    ours: false,
                },
                Some(had.to_owned()),
            )),
            "{named}"
        );
    }
}

/// A protected file no longer linked is sorted by the name it had (#2574): a protected file, so
/// its Notice offers no Allow, as for the same file still linked.
#[test]
fn a_refused_protected_file_no_longer_linked_is_sorted_by_the_name_it_had() {
    for had in [
        "/home/dev/plane/workspaces/alpha/repo/.git/config",
        "/home/dev/plane/workspaces/alpha/repo/.vscode/settings.json",
    ] {
        let linked = block_of(&refused("file-write-data", had, "sh"), &place());
        let unlinked = block_of(
            &refused("file-write-data", &format!("{had} (deleted)"), "sh"),
            &place(),
        );

        assert_eq!(
            unlinked,
            Some((
                Block {
                    operation: Operation::Write,
                    kind: Kind::ProtectedFile,
                    ours: false,
                },
                None,
            )),
            "{had}"
        );
        assert_eq!(unlinked, linked, "{had}");
    }
}

/// The system's name lookup is told as a lookup with nothing to allow (#2428), under the name
/// a resolver socket had as well (#2574).
#[test]
fn a_refused_resolver_socket_no_longer_linked_is_a_lookup_with_nothing_to_allow() {
    for socket in [
        "/run/nscd/socket",
        "/run/systemd/resolve/io.systemd.Resolve",
    ] {
        let told = block_of(
            &refused("network-outbound", &format!("{socket} (deleted)"), "curl"),
            &place(),
        );

        assert_eq!(
            told,
            Some((
                Block {
                    operation: Operation::Lookup,
                    kind: Kind::Host,
                    ours: false,
                },
                None,
            )),
            "{socket}"
        );
    }
}

#[test]
fn a_refused_socket_no_longer_linked_is_named_by_the_path_it_had() {
    let told = block_of(
        &refused(
            "network-outbound",
            "/home/dev/run/agent.sock (deleted)",
            "sh",
        ),
        &place(),
    );
    assert_eq!(
        told.and_then(|(block, target)| (block.kind == Kind::LocalSocket).then_some(target)),
        Some(Some("/home/dev/run/agent.sock".to_owned()))
    );
}

#[test]
fn a_refused_read_of_purlis_s_state_names_nothing_to_allow() {
    assert_eq!(
        block_of(
            &refused(
                "file-read-data",
                "/home/dev/plane/.purlis/vaults/ops.json",
                "cat"
            ),
            &place(),
        ),
        Some((
            Block {
                operation: Operation::Read,
                kind: Kind::ProjectState,
                ours: false,
            },
            None,
        ))
    );
}

#[test]
fn a_refusal_of_purlis_s_own_process_is_purlis_s_own_and_names_nothing() {
    assert_eq!(
        block_of(
            &refused("file-write-create", "/home/dev/outside", "purlis"),
            &place(),
        ),
        Some((
            Block {
                operation: Operation::Write,
                kind: Kind::Home,
                ours: true,
            },
            None,
        ))
    );
}

#[test]
fn a_refusal_whose_process_could_not_be_read_is_the_chat_s() {
    let mut refusal = refused("file-write-create", "/home/dev/outside", "x");
    refusal.process = None;
    let (block, _) = block_of(&refusal, &place()).expect("a block");
    assert!(!block.ours);
}

#[test]
fn a_refused_socket_and_a_refused_service_on_this_machine_name_what_a_grant_would() {
    assert_eq!(
        block_of(
            &refused("network-outbound", "/var/run/docker.sock", "docker"),
            &place()
        ),
        Some((
            Block {
                operation: Operation::Connect,
                kind: Kind::LocalSocket,
                ours: false,
            },
            Some("/var/run/docker.sock".to_owned()),
        ))
    );
    for at in ["127.0.0.1:5432", "[::1]:5432"] {
        assert_eq!(
            block_of(&refused("network-outbound", at, "psql"), &place()),
            Some((
                Block {
                    operation: Operation::Connect,
                    kind: Kind::LocalService,
                    ours: false,
                },
                Some("5432".to_owned()),
            )),
            "{at}"
        );
    }
}

#[test]
fn a_refused_connection_to_an_internet_address_is_one_past_the_proxy_that_names_its_address() {
    // The chat reaches the internet through purlis's proxy alone, which tells the hosts it
    // refuses by name; an address a program dialled past it is no host to allow, and is told
    // as what it is (#2423).
    for (named, address) in [
        ("93.184.216.34:443", "93.184.216.34:443"),
        ("[2606:2800:220:1::1]:80", "[2606:2800:220:1::1]:80"),
    ] {
        let told = block_of(&refused("network-outbound", named, "curl"), &place());
        assert_eq!(
            told,
            Some((
                Block {
                    operation: Operation::Connect,
                    kind: Kind::Address,
                    ours: false,
                },
                Some(address.to_owned()),
            )),
            "{named}"
        );
        let (block, _) = told.expect("told");
        assert!(tells(&block));
        assert!(!crate::sandboxblock::is_the_proxys(&block));
        assert_eq!(
            block.said(),
            "a connection to an internet address by a program that does not go through the \
             sandbox's proxy"
        );
    }
}

#[test]
fn a_refused_connection_to_this_machine_s_own_address_is_said_as_this_machine_s() {
    let connect = |kind| Block {
        operation: Operation::Connect,
        kind,
        ours: false,
    };
    for (named, kind, target, said) in [
        (
            "(this machine) 192.168.1.7:5432",
            Kind::OwnAddress,
            Some("192.168.1.7:5432"),
            "a connection to one of this machine's own network addresses",
        ),
        (
            "(this machine's addresses could not be read)",
            Kind::UnreadAddresses,
            None,
            "a connection to an address purlis could not check, because it could not read this \
             machine's own network addresses",
        ),
    ] {
        let told = block_of(&refused("network-outbound", named, "psql"), &place());
        assert_eq!(told, Some((connect(kind), target.map(str::to_owned))));
        assert!(tells(&connect(kind)));
        assert_eq!(connect(kind).said(), said);
    }
}

#[test]
fn a_refused_socket_of_the_system_s_name_lookup_is_a_lookup_past_the_proxy() {
    // On a host whose lookups go through a local socket, a program's own lookup is refused at
    // that socket: the block a lookup past the proxy is, with no host, since the supervisor
    // never sees the name (#2428).
    for socket in [
        "/run/systemd/resolve/io.systemd.Resolve",
        "/run/nscd/socket",
        "/var/run/nscd/socket",
        "/var/lib/sss/pipes/nss",
        "/run/avahi-daemon/socket",
    ] {
        assert_eq!(
            block_of(&refused("network-outbound", socket, "curl"), &place()),
            Some((
                Block {
                    operation: Operation::Lookup,
                    kind: Kind::Host,
                    ours: false,
                },
                None,
            )),
            "{socket}"
        );
    }
    // Any other socket is a local socket still.
    assert_eq!(
        block_of(
            &refused("network-outbound", "/run/docker.sock", "docker"),
            &place()
        )
        .map(|(block, _)| block.kind),
        Some(Kind::LocalSocket)
    );
}

#[test]
fn nothing_is_told_from_a_chat_the_app_did_not_start_sandboxed_or_that_names_no_socket() {
    let full = |name: &str| -> Option<String> {
        match name {
            crate::hookwire::SANDBOXED_ENV => Some("1".to_owned()),
            crate::hookwire::SOCKET_ENV => Some("/run/purlis/hooks.sock".to_owned()),
            crate::hookwire::CHAT_ENV => Some("7".to_owned()),
            crate::hookwire::HARNESS_ENV => Some("codex".to_owned()),
            CHAT_DIR_ENV => Some(CHAT.to_owned()),
            "HOME" => Some(HOME.to_owned()),
            _ => None,
        }
    };
    let here = Path::new(CHAT);
    assert!(teller_in(&full, here).is_some());
    for missing in [
        crate::hookwire::SANDBOXED_ENV,
        crate::hookwire::SOCKET_ENV,
        crate::hookwire::CHAT_ENV,
        CHAT_DIR_ENV,
    ] {
        let without = |name: &str| (name != missing).then(|| full(name)).flatten();
        assert!(teller_in(&without, here).is_none(), "without {missing}");
    }
    let relative = |name: &str| {
        if name == CHAT_DIR_ENV {
            Some("workspaces/alpha/repo".to_owned())
        } else {
            full(name)
        }
    };
    assert!(
        teller_in(&relative, here).is_none(),
        "a chat folder that is not absolute"
    );
}

/// A sandboxed chat's environment, as the wrap carries it: its project at `root`, and its fence
/// at `fence`.
fn fenced_chat(root: &str, fence: &str) -> impl Fn(&str) -> Option<String> {
    let (root, fence) = (root.to_owned(), fence.to_owned());
    move |name: &str| match name {
        crate::hookwire::SANDBOXED_ENV => Some("1".to_owned()),
        crate::hookwire::SOCKET_ENV => Some("/run/purlis/hooks.sock".to_owned()),
        crate::hookwire::CHAT_ENV => Some("7".to_owned()),
        crate::fence::VAR => Some(fence.clone()),
        "PURLIS_ROOT" => Some(root.clone()),
        CHAT_DIR_ENV => Some(CHAT.to_owned()),
        _ => None,
    }
}

/// #10593: the wrap's own environment names no fence, so a chat's project was held to the
/// temporary folder there, and each chat of a run whose tree is anywhere else ended as it started.
#[test]
fn a_chat_s_project_is_held_to_the_fence_the_chat_was_started_with() {
    // `ROOT` is outside this process's own fence and inside the chat's.
    assert!(!crate::fence::inside(
        Path::new(ROOT),
        &crate::fence::fence()
    ));
    assert!(sorter_in(&fenced_chat(ROOT, HOME), Path::new(CHAT)).is_some());
}

/// The chat's fence in place of this process's own, never beside it: a project only this
/// process's own fence holds is refused.
#[test]
#[should_panic(expected = "a fenced build refused to resolve the plane")]
fn a_chat_s_project_outside_the_chat_s_fence_is_refused_wherever_this_process_may_act() {
    let own = tempfile::tempdir().expect("a folder inside this process's own fence");
    let root = own.path().display().to_string();
    let _ = sorter_in(&fenced_chat(&root, HOME), Path::new(CHAT));
}

/// #2460 review: the wrap starts with nothing of the chat's, so what a refusal is sorted against
/// is read from the environment it carries for the chat, never its own: the project the chat's
/// `PURLIS_ROOT` names, wherever its folder is, and the chat's own temporary folder.
#[test]
fn a_refusal_is_sorted_against_the_project_and_temp_folder_the_chat_was_started_with() {
    let base = tempfile::tempdir().expect("a folder");
    let base = base.path().canonicalize().expect("real");
    let root = base.join("plane");
    let chat = base.join("checkouts/repo");
    let tmp = base.join("chat-tmp");
    for folder in [&root, &chat, &tmp] {
        std::fs::create_dir_all(folder).expect("a folder");
    }
    let (root_s, chat_s, tmp_s) = (
        root.display().to_string(),
        chat.display().to_string(),
        tmp.display().to_string(),
    );
    let env = |name: &str| -> Option<String> {
        match name {
            crate::hookwire::SANDBOXED_ENV => Some("1".to_owned()),
            crate::hookwire::SOCKET_ENV => Some("/run/purlis/hooks.sock".to_owned()),
            crate::hookwire::CHAT_ENV => Some("7".to_owned()),
            crate::hookwire::HARNESS_ENV => Some("codex".to_owned()),
            "PURLIS_ROOT" => Some(root_s.clone()),
            "TMPDIR" => Some(tmp_s.clone()),
            CHAT_DIR_ENV => Some(chat_s.clone()),
            _ => None,
        }
    };
    // Started outside its project: a walk up from the wrap's folder finds no plane.
    let sorted = sorter_in(&env, &chat).expect("a chat that tells");
    let kind = |target: std::path::PathBuf| {
        sorted(&refused(
            "file-write-create",
            &target.display().to_string(),
            "sh",
        ))
        .map(|blocked| blocked.sandbox_blocked.kind)
    };
    assert_eq!(kind(root.join(".purlis/x")), Some(Kind::ProjectState));
    assert_eq!(kind(root.join("notes.md")), Some(Kind::ProjectFiles));
    assert_eq!(kind(tmp.join("x")), Some(Kind::Temp));
}
