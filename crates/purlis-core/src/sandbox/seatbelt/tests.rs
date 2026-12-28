// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! #1425: a start whose words and environment together pass what the system lets a program
//! start with is refused in plain words before the system answers `E2BIG`.

use super::{Exec, TOO_LONG, exec_size, fits_exec, not_started};

const MAC: Exec = Exec {
    total: 1024 * 1024,
    word: None,
};

const LINUX: Exec = Exec {
    total: 2 * 1024 * 1024,
    word: Some(128 * 1024),
};

fn words(first_message: usize) -> Vec<String> {
    vec![
        "-p".to_owned(),
        "(version 1)\n(deny default)\n".to_owned(),
        "/usr/local/bin/codex".to_owned(),
        "exec".to_owned(),
        "x".repeat(first_message),
    ]
}

fn env(bytes: usize) -> Vec<(String, String)> {
    vec![
        ("HOME".to_owned(), "/Users/dev".to_owned()),
        ("BIG".to_owned(), "y".repeat(bytes)),
    ]
}

#[test]
fn an_ordinary_start_fits() {
    let (args, env) = (words(2_000), env(10_000));
    assert_eq!(fits_exec("/usr/bin/sandbox-exec", &args, &env, MAC), Ok(()));
    assert_eq!(
        fits_exec("/usr/bin/sandbox-exec", &args, &env, LINUX),
        Ok(())
    );
}

#[test]
fn a_first_message_past_what_the_system_takes_is_refused_before_it_starts() {
    let args = words(900 * 1024);
    let env = env(200 * 1024);
    assert_eq!(
        fits_exec("/usr/bin/sandbox-exec", &args, &env, MAC),
        Err(TOO_LONG)
    );
    // The same words with a small environment fit: the environment is counted.
    assert_eq!(
        fits_exec("/usr/bin/sandbox-exec", &args, &self::env(10), MAC),
        Ok(())
    );
}

#[test]
fn every_string_is_counted_with_its_end_and_its_pointer() {
    let args = vec!["ab".to_owned()];
    let env = vec![("K".to_owned(), "v".to_owned())];
    // "prog\0", "ab\0", "K=v\0", and a pointer for each, plus each list's closing null.
    let want = 5 + 3 + 4 + 8 * 3 + 8 * 2;
    assert_eq!(exec_size("prog", &args, &env), want);
}

#[test]
fn one_word_past_what_linux_takes_alone_is_refused_however_short_the_rest() {
    let args = words(129 * 1024);
    assert_eq!(
        fits_exec("/usr/bin/bwrap", &args, &env(10), LINUX),
        Err(TOO_LONG)
    );
    assert_eq!(
        fits_exec("/usr/bin/sandbox-exec", &args, &env(10), MAC),
        Ok(())
    );
    // An environment value is one such string too.
    assert_eq!(
        fits_exec("/usr/bin/bwrap", &words(10), &env(129 * 1024), LINUX),
        Err(TOO_LONG)
    );
}

#[test]
fn the_refusal_says_what_happened_and_the_way_on_in_plain_words() {
    let said = not_started(
        "this project runs every chat sandboxed, and",
        TOO_LONG,
        true,
    );
    assert!(said.contains("so nothing was started"), "{said}");
    assert!(said.contains("first message"), "{said}");
    assert!(!said.contains("E2BIG"), "{said}");
    // Never an opt-out: the sandbox is not what is too long.
    assert!(!said.contains("without the sandbox"), "{said}");
}

/// #1408: a wrapped chat (opencode, Codex) connects to its hook socket and never writes the
/// folder that holds it, as Claude Code's settings hold it.
#[test]
fn a_wrapped_chat_never_writes_the_hook_socket_s_folder() {
    use crate::sandbox::tests::writes;
    let dir = tempfile::tempdir().expect("a directory");
    let root = dir.path().canonicalize().expect("resolved");
    let cwd = root.join("workspaces/alpha/api");
    let tmp = root.join("tmp");
    let granted = root.join("granted");
    for made in [&cwd, &tmp, &granted] {
        std::fs::create_dir_all(made).expect("a folder");
    }
    let machine = crate::sandbox::Machine {
        env: crate::secrets::Env::of(&[]),
        // Not under `/home`: on macOS that is an autofs mount, where every name that is not there
        // costs a trip to the automounter, and a start resolves hundreds of them (T1-46).
        home: Some(std::path::PathBuf::from("/nonexistent-home/op")),
        os: crate::sandbox::Os::MacOs,
    };
    let denied = crate::sandbox::Denied::of(&root, &machine).paths;
    let mut with_grant = super::Own::default();
    super::granted(&mut with_grant, std::slice::from_ref(&granted)).expect("granted");
    let state = crate::names::state(&root);
    for (what, chat, own, socket) in [
        (
            "the state folder, a chat at the project root",
            root.clone(),
            super::Own::default(),
            state.join("app/hooks.sock"),
        ),
        (
            "a fallback folder inside a granted folder",
            cwd.clone(),
            with_grant,
            granted.join("purlis-op-0123/hooks.sock"),
        ),
        (
            "a folder inside the chat's own",
            cwd.clone(),
            super::Own::default(),
            cwd.join(".sockets/hooks.sock"),
        ),
    ] {
        let profile =
            super::profile(&denied, &own, &chat, &tmp, &[4040], Some(&socket)).expect("a profile");
        let folder = socket.parent().expect("a folder");
        assert!(
            writes(&profile, &chat.join("notes.txt")),
            "{what}: {profile}"
        );
        for held in [
            socket.clone(),
            folder.to_path_buf(),
            folder.join("hooks.sock.new"),
        ] {
            assert!(
                !writes(&profile, &held),
                "{what}: {} is writable:\n{profile}",
                held.display()
            );
        }
        let sockets: Vec<&str> = profile
            .lines()
            .filter(|line| line.contains("unix-socket"))
            .collect();
        assert_eq!(
            sockets,
            [format!(
                "(allow network-outbound (remote unix-socket (path-literal \"{}\")))",
                socket.display()
            )],
            "{what}"
        );
    }
}

/// #951: where a project's path is too long for a unix socket, its hook channel lives in a
/// per-user fallback folder among the temporary folders a wrapped chat writes. The wrap denies
/// that folder to writes wherever it is, inside the chat's own temporary folder too.
#[test]
fn a_hook_socket_in_the_per_user_fallback_folder_is_never_the_wrapped_chat_s_to_write() {
    use crate::sandbox::tests::writes;
    let dir = tempfile::tempdir().expect("a directory");
    let base = dir.path().canonicalize().expect("resolved");
    let root = base.join("a-project-whose-path-is-long");
    let tmp = base.join("tmp");
    for made in [&root, &tmp] {
        std::fs::create_dir_all(made).expect("a folder");
    }
    let machine = crate::sandbox::Machine {
        env: crate::secrets::Env::of(&[]),
        // Not under `/home`: on macOS that is an autofs mount, where every name that is not there
        // costs a trip to the automounter, and a start resolves hundreds of them (T1-46).
        home: Some(std::path::PathBuf::from("/nonexistent-home/op")),
        os: crate::sandbox::Os::MacOs,
    };
    let denied = crate::sandbox::Denied::of(&root, &machine).paths;
    let folder = tmp.join("charter-op-0123456789abcdef");
    let socket = folder.join("hooks.sock");
    let profile = super::profile(
        &denied,
        &super::Own::default(),
        &root,
        &tmp,
        &[4040],
        Some(&socket),
    )
    .expect("a profile");
    // The chat writes its temporary folder, and not the fallback folder in it.
    assert!(writes(&profile, &tmp.join("scratch.txt")), "{profile}");
    for held in [
        socket.clone(),
        folder.clone(),
        folder.join("hooks.sock.new"),
    ] {
        assert!(
            !writes(&profile, &held),
            "{} is writable:\n{profile}",
            held.display()
        );
    }
}

/// `tools/seatbelt-case.sh` measures the rules purlis writes (#2071): each `cased_` rule in it is
/// one the core generates, word for word, so the measurement is of the rules that ship.
#[test]
fn the_case_measurement_applies_the_rules_purlis_writes() {
    let script = include_str!("../../../../../tools/seatbelt-case.sh");
    let generated: Vec<String> = crate::sandbox::seatbelt::vaults_everywhere_rules()
        .expect("rules")
        .into_iter()
        .chain(crate::sandbox::seatbelt::floor_planted_rules().expect("rules"))
        .chain(crate::sandbox::seatbelt::every_project_rules().expect("rules"))
        .collect();
    let mut checked = 0;
    for line in script.lines() {
        let Some(rest) = line.strip_prefix("cased_") else {
            continue;
        };
        let (name, value) = rest.split_once("='").expect("a quoted value");
        let value = value.strip_suffix('\'').expect("one quoted value");
        let regex = format!("(regex \"{value}\")");
        assert!(
            generated.iter().any(|rule| rule.contains(&regex)),
            "cased_{name} is not a rule the core writes: {regex}"
        );
        checked += 1;
    }
    assert_eq!(checked, 5, "every cased rule of the script is checked");
}

/// #10320: a chat writes beside `registry/src`, so it may swap that folder for a link to its own
/// project. The names cargo may unpack are freed at the folder's own name, never where the link
/// points, so every one of them stays held in the project.
#[cfg(unix)]
#[test]
fn a_link_planted_where_cargo_unpacks_frees_no_name_where_it_points() {
    use crate::sandbox::seatbelt::{planted_rules, planted_rules_but};
    let dir = tempfile::tempdir().expect("a folder");
    let project = dir.path().join("project");
    let registry = dir.path().join("cargo/registry");
    std::fs::create_dir_all(&project).expect("a project");
    std::fs::create_dir_all(&registry).expect("a registry");
    std::os::unix::fs::symlink(&project, registry.join("src")).expect("a link");
    let unpacked = [registry.join("src")];
    assert_eq!(
        planted_rules_but(&project, &unpacked, false).expect("rules"),
        planted_rules(&project).expect("rules")
    );
}

/// One folder goes past its own name's rule alone: other copies of the name, and every other
/// name, stay held.
#[test]
fn a_lifted_folder_is_written_past_its_own_names_rule_alone() {
    use crate::sandbox::seatbelt::{floor_planted_rules, floor_planted_rules_but};
    let lifted = [std::path::PathBuf::from("/Users/a/.config/gh")];
    let held = floor_planted_rules().expect("rules");
    let some = floor_planted_rules_but(&lifted, false).expect("rules");
    assert_eq!(held.len(), some.len());
    let changed: Vec<_> = held.iter().zip(&some).filter(|(a, b)| a != b).collect();
    assert_eq!(changed.len(), 1);
    assert!(
        changed[0]
            .1
            .contains("(require-not (subpath \"/Users/a/.config/gh\"))"),
        "{}",
        changed[0].1
    );
}

/// #10344: the floor frees the names in every `node_modules` on the disk. A project that lies below
/// one keeps its own names held all the same, and nothing is moved out of its packages.
#[test]
fn a_project_below_a_node_modules_keeps_its_own_names_at_the_floor() {
    use purlis_linux_sandbox::profile::{FileOp, Kind, Op, Profile};
    use std::path::Path;
    let project = Path::new("/home/a/node_modules/project");
    let own = crate::sandbox::seatbelt::Own {
        packages: true,
        projects: vec![project.to_path_buf()],
        ..Default::default()
    };
    let text = crate::sandbox::seatbelt::floor_profile(&[], &[], &own, &[], None).expect("rules");
    let profile = Profile::parse(&text).expect("it reads");
    let writes = |path: &Path| {
        profile.allows(&Op::File {
            what: FileOp::Create,
            path,
            kind: Kind::Regular,
        })
    };
    assert!(writes(&project.join("src/main.rs")));
    for held in [
        ".vscode/tasks.json",
        ".envrc",
        "app/.claude/settings.json",
        ".husky/pre-commit",
    ] {
        assert!(!writes(&project.join(held)), "{held}");
    }
    let package = project.join("app/node_modules/p");
    assert!(writes(&package.join(".vscode/tasks.json")));
    assert!(!profile.may_move(&package, &project.join("app/p")));
    let outside = Path::new("/home/a/node_modules/q");
    assert!(writes(&outside.join(".vscode/tasks.json")));
    // Nor is a folder moved between the packages around the project and the project: one filled
    // out there would bring the names in with it.
    assert!(!profile.may_move(outside, &project.join("app")));
    assert!(!profile.may_move(&project.join("app"), outside));
    assert!(profile.may_move(&project.join("app"), &project.join("lib")));
    assert!(profile.may_move(outside, Path::new("/home/a/node_modules/r")));
}

/// #10344: at the full sandbox too, where a chat in a branch folder of such a project was granted a
/// folder above both.
#[test]
fn a_project_below_a_node_modules_of_a_granted_folder_keeps_its_own_names() {
    use purlis_linux_sandbox::profile::{FileOp, Kind, Op, Profile};
    use std::path::Path;
    let code = Path::new("/code");
    let project = code.join("node_modules/project");
    let branch = project.join("workspaces/w/.worktrees/r/b");
    let own = crate::sandbox::seatbelt::Own {
        packages: true,
        allow: vec!["(subpath \"/code\")".to_owned()],
        roots: vec![code.to_path_buf()],
        projects: vec![project.clone()],
        ..Default::default()
    };
    let text =
        crate::sandbox::seatbelt::profile(&[], &own, &branch, Path::new("/scratch"), &[], None)
            .expect("rules");
    let profile = Profile::parse(&text).expect("it reads");
    let writes = |path: &Path| {
        profile.allows(&Op::File {
            what: FileOp::Create,
            path,
            kind: Kind::Regular,
        })
    };
    assert!(writes(&project.join("src/main.rs")));
    assert!(!writes(&project.join(".vscode/tasks.json")));
    assert!(!writes(&branch.join(".vscode/tasks.json")));
    let package = code.join("node_modules/q");
    assert!(writes(&package.join(".vscode/tasks.json")));
    assert!(!profile.may_move(&package, &project.join("app")));
}

/// #10344: a folder a chat writes may lie below a `node_modules` of another it writes. The outer
/// one's rules free the names there, so nothing is moved from it into the inner one.
#[test]
fn a_written_folder_below_a_node_modules_of_another_takes_nothing_moved_in() {
    use crate::sandbox::seatbelt::planted_rules_but;
    use purlis_linux_sandbox::profile::{FileOp, Kind, Op, Profile};
    use std::path::{Path, PathBuf};
    let outer = PathBuf::from("/code");
    let inner = outer.join("node_modules/@scope/project");
    for roots in [
        [outer.clone(), inner.clone()],
        [inner.clone(), outer.clone()],
    ] {
        let rules: Vec<String> = roots
            .iter()
            .flat_map(|root| planted_rules_but(root, &[], true).expect("rules"))
            .collect();
        let text = format!("(version 1)\n(allow default)\n{}", rules.join("\n"));
        let profile = Profile::parse(&text).expect("it reads");
        let writes = |path: &Path| {
            profile.allows(&Op::File {
                what: FileOp::Create,
                path,
                kind: Kind::Regular,
            })
        };
        let package = outer.join("node_modules/q");
        assert!(writes(&package.join(".vscode/tasks.json")));
        for held in [".vscode/tasks.json", "app/.envrc", ".git/hooks/pre-commit"] {
            assert!(!writes(&inner.join(held)), "{held}");
        }
        assert!(!profile.may_move(&package, &inner.join("app")));
        assert!(!profile.may_move(&inner.join("app"), &package));
        assert!(profile.may_move(&inner.join("app"), &inner.join("lib")));
        // Nor is the inner one moved aside with a folder above it.
        for above in ["node_modules/@scope", "node_modules"] {
            let path = &outer.join(above);
            let moved = Op::File {
                what: FileOp::Unlink,
                path,
                kind: Kind::Directory,
            };
            assert!(!profile.allows(&moved), "{above}");
        }
    }
}

/// #10344: a lifted folder is written whole, a `node_modules` in it too, and no other copy of the
/// name is.
#[test]
fn a_lifted_folder_is_written_in_a_node_modules_below_it() {
    use crate::sandbox::seatbelt::floor_planted_rules_but;
    use purlis_linux_sandbox::profile::{FileOp, Kind, Op, Profile};
    let pack = ".local/share/nvim/site/pack";
    let lifted = [std::path::PathBuf::from("/home/a").join(pack)];
    let rules = floor_planted_rules_but(&lifted, true).expect("rules");
    let text = format!("(version 1)\n(allow default)\n{}", rules.join("\n"));
    let profile = Profile::parse(&text).expect("it reads");
    let writes = |home: &str, below: &str| {
        profile.allows(&Op::File {
            what: FileOp::Create,
            path: &std::path::Path::new(home).join(pack).join(below),
            kind: Kind::Regular,
        })
    };
    assert!(writes("/home/a", "x/start/y/node_modules/p/index.js"));
    assert!(!writes("/home/b", "x/start/y/node_modules/p/index.js"));
}

/// What a person lifted reaches the floor's profile.
#[test]
fn a_lifted_folder_reaches_the_floors_profile() {
    let own = crate::sandbox::seatbelt::Own {
        lifted: vec![std::path::PathBuf::from("/Users/a/.config/gh")],
        ..Default::default()
    };
    let profile =
        crate::sandbox::seatbelt::floor_profile(&[], &[], &own, &[], None).expect("a profile");
    assert!(profile.contains("(require-not (subpath \"/Users/a/.config/gh\"))"));
}

/// The Linux wrap judges the profile Seatbelt reads (#1065): a git folder is never made, moved or
/// linked into place by its name anywhere below a chat's folder, in any case, while a name that
/// only begins with it is the chat's.
#[test]
fn the_linux_wrap_refuses_a_git_folder_made_by_its_name_below_a_chats_folder() {
    use purlis_linux_sandbox::profile::{FileOp, Kind, Op, Profile};
    let dir = tempfile::tempdir().expect("a folder");
    let root = crate::sandbox::real(dir.path());
    let mut text = format!(
        "(version 1)\n(deny default)\n(allow file-write* (subpath {}))\n",
        crate::sandbox::seatbelt::string(&root.display().to_string()).expect("a string")
    );
    for rule in crate::sandbox::seatbelt::planted_rules(&root).expect("rules") {
        text.push_str(&rule);
        text.push('\n');
    }
    let profile = Profile::parse(&text).expect("a profile purlis writes");
    let create = |path: &std::path::Path, kind: Kind| {
        profile.allows(&Op::File {
            what: FileOp::Create,
            path,
            kind,
        })
    };
    for git in [".git", "a/b/.git", "a/.GiT"] {
        let git = root.join(git);
        assert!(!create(&git, Kind::Directory), "{}", git.display());
        assert!(!create(&git, Kind::Symlink), "{}", git.display());
    }
    assert!(create(&root.join("a/.github"), Kind::Directory));
    assert!(create(&root.join("a/.git/objects"), Kind::Directory));
}

/// **A chat under `ports = "off"` starts on Linux, and purlis's own sockets stay denied** (the
/// Linux side of #7105): the Linux wrap reads the Seatbelt profile purlis compiles, so what the
/// lift writes ([`EVERY_LOCAL`](super::EVERY_LOCAL) and [`every_local_held`](super::every_local_held))
/// must be a profile it reads, and judges as it says. Before it read a socket `path-regex`, it
/// refused the whole profile and no chat started.
#[test]
fn the_ports_off_lift_is_read_by_the_linux_wrap_and_purlis_own_sockets_stay_denied() {
    use purlis_linux_sandbox::profile::{Op, Profile, Remote};
    let text = format!(
        "(version 1)\n(allow default)\n{}{}\n",
        super::EVERY_LOCAL,
        super::every_local_held().join("\n")
    );
    let profile = Profile::parse(&text).expect("the Linux wrap reads the ports-off lift");
    let reaches =
        |path: &str| profile.allows(&Op::Connect(Remote::Unix(Some(std::path::Path::new(path)))));
    for other in ["/var/run/docker.sock", "/run/user/1000/bus", "/tmp/x.sock"] {
        assert!(reaches(other), "{other} is another program's");
    }
    for own in [
        "/work/p/.purlis/hooks.sock",
        "/work/p/.charter/vaults/v.sock",
        "/run/user/1000/purlisd-1.sock",
        "/tmp/dev_purlis_app_si.sock",
        "/var/folders/x/T/purlis-serve/0123456789abcdef/3000.sock",
        "/var/folders/x/T/ENGINE-LINKS/pool.sock",
    ] {
        assert!(!reaches(own), "{own} is purlis's own");
    }
}

/// What a project keeps from every reader is known by each name a disk that folds case takes for it.
#[test]
fn what_no_program_reads_is_known_under_every_spelling_of_its_name() {
    let folder = std::path::Path::new("/p");
    for (kept, _) in super::VAULT_TAILS {
        for state in crate::names::STATE_DIR.spellings() {
            assert!(super::is_a_vault(&folder.join(state).join(kept)));
            assert!(super::is_a_vault(
                &folder.join(state.to_uppercase()).join(kept)
            ));
            for spelled in crate::casefold::spelled_alike(kept) {
                assert!(
                    super::is_a_vault(&folder.join(state).join(&spelled)),
                    "{spelled}"
                );
            }
        }
        assert!(!super::is_a_vault(&folder.join("src").join(kept)));
    }
}
