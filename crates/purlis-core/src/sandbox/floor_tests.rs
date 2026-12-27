// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The floor (#2071, the operator's ruling of 2026-10-14): the default for a project that has
//! not turned the sandbox on. Every host and every folder but what it holds; still no vault
//! read, nothing a later program runs written, and no folder on the person's `PATH` written.

use super::*;
use serde_json::Value;
use std::io::Write as _;

/// A project that has not turned the sandbox on, with a plain-file vault registered.
fn project() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().expect("a project");
    let root = dir.path().canonicalize().expect("a real folder");
    // Today's floor, explicitly, so these tests keep proving enforcement (Q308). The floor's
    // refusal of programs holds under every template (the review of #6992, B1; the last test
    // here).
    std::fs::write(
        root.join("charter.toml"),
        "schema = 1\n[policy]\ntemplate = \"strict\"\n",
    )
    .expect("charter.toml");
    (dir, root)
}

/// A macOS machine whose `PATH` holds `bin`, a folder outside the project.
fn machine_with(bin: &Path) -> Machine {
    Machine {
        env: crate::secrets::Env::of(&[("PATH", &bin.display().to_string())]),
        // Not under `/home`: on macOS that is an autofs mount, where every name that is not there
        // costs a trip to the automounter, and a start resolves hundreds of them (T1-46).
        home: Some(PathBuf::from("/nonexistent-home/op")),
        os: Os::MacOs,
    }
}

fn decided(harness: Harness, root: &Path, machine: &Machine) -> Option<Decided> {
    decide(harness, root, machine, &|_| true, None, None).expect("decided")
}

fn floor_of(decided: Option<Decided>) -> Applied {
    match decided {
        Some(Decided::Sandboxed(applied)) => *applied,
        other => panic!("not the floor: {other:?}"),
    }
}

fn settings_of(applied: &Applied) -> claude::Settings {
    match applied.form() {
        Form::ClaudeCode(settings) => settings.clone(),
        other => panic!("not Claude Code's: {other:?}"),
    }
}

fn strings(value: &Value) -> Vec<String> {
    value
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn a_project_that_has_not_turned_the_sandbox_on_starts_its_chats_at_the_floor() {
    let (_dir, root) = project();
    let bin = tempfile::tempdir().expect("a bin");
    let applied = floor_of(decided(
        Harness::ClaudeCode,
        &root,
        &machine_with(bin.path()),
    ));
    assert_eq!(applied.level(), Level::Floor);
    // No host is listed: the chat's proxy carries every one ([`reach::Reach::anything`]).
    assert!(applied.confines().hosts.is_empty());
    let settings = settings_of(&applied);
    let network = &settings.sandbox["network"];
    // Nothing limits the network: Claude Code restricts a command's only while domains are set.
    assert!(network.get("allowedDomains").is_none(), "{network}");
    assert!(network.get("strictAllowlist").is_none(), "{network}");
    assert!(network.get("httpProxyPort").is_none(), "{network}");
    assert_eq!(network["allowAllUnixSockets"], Value::Bool(false));
    // Nothing limits the folders written but what it holds.
    assert_eq!(
        strings(&settings.sandbox["filesystem"]["allowWrite"]),
        ["/"]
    );
    // Its web tools are its own: not denied.
    assert!(!settings.deny.iter().any(|rule| rule == "WebFetch"));
    // Its own browser tools are, at the floor too (#2013): purlis's browser is the one the
    // person watches.
    assert!(
        settings
            .deny
            .iter()
            .any(|rule| rule == "mcp__claude-in-chrome")
    );
}

/// R-013 (Q201, Q215): with no `mode` in `charter.toml`, a chat starts at the floor (Basic
/// sandbox), whether the file has no `[sandbox]` at all or the block a new project is
/// scaffolded with, which names the egress and no `mode`.
#[test]
fn a_chat_with_no_mode_starts_at_the_floor() {
    let bin = tempfile::tempdir().expect("a bin");
    let machine = machine_with(bin.path());
    for body in [
        "schema = 1\n".to_owned(),
        crate::scaffold::planefile::render("github", "acme", None),
    ] {
        let (_dir, root) = project();
        std::fs::write(root.join("charter.toml"), &body).expect("charter.toml");
        for harness in [Harness::ClaudeCode, Harness::Codex] {
            let applied = floor_of(decided(harness, &root, &machine));
            assert_eq!(applied.level(), Level::Floor, "{harness:?} with {body}");
        }
    }
}

#[test]
fn the_floor_still_denies_the_vaults_and_what_a_later_program_runs() {
    let (_dir, root) = project();
    let bin = tempfile::tempdir().expect("a bin");
    let machine = machine_with(bin.path());
    let applied = floor_of(decided(Harness::ClaudeCode, &root, &machine));
    let settings = settings_of(&applied);
    let deny_read = strings(&settings.sandbox["filesystem"]["denyRead"]);
    let deny_write: Vec<String> = strings(&settings.sandbox["filesystem"]["denyWrite"])
        .iter()
        .map(|it| claude::uncased(it))
        .collect();
    // The same classes the full sandbox denies, path for path.
    let full = Denied::of(&root, &machine);
    for denial in full.paths.iter().filter(|d| d.access == Access::ReadWrite) {
        let path = denial.path.display().to_string();
        assert!(deny_read.contains(&path), "{path} in {deny_read:?}");
    }
    for name in [".git/hooks", ".claude/settings.json"] {
        assert!(
            deny_write.iter().any(|rule| rule.ends_with(name)),
            "{name} in {deny_write:?}"
        );
    }
    // The person's no-seed marks live in the vaults' folder and are sealed with the key, and the
    // links index says where a marked key's value is read from (#5237): no chat writes any of them.
    for state in crate::names::STATE_DIR.spellings() {
        for kept in [
            "vaults/**".to_owned(),
            crate::secrets::fingerprint::KEY_FILE.to_owned(),
            crate::secrets::links::FILE.to_owned(),
        ] {
            let name = format!("{state}/{kept}");
            assert!(
                deny_write.iter().any(|rule| rule.ends_with(&name)),
                "{name} in {deny_write:?}"
            );
            assert!(
                deny_read
                    .iter()
                    .any(|rule| claude::uncased(rule).ends_with(&name)),
                "{name} in {deny_read:?}"
            );
        }
    }
    assert!(
        settings.deny.iter().any(|rule| rule.starts_with("Read(")),
        "its tools are held to the vaults too"
    );
}

#[test]
fn the_floor_keeps_a_chat_from_writing_a_folder_on_the_persons_path() {
    let (_dir, root) = project();
    let bin = tempfile::tempdir().expect("a bin");
    let held = real(bin.path());
    let machine = machine_with(bin.path());
    let applied = floor_of(decided(Harness::ClaudeCode, &root, &machine));
    assert!(
        applied.confines().held.contains(&held),
        "{:?}",
        applied.confines().held
    );
    let deny_write = strings(&settings_of(&applied).sandbox["filesystem"]["denyWrite"]);
    assert!(
        deny_write.contains(&held.display().to_string()),
        "{held:?} in {deny_write:?}"
    );
    // A folder a person let the chat write (its Allow) is not held.
    assert!(!floor_held(&root, &machine, std::slice::from_ref(&held)).contains(&held));
    // And without the sandbox (a person's opt-out), nothing is held.
    let off = decide(
        Harness::ClaudeCode,
        &root,
        &machine,
        &|_| true,
        Some(&OptOut::default()),
        None,
    )
    .expect("decided");
    assert!(matches!(off, Some(Decided::Unsandboxed(_))), "{off:?}");
}

/// #10320: on Linux a chat at the full sandbox may write a later-code name where cargo unpacks, so
/// one at the floor, which is given no cache home, moves nothing out of any project's.
#[test]
fn the_floor_on_linux_writes_no_projects_cache_home() {
    use purlis_linux_sandbox::profile::{FileOp, Kind, Op, Profile};
    let (_dir, root) = project();
    let machine = Machine {
        os: Os::Linux,
        ..machine_with(Path::new("/opt/none"))
    };
    let homes = caches::homes(&machine).expect("a data home");
    for harness in [Harness::Codex, Harness::Opencode] {
        let text = wrapped_floor(harness, &root, &machine, &[4040], None);
        let profile = Profile::parse(&text).expect("the Linux wrap reads it");
        let unlinks = |path: &Path| {
            profile.allows(&Op::File {
                what: FileOp::Unlink,
                path,
                kind: Kind::Directory,
            })
        };
        assert!(!unlinks(
            &homes.join("a-key/cargo/registry/src/index/a-crate")
        ));
        assert!(unlinks(Path::new("/srv/anything-else")), "{harness:?}");
    }
}

/// #10270: the stand-ins for a project's tools are in its cache home, on the `PATH` of a harness
/// that a Mac runs outside its sandbox, so a chat at the floor writes there on no system.
#[test]
fn the_floor_holds_every_projects_cache_home_on_every_system() {
    let (_dir, root) = project();
    for os in [Os::Linux, Os::MacOs] {
        let machine = Machine {
            os,
            ..machine_with(Path::new("/opt/none"))
        };
        let homes = real(&caches::homes(&machine).expect("a data home"));
        let floor = Compiled::floor(&root, &machine, &grant::Grants::default());
        assert!(floor.held.contains(&homes), "{os:?}: {:?}", floor.held);
    }
}

/// #10543: a chat at the floor writes everywhere, the person's home included, where mise keeps what
/// it installs in folders of its own name. Those stay written, so a plain `node` that is mise's
/// still runs, while no `mise` folder is made or moved into place, and no config in one is written.
#[test]
fn the_floor_holds_a_mise_folders_config_and_leaves_mise_its_own_folders() {
    use purlis_linux_sandbox::profile::{FileOp, Kind, Op, Profile};
    let (_dir, root) = project();
    for os in [Os::Linux, Os::MacOs] {
        let machine = Machine {
            os,
            ..machine_with(Path::new("/opt/none"))
        };
        let home = machine.home.clone().expect("a home");
        for harness in [Harness::Codex, Harness::Opencode] {
            let text = wrapped_floor(harness, &root, &machine, &[4040], None);
            let profile = Profile::parse(&text).expect("the wrap reads it");
            let makes = |path: PathBuf, kind: Kind| {
                profile.allows(&Op::File {
                    what: FileOp::Create,
                    path: &path,
                    kind,
                })
            };
            for own in [
                ".local/share/mise/installs/node/24/bin/node",
                ".local/state/mise/tracked-configs/x",
                ".cache/mise/node/versions",
            ] {
                assert!(makes(home.join(own), Kind::Regular), "{harness:?}: {own}");
            }
            assert!(
                !makes(root.join("web/mise"), Kind::Directory),
                "{harness:?}"
            );
            for held in [
                "web/mise/config.toml",
                "web/mise/conf.d/a.toml",
                "web/mise/tasks/build",
                "web/.mise/a",
            ] {
                assert!(
                    !makes(root.join(held), Kind::Regular),
                    "{harness:?}: {held}"
                );
            }
        }
        // Claude Code's own rules hold a name only with all below it.
        if os == Os::MacOs {
            let settings = settings_of(&floor_of(decided(Harness::ClaudeCode, &root, &machine)));
            let write = strings(&settings.sandbox["filesystem"]["denyWrite"]);
            for (glob, held) in [
                ("/**/mise", false),
                ("**/mise", false),
                ("/**/mise/config.toml", true),
                ("/**/mise/conf.d", true),
                ("/**/.mise", true),
            ] {
                assert_eq!(write.iter().any(|it| it == glob), held, "{glob}");
            }
        }
    }
}

/// #10344: on Linux a chat at the full sandbox may write a later-code name in a `node_modules`, so
/// one at the floor moves nothing out of any, and writes the names there itself.
#[test]
fn the_floor_on_linux_moves_nothing_out_of_a_node_modules() {
    use purlis_linux_sandbox::profile::{FileOp, Kind, Op, Profile};
    let (_dir, root) = project();
    let machine = Machine {
        os: Os::Linux,
        ..machine_with(Path::new("/opt/none"))
    };
    for harness in [Harness::Codex, Harness::Opencode] {
        let text = wrapped_floor(harness, &root, &machine, &[4040], None);
        let profile = Profile::parse(&text).expect("the Linux wrap reads it");
        let makes = |path: &Path| {
            profile.allows(&Op::File {
                what: FileOp::Create,
                path,
                kind: Kind::Regular,
            })
        };
        let package = root.join("app/node_modules/p");
        assert!(makes(&package.join(".vscode/tasks.json")), "{harness:?}");
        assert!(!makes(&package.join("mise.toml")), "{harness:?}");
        assert!(!makes(&package.join(".git/config")), "{harness:?}");
        assert!(!makes(&root.join("app/.vscode/tasks.json")), "{harness:?}");
        assert!(
            !makes(&root.join(".claude/plugins/x/node_modules/p/index.js")),
            "{harness:?}: a held folder is held whatever is made in it"
        );
        assert!(!profile.may_move(&package, &root.join("app/p")));
        assert!(!profile.may_move(&root.join("app/node_modules"), &root.join("app/nm")));
        assert!(profile.may_move(&package, &root.join("app/node_modules/.p-a1B2c3")));
    }
}

#[test]
fn the_floor_never_holds_the_project_or_a_folder_above_the_home() {
    let (_dir, root) = project();
    let inside = root.join("node_modules/.bin");
    std::fs::create_dir_all(&inside).expect("a folder in the project");
    let machine = Machine {
        env: crate::secrets::Env::of(&[(
            "PATH",
            &format!("{}:{}:/", inside.display(), root.display()),
        )]),
        // Not under `/home`: on macOS that is an autofs mount, where every name that is not there
        // costs a trip to the automounter, and a start resolves hundreds of them (T1-46).
        home: Some(PathBuf::from("/nonexistent-home/op")),
        os: Os::MacOs,
    };
    let held = floor_held(&root, &machine, &[]);
    assert!(
        !held
            .iter()
            .any(|dir| dir.starts_with(&root) || root.starts_with(dir)),
        "{held:?}"
    );
}

#[test]
fn the_floor_holds_the_program_its_chat_starts_and_the_full_sandbox_leaves_it_to_the_check() {
    let (_dir, root) = project();
    let bin = tempfile::tempdir().expect("a bin");
    let elsewhere = tempfile::tempdir().expect("an install folder");
    let program = real(elsewhere.path()).join("claude");
    std::fs::write(&program, "").expect("a program");
    let mut applied = floor_of(decided(
        Harness::ClaudeCode,
        &root,
        &machine_with(bin.path()),
    ));
    applied.hold_programs(&[program.display().to_string()]);
    let folder = real(elsewhere.path());
    assert!(applied.confines().held.contains(&folder));
    let deny_write = strings(&settings_of(&applied).sandbox["filesystem"]["denyWrite"]);
    assert!(
        deny_write.contains(&folder.display().to_string()),
        "{deny_write:?}"
    );
}

#[test]
fn a_person_may_still_start_a_chat_without_the_floor_and_it_is_audited() {
    let (_dir, root) = project();
    let decided = decide(
        Harness::ClaudeCode,
        &root,
        &machine_with(Path::new("/opt/none")),
        &|_| true,
        Some(&OptOut {
            reason: Some("why not".to_owned()),
        }),
        None,
    );
    assert_eq!(
        decided,
        Ok(Some(Decided::Unsandboxed(Lifted {
            by: By::Person,
            reason: Some("why not".to_owned()),
        })))
    );
}

#[test]
fn where_the_floor_cannot_be_applied_the_chat_starts_as_before_and_says_why() {
    let (_dir, root) = project();
    // A Linux kernel without the Landlock purlis's own wrap needs (#1040).
    let linux = Machine {
        os: Os::Linux,
        ..machine_with(Path::new("/opt/none"))
    };
    let no_landlock = |program: &str| program != backend::LANDLOCK;
    match decide(Harness::Codex, &root, &linux, &no_landlock, None, None) {
        // Its reason alone: not the refusal's "nothing starts", which is not so here.
        Ok(Some(Decided::Floorless(why))) => assert_eq!(
            why,
            "This chat runs with no sandbox: purlis could not apply the basic sandbox here, \
             because this machine cannot apply the sandbox: purlis's sandbox needs Landlock \
             version 6 (Linux 6.12 or later), and this kernel does not have it."
        ),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_project_that_turned_the_sandbox_on_keeps_the_full_sandbox() {
    let (_dir, root) = project();
    std::fs::write(
        root.join("charter.toml"),
        "[sandbox]\nmode = \"on\"\negress = [\"model-providers\", \"forge\"]\n",
    )
    .expect("charter.toml");
    let applied = floor_of(decided(
        Harness::ClaudeCode,
        &root,
        &machine_with(Path::new("/opt/none")),
    ));
    assert_eq!(applied.level(), Level::Full);
    let settings = settings_of(&applied);
    assert!(settings.sandbox["network"].get("allowedDomains").is_some());
    assert!(settings.deny.iter().any(|rule| rule == "WebFetch"));
}

/// The floor profile of a wrapped harness for a chat in `root`, reporting on `socket`, with its
/// proxy on `ports`.
fn wrapped_floor(
    harness: Harness,
    root: &Path,
    machine: &Machine,
    ports: &[u16],
    socket: Option<&Path>,
) -> String {
    let compiled = Compiled::floor(root, machine, &grant::Grants::default());
    let compile = compiler(harness).expect("a compiler");
    match compile(&compiled).expect("compiled") {
        Form::Codex(wrap) => codex::floor_profile(&wrap, ports, socket),
        Form::Opencode(wrap) => opencode::floor_profile(&wrap, ports, socket),
        Form::ClaudeCode(_) | Form::ClaudeWrapped(_) => unreachable!(),
    }
    .expect("a profile")
}

#[test]
fn a_wrapped_harness_at_the_floor_writes_everything_but_what_the_floor_holds() {
    use super::tests::writes;
    let (_dir, root) = project();
    let bin = tempfile::tempdir().expect("a bin");
    let held = real(bin.path());
    let machine = machine_with(bin.path());
    let socket = root.join(".purlis/app/hooks.sock");
    for harness in [Harness::Codex, Harness::Opencode] {
        let profile = wrapped_floor(harness, &root, &machine, &[4040, 4041], Some(&socket));
        // Every folder written…
        assert!(writes(&profile, &root.join("src/main.rs")), "{harness:?}");
        assert!(
            writes(&profile, Path::new("/Users/op/scratch/a.txt")),
            "{harness:?}"
        );
        // …but a PATH folder, the hook socket's folder, and what a later program runs, at any
        // depth and at the person's own level.
        for not in [
            held.join("tool"),
            socket.parent().expect("a folder").join("other"),
            root.join("repo/.git/hooks/pre-commit"),
            PathBuf::from("/Users/op/.gitconfig"),
            PathBuf::from("/Users/op/.config/git/config"),
            PathBuf::from("/Users/op/.ssh/config"),
            PathBuf::from("/Users/op/.ssh/authorized_keys"),
            // A name spelled another way is the same file on a case-folding disk.
            PathBuf::from("/Users/op/library/launchagents/x.plist"),
            PathBuf::from("/Users/op/.GitConfig"),
            PathBuf::from("/Users/op/Library/LaunchAgents/x.plist"),
            PathBuf::from("/Users/op/.zshrc"),
            PathBuf::from("/Users/op/.config/fish/config.fish"),
            PathBuf::from("/Users/op/.claude/settings.json"),
            PathBuf::from("/Users/op/.claude/hooks/run.sh"),
            PathBuf::from("/Users/op/.codex/config.toml"),
            PathBuf::from("/Users/op/.config/opencode/opencode.json"),
            PathBuf::from("/Users/op/Library/Application Support/Code/User/tasks.json"),
            PathBuf::from("/Users/op/Library/Application Support/Cursor/User/settings.json"),
        ] {
            assert!(
                !writes(&profile, &not),
                "{harness:?}: {} is writable",
                not.display()
            );
        }
        // ssh adds to its known hosts on a first connection: that stays writable.
        assert!(
            writes(&profile, Path::new("/Users/op/.ssh/known_hosts")),
            "{harness:?}"
        );
    }
}

/// The folders of the home Docker's installers link `docker` and its credential helpers into,
/// which purlis runs outside any sandbox for a Docker pool, are never a chat's to write
/// (#2752): each as written and where a link in its place leads. A project's own `.docker`
/// folder, and Docker's settings beside them, stay the chat's.
#[test]
fn the_homes_docker_folders_are_never_written_by_a_chat_and_a_projects_own_docker_folder_is() {
    use super::tests::writes;
    let (_dir, root) = project();
    let bin = tempfile::tempdir().expect("a bin");
    let home_dir = tempfile::tempdir().expect("a home");
    let home = real(home_dir.path());
    // OrbStack's folder is a link to where it keeps its programs.
    let elsewhere = tempfile::tempdir().expect("where a link leads");
    let kept = real(elsewhere.path());
    std::fs::create_dir_all(home.join(".orbstack")).expect("a folder");
    std::os::unix::fs::symlink(&kept, home.join(".orbstack/bin")).expect("a link");
    let machine = Machine {
        home: Some(home.clone()),
        ..machine_with(bin.path())
    };
    for harness in [Harness::Codex, Harness::Opencode] {
        let profile = wrapped_floor(harness, &root, &machine, &[4040, 4041], None);
        for folder in crate::dockerpool::DOCKER_HOME_FOLDERS {
            for not in [
                home.join(folder),
                home.join(folder).join("docker"),
                home.join(folder).join("docker-credential-desktop"),
            ] {
                assert!(
                    !writes(&profile, &not),
                    "{harness:?}: {} is writable",
                    not.display()
                );
            }
        }
        assert!(
            !writes(&profile, &kept.join("docker")),
            "{harness:?}: where the link leads is writable"
        );
        // Docker's registry logins are a credential (ADR 0067 §5 class 6, Q321): neither read
        // nor written, so no chat logs in there or names a helper a later `docker` runs.
        assert!(
            !writes(&profile, &home.join(".docker/config.json")),
            "{harness:?}: Docker's logins are writable"
        );
        for still in [
            home.join(".docker/buildx/activity/default"),
            root.join(".docker/compose.yaml"),
            root.join(".docker/bin/build.sh"),
        ] {
            assert!(
                writes(&profile, &still),
                "{harness:?}: {} is not writable",
                still.display()
            );
        }
    }
    // Claude Code's own sandbox holds each by its path in the home.
    let floor = floor_of(decided(Harness::ClaudeCode, &root, &machine));
    let deny_write = strings(&settings_of(&floor).sandbox["filesystem"]["denyWrite"]);
    for folder in crate::dockerpool::DOCKER_HOME_FOLDERS {
        let path = home.join(folder).display().to_string();
        assert!(deny_write.contains(&path), "{path} in {deny_write:?}");
    }
    assert!(
        deny_write.contains(&kept.display().to_string()),
        "{} in {deny_write:?}",
        kept.display()
    );
    assert!(
        !deny_write
            .iter()
            .any(|rule| rule.ends_with("**/.docker/bin")),
        "{deny_write:?}"
    );
}

/// The home's Docker folders are held under every spelling a case-folding disk takes (#2752):
/// where one is not there yet, a chat cannot make it under another spelling and put a program
/// in it. The folder that holds each `bin` is held as an entry alone (the person's ruling of
/// 2026-10-20): never made, moved aside or replaced, while what is in it beside `bin` is
/// written.
#[test]
fn the_homes_docker_folders_are_held_in_every_spelling_and_their_holders_as_entries() {
    use super::tests::writes;
    let (_dir, root) = project();
    let bin = tempfile::tempdir().expect("a bin");
    // None of the folders is there yet.
    let home_dir = tempfile::tempdir().expect("a home");
    let home = real(home_dir.path());
    let machine = Machine {
        home: Some(home.clone()),
        ..machine_with(bin.path())
    };
    for harness in [Harness::Codex, Harness::Opencode] {
        let profile = wrapped_floor(harness, &root, &machine, &[4040, 4041], None);
        for not in [
            ".Docker/Bin/docker",
            ".docker/BIN/docker-credential-desktop",
            ".ORBSTACK/BIN/docker",
            ".Rd/bin/docker",
            // Each holder, as itself and in another spelling.
            ".docker",
            ".DOCKER",
            ".orbstack",
            ".rd",
            ".RD",
        ] {
            assert!(
                !writes(&profile, &home.join(not)),
                "{harness:?}: {not} is writable"
            );
        }
        // The engine's socket each installer keeps in the home, which a run of `docker` is
        // pointed at where the system has none (#2752).
        for not in [
            ".docker/run/docker.sock",
            ".Docker/Run/docker.sock",
            ".orbstack/run/docker.sock",
            ".rd/docker.sock",
            ".colima/default/docker.sock",
            ".Lima/default/sock/docker.sock",
        ] {
            assert!(
                !writes(&profile, &home.join(not)),
                "{harness:?}: {not} is writable"
            );
        }
        // Docker's registry logins, under either spelling: a credential (Q321).
        for not in [".docker/config.json", ".Docker/config.json"] {
            assert!(
                !writes(&profile, &home.join(not)),
                "{harness:?}: {not} is writable"
            );
        }
        for still in [".docker/buildx/activity/default", ".rd/other"] {
            assert!(
                writes(&profile, &home.join(still)),
                "{harness:?}: {still} is not writable"
            );
        }
    }
    let floor = floor_of(decided(Harness::ClaudeCode, &root, &machine));
    let deny_write = strings(&settings_of(&floor).sandbox["filesystem"]["denyWrite"]);
    for folder in crate::dockerpool::DOCKER_HOME_FOLDERS {
        let path = home.join(folder).display().to_string();
        assert!(
            deny_write.contains(&claude::either_case(&path)),
            "{path} in either case in {deny_write:?}"
        );
    }
    // Claude Code holds what is below a path it is given, so a holder held as an entry alone is
    // not given to it: what is beside each `bin` stays written.
    let holder = home.join(".docker").display().to_string();
    assert!(!deny_write.contains(&holder), "{deny_write:?}");
}

/// The checked copies of Docker's settings purlis makes for each run of `docker` hold the
/// person's registry sign-ins: no chat reads or writes them (#2752).
#[test]
fn no_chat_reads_or_writes_the_copies_of_dockers_settings() {
    let (_dir, root) = project();
    let data = tempfile::tempdir().expect("a data home");
    let machine = Machine {
        env: crate::secrets::Env::of(&[(
            crate::datahome::HOME_VAR,
            &data.path().display().to_string(),
        )]),
        // Not under `/home`: on macOS that is an autofs mount, where every name that is not there
        // costs a trip to the automounter, and a start resolves hundreds of them (T1-46).
        home: Some(PathBuf::from("/nonexistent-home/op")),
        os: Os::MacOs,
    };
    let held = Denied::of(&root, &machine)
        .paths
        .into_iter()
        .find(|denial| denial.path.ends_with(crate::dockerpool::settings::DIR))
        .expect("the copies are denied");
    assert_eq!(held.access, Access::ReadWrite);
    assert_eq!(
        held.path,
        data.path().join(crate::dockerpool::settings::DIR)
    );
}

/// Where a Podman machine's helper and a rootless engine keep their socket, in the temporary
/// and the runtime folder, no chat writes either (D-2752-7).
#[test]
fn no_chat_writes_where_a_podman_machine_or_a_rootless_engine_keeps_its_socket() {
    let (_dir, root) = project();
    let machine = Machine {
        env: crate::secrets::Env::of(&[
            ("TMPDIR", "/var/folders/xy/T"),
            ("XDG_RUNTIME_DIR", "/run/user/1000"),
        ]),
        // Not under `/home`: on macOS that is an autofs mount, where every name that is not there
        // costs a trip to the automounter, and a start resolves hundreds of them (T1-46).
        home: Some(PathBuf::from("/nonexistent-home/op")),
        os: Os::Linux,
    };
    let denied: Vec<PathBuf> = Denied::of(&root, &machine)
        .paths
        .into_iter()
        .filter(|denial| denial.access == Access::Write)
        .map(|denial| denial.path)
        .collect();
    for held in [
        "/var/folders/xy/T/podman",
        "/run/user/1000/docker.sock",
        "/run/user/1000/podman",
        "/nonexistent-home/op/.colima",
        "/nonexistent-home/op/.lima",
    ] {
        assert!(
            denied.contains(&PathBuf::from(held)),
            "{held} in {denied:?}"
        );
    }
}

/// Podman's own folders are never a chat's to write (#2680, the person's ruling of 2026-10-20):
/// its settings, its storage and its run state, under every spelling on macOS; the folders
/// beside them stay the chat's.
#[test]
fn podmans_folders_are_never_written_by_a_chat() {
    use super::tests::writes;
    let (_dir, root) = project();
    let bin = tempfile::tempdir().expect("a bin");
    let home_dir = tempfile::tempdir().expect("a home");
    let home = real(home_dir.path());
    let config = home.join("cfg");
    let path = bin.path().display().to_string();
    let config_said = config.display().to_string();
    let machine = Machine {
        env: crate::secrets::Env::of(&[
            ("PATH", path.as_str()),
            ("XDG_CONFIG_HOME", config_said.as_str()),
            ("XDG_RUNTIME_DIR", "/run/user/1000"),
        ]),
        home: Some(home.clone()),
        os: Os::MacOs,
    };
    for harness in [Harness::Codex, Harness::Opencode] {
        let profile = wrapped_floor(harness, &root, &machine, &[4040, 4041], None);
        for not in [
            home.join(".config/containers/containers.conf"),
            home.join(".Config/Containers/containers.conf"),
            config.join("containers/containers.conf.d/x.conf"),
            home.join(".local/share/containers/storage/volumes/x"),
            PathBuf::from("/run/user/1000/containers/auth.json"),
            PathBuf::from("/run/user/1000/libpod/tmp/x"),
        ] {
            assert!(
                !writes(&profile, &not),
                "{harness:?}: {} is writable",
                not.display()
            );
        }
        for still in [
            home.join(".config/other/x"),
            home.join(".local/share/other/x"),
            PathBuf::from("/run/user/1000/other"),
            root.join("containers/x"),
        ] {
            assert!(
                writes(&profile, &still),
                "{harness:?}: {} is not writable",
                still.display()
            );
        }
    }
    // On Linux, whose disks do not fold case, each is held as it is spelled.
    let linux = Machine {
        os: Os::Linux,
        ..machine.clone()
    };
    let held: Vec<Denial> = Denied::of(&root, &linux)
        .paths
        .into_iter()
        .filter(|denial| denial.path.ends_with("containers") || denial.path.ends_with("libpod"))
        .collect();
    assert_eq!(held.len(), 5, "{held:?}");
    assert!(
        held.iter()
            .all(|denial| !denial.any_case && denial.access == Access::Write)
    );
}

/// Where `XDG_RUNTIME_DIR` is unset, as in an ssh session or one without systemd, Podman keeps
/// its run state in `/tmp` by the person's user id, and those folders are held from every
/// chat's writes instead (#2896).
#[test]
fn podmans_run_state_is_held_where_no_runtime_folder_is_named() {
    let (_dir, root) = project();
    let uid = rustix::process::getuid().as_raw();
    let held = |env: &[(&str, &str)]| -> Vec<PathBuf> {
        let machine = Machine {
            env: crate::secrets::Env::of(env),
            // Not under `/home`: on macOS that is an autofs mount, where every name that is not there
            // costs a trip to the automounter, and a start resolves hundreds of them (T1-46).
            home: Some(PathBuf::from("/nonexistent-home/op")),
            os: Os::Linux,
        };
        Denied::of(&root, &machine)
            .paths
            .into_iter()
            .filter(|denial| denial.access == Access::Write)
            .map(|denial| denial.path)
            .collect()
    };
    let fallback = [
        PathBuf::from(format!("/tmp/podman-run-{uid}")),
        PathBuf::from(format!("/tmp/storage-run-{uid}")),
        PathBuf::from(format!("/tmp/containers-user-{uid}")),
    ];
    let without = held(&[]);
    for one in &fallback {
        assert!(without.contains(one), "{} in {without:?}", one.display());
    }
    // With a runtime folder named, its own are held as before, and not the fallback.
    let with = held(&[("XDG_RUNTIME_DIR", "/run/user/1000")]);
    assert!(with.contains(&PathBuf::from("/run/user/1000/containers")));
    assert!(with.contains(&PathBuf::from("/run/user/1000/libpod")));
    for one in &fallback {
        assert!(!with.contains(one), "{}", one.display());
    }
}

/// The floor holds what reaches outside it (#2071 review): the profile applied for real, where
/// this machine can apply one.
#[cfg(target_os = "macos")]
#[test]
fn the_floor_starts_nothing_outside_it_and_reaches_no_socket_or_port_of_this_machine() {
    let can_apply =
        crate::forklock::status(std::process::Command::new(backend::SANDBOX_EXEC).args([
            "-p",
            "(version 1)(allow default)",
            "/usr/bin/true",
        ]))
        .is_ok_and(|status| status.success());
    if !can_apply {
        let _ = writeln!(
            std::io::stderr(),
            "skipped: this process is already sandboxed, so no second profile applies"
        );
        return;
    }
    let (_dir, root) = project();
    let sockets = tempfile::tempdir().expect("a folder for sockets");
    let hook = real(sockets.path()).join("hook.sock");
    let other = real(sockets.path()).join("other.sock");
    let _hook = std::os::unix::net::UnixListener::bind(&hook).expect("the hook socket");
    let _other = std::os::unix::net::UnixListener::bind(&other).expect("another socket");
    let proxy = std::net::TcpListener::bind("127.0.0.1:0").expect("a proxy port");
    let service = std::net::TcpListener::bind("127.0.0.1:0").expect("a local service");
    let proxy_port = proxy.local_addr().expect("its port").port();
    let service_port = service.local_addr().expect("its port").port();
    let bin = tempfile::tempdir().expect("a bin");
    let held = real(bin.path());
    let machine = machine_with(bin.path());
    let profile = wrapped_floor(Harness::Codex, &root, &machine, &[proxy_port], Some(&hook));
    let run = |script: &str| -> String {
        let out = crate::forklock::output(
            std::process::Command::new(backend::SANDBOX_EXEC)
                .args(["-p", &profile, "/bin/sh", "-c", script])
                .current_dir(&root),
        )
        .expect("it runs");
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    };
    let tried = |what: &str| format!("{what} >/dev/null 2>&1 && echo yes || echo no");
    // Files: written where nothing holds them, and not where the floor does.
    assert_eq!(
        run(&tried(&format!("touch {}/notes.txt", root.display()))),
        "yes"
    );
    assert_eq!(run(&tried(&format!("touch {}/tool", held.display()))), "no");
    // Nothing started outside the profile.
    for program in [
        "/bin/launchctl list",
        "/usr/bin/osascript -e 1",
        "/usr/bin/open -h",
    ] {
        assert_eq!(run(&tried(program)), "no", "{program}");
    }
    // Nor by a copy of a program: what launchd is asked is held, not the program asking.
    let copied = real(sockets.path()).join("l");
    std::fs::copy("/bin/launchctl", &copied).expect("a copy of launchctl");
    assert_eq!(
        run(&tried(&format!(
            "{} submit -l purlis.floor.test -- /usr/bin/true",
            copied.display()
        ))),
        "no",
        "a job handed to launchd"
    );
    // The control (#2533): macOS 26.6 no longer counts `job-creation` in `(allow default)`, so
    // there the floor less its rule refuses a submit too, and only an allow can show what the
    // rule itself does (measured on the macos-latest runner, where `(allow job-creation)` lets
    // a sandboxed submit through). So: with `job-creation` allowed right after the floor's
    // `(allow default)`, as an older macOS counts it, the floor still refuses the submit, and
    // with it allowed in the rule's place the submit goes through. The copy must submit
    // outside any sandbox, or the refusal proves nothing.
    let submits = |wrap: Option<&str>, label: &str| -> bool {
        let script = tried(&format!(
            "{} submit -l {label} -- /usr/bin/true",
            copied.display()
        ));
        let mut command = match wrap {
            Some(profile) => {
                let mut command = std::process::Command::new(backend::SANDBOX_EXEC);
                command.args(["-p", profile, "/bin/sh", "-c", &script]);
                command
            }
            None => {
                let mut command = std::process::Command::new("/bin/sh");
                command.args(["-c", &script]);
                command
            }
        };
        let out = crate::forklock::output(command.current_dir(&root)).expect("it runs");
        let _ = crate::forklock::status(
            std::process::Command::new("/bin/launchctl").args(["remove", label]),
        );
        String::from_utf8_lossy(&out.stdout).trim() == "yes"
    };
    assert!(
        submits(None, "purlis.floor.unsandboxed"),
        "the copy of launchctl submits a job outside any sandbox"
    );
    let base = "(version 1)\n(allow default)\n";
    assert!(profile.starts_with(base), "{profile}");
    let counted = profile.replacen(base, &format!("{base}(allow job-creation)\n"), 1);
    assert!(
        !submits(Some(&counted), "purlis.floor.counted"),
        "the floor refuses a job where (allow default) counts job-creation"
    );
    assert!(profile.contains("(deny job-creation)\n"), "{profile}");
    let allowed = profile.replace("(deny job-creation)\n", "(allow job-creation)\n");
    assert!(
        submits(Some(&allowed), "purlis.floor.control"),
        "the same submit with job-creation allowed in the rule's place"
    );
    let _ = crate::forklock::status(
        std::process::Command::new("/bin/launchctl").args(["remove", "purlis.floor.test"]),
    );
    // A later-code name spelled another way is refused too. In a home of its own: the hook
    // socket's folder is held unwritten whatever is in it, so a home there proves nothing.
    let homes = tempfile::tempdir().expect("a folder for a home");
    let home = real(homes.path()).join("home");
    assert_eq!(
        run(&tried(&format!(
            "mkdir -p {0}/library/launchagents && touch {0}/library/launchagents/x.plist",
            home.display()
        ))),
        "no"
    );
    // The control: a name beside it that nothing holds is written in the same home.
    assert_eq!(
        run(&tried(&format!(
            "mkdir -p {0}/library/launchagentz && touch {0}/library/launchagentz/x.plist",
            home.display()
        ))),
        "yes"
    );
    // The hook socket and the proxy's port, and no other socket or port of this machine.
    let nc = |target: &str| tried(&format!("/usr/bin/nc -z -w 2 {target}"));
    // A socket is connected to by zsh's own module: macOS 26.6's `nc -U -z` fails on a socket
    // that is listening, with no sandbox at all (#2489).
    let connect = |socket: &Path| {
        tried(&format!(
            "/bin/zsh -c 'zmodload zsh/net/socket && zsocket {}'",
            socket.display()
        ))
    };
    assert_eq!(run(&connect(hook.as_path())), "yes");
    assert_eq!(run(&connect(other.as_path())), "no");
    assert_eq!(run(&nc(&format!("127.0.0.1 {proxy_port}"))), "yes");
    assert_eq!(run(&nc(&format!("127.0.0.1 {service_port}"))), "no");
}

#[test]
fn a_claude_code_chat_at_the_floor_reaches_every_host_through_its_proxy() {
    let (_dir, root) = project();
    let applied = floor_of(decided(
        Harness::ClaudeCode,
        &root,
        &machine_with(Path::new("/opt/none")),
    ));
    let settings = settings_of(&applied);
    // No domain list, so Claude Code's own list and prompts decide nothing; no port of this
    // machine but the proxy's.
    assert!(settings.sandbox["network"].get("allowedDomains").is_none());
    assert_eq!(
        settings.sandbox["network"]["allowLocalBinding"],
        Value::Bool(false)
    );
    let through = settings.through([4040, 4041]);
    assert_eq!(through.sandbox["network"]["httpProxyPort"], 4040);
    // The proxy carries any host, and still no address of this machine.
    let serving = applied.serving(egress::Refusals::default(), None);
    let reach = &serving.reach;
    assert!(reach.decide("example.org", 443, &[443], &[]).carries());
    assert!(
        reach
            .decide("registry.example", 8080, &[443], &[])
            .carries()
    );
    assert!(!reach.decide("127.0.0.1", 6379, &[443], &[]).carries());
}

#[test]
fn a_later_code_name_is_held_in_either_case() {
    assert_eq!(
        seatbelt::either_case(r"\.ssh/rc"),
        r"\.([sS][sS]|[sS]ſ|ß|ẞ|ſ[sS]|ſſ)[hH]/[rR][cC]"
    );
}

/// A program in a Python virtual environment's `bin` (`Scripts` on Windows) belongs to the whole
/// environment, whatever it is called: what it imports is in its `lib`, and its `pyvenv.cfg`
/// says which interpreter runs it.
#[test]
fn a_program_in_a_virtual_environment_belongs_to_the_whole_environment() {
    let dir = tempfile::tempdir().expect("a folder");
    let venv = dir.path().join("tools").join("venv");
    for bin in ["bin", "Scripts"] {
        std::fs::create_dir_all(venv.join(bin)).expect("a folder");
    }
    std::fs::write(venv.join("pyvenv.cfg"), "home = /usr/bin\n").expect("a venv");
    for bin in ["bin", "Scripts"] {
        assert_eq!(package_root(&venv.join(bin).join("plugin")), venv, "{bin}");
    }
    // A `bin` with no `pyvenv.cfg` beside it is the folder the program is in.
    let plain = dir.path().join("plain").join("bin");
    std::fs::create_dir_all(&plain).expect("a folder");
    assert_eq!(package_root(&plain.join("tool")), plain);
}

#[test]
fn the_floor_holds_the_package_a_link_on_the_path_leads_to() {
    assert_eq!(
        package_root(Path::new("/opt/homebrew/Cellar/git/2.50.1/bin/git")),
        PathBuf::from("/opt/homebrew/Cellar/git")
    );
    assert_eq!(
        package_root(Path::new(
            "/opt/homebrew/lib/node_modules/@openai/codex/bin/codex.js"
        )),
        PathBuf::from("/opt/homebrew/lib/node_modules/@openai/codex")
    );
    assert_eq!(
        package_root(Path::new("/Users/op/.local/pipx/venvs/black/bin/black")),
        PathBuf::from("/Users/op/.local/pipx/venvs/black")
    );
    assert_eq!(
        package_root(Path::new("/usr/local/bin/tool")),
        PathBuf::from("/usr/local/bin")
    );
    // And a link on the PATH is followed to it.
    let (_dir, root) = project();
    let bin = tempfile::tempdir().expect("a bin");
    let keg = tempfile::tempdir().expect("a prefix");
    let program = real(keg.path()).join("Cellar/tool/1.0/bin/tool");
    std::fs::create_dir_all(program.parent().expect("a folder")).expect("a keg");
    std::fs::write(&program, "").expect("a program");
    std::os::unix::fs::symlink(&program, bin.path().join("tool")).expect("a link");
    let held = floor_held(&root, &machine_with(bin.path()), &[]);
    assert!(
        held.contains(&real(keg.path()).join("Cellar/tool")),
        "{held:?}"
    );
}

/// SO-10: at the floor a folder on the PATH is a block whose Allow lets the chat write it; at
/// the full sandbox it stays refused.
#[test]
fn a_path_folder_the_floor_holds_may_be_allowed() {
    let (_dir, root) = project();
    let bin = tempfile::tempdir().expect("a bin");
    let held = real(bin.path());
    // A harness's own temp root is never granted: a run inside one (a sandboxed developer
    // session) cannot stand a PATH folder anywhere else.
    if grant::HARNESS_TEMP.iter().any(|prefix| {
        held.display()
            .to_string()
            .contains(&format!("/tmp/{prefix}"))
    }) {
        let _ = writeln!(
            std::io::stderr(),
            "skipped: the temp folder here is a harness's own"
        );
        return;
    }
    let machine = machine_with(bin.path());
    let ground = grant::Ground::of(&root, &root, &machine);
    assert_eq!(
        grant::write(&held.display().to_string(), &ground.place()),
        Ok(held.clone())
    );
    std::fs::write(root.join("charter.toml"), "[sandbox]\nmode = \"on\"\n").expect("on");
    let ground = grant::Ground::of(&root, &root, &machine);
    assert!(grant::write(&held.display().to_string(), &ground.place()).is_err());
}

/// **`Ground::of` names what the floor holds at every level** (the re-review of #7105): the
/// `PATH` folder a project's `[policy]` never answers is in `floor_held` at the floor and at the
/// full sandbox alike, where nothing else lists it, so `unasked_write` refuses it at both.
#[test]
fn ground_of_names_what_the_floor_holds_at_the_floor_and_at_the_full_sandbox() {
    let (_dir, root) = project();
    let bin = tempfile::tempdir().expect("a bin");
    let held = real(bin.path());
    let machine = machine_with(bin.path());
    let at_floor = grant::Ground::of(&root, &root, &machine);
    assert!(at_floor.floor);
    assert!(
        at_floor.floor_held.contains(&held),
        "{:?}",
        at_floor.floor_held
    );
    std::fs::write(root.join("charter.toml"), "[sandbox]\nmode = \"on\"\n").expect("on");
    let full = grant::Ground::of(&root, &root, &machine);
    assert!(!full.floor);
    assert!(full.floor_held.contains(&held), "{:?}", full.floor_held);
    for ground in [&at_floor, &full] {
        assert!(grant::unasked_write(&held.display().to_string(), ground).is_err());
    }
}

#[test]
fn the_floor_keeps_the_projects_certificate_checks() {
    let (_dir, root) = project();
    let machine = machine_with(Path::new("/opt/none"));
    assert!(
        Compiled::floor(&root, &machine, &grant::Grants::default())
            .widened
            .trust
    );
    std::fs::write(
        root.join("charter.toml"),
        "[sandbox]\ncertificate-checks = false\n",
    )
    .expect("charter.toml");
    assert!(
        !Compiled::floor(&root, &machine, &grant::Grants::default())
            .widened
            .trust
    );
}

#[test]
fn the_floor_keeps_the_projects_own_terminal_only() {
    let (_dir, root) = project();
    let machine = machine_with(Path::new("/opt/none"));
    assert!(
        !Compiled::floor(&root, &machine, &grant::Grants::default())
            .widened
            .own_terminal_only
    );
    std::fs::write(
        root.join("charter.toml"),
        "[sandbox]\nown-terminal-only = true\n",
    )
    .expect("charter.toml");
    assert!(
        Compiled::floor(&root, &machine, &grant::Grants::default())
            .widened
            .own_terminal_only
    );
}

/// qw384's services on this Mac reach a chat at the floor as at the full sandbox: the one port
/// a person allowed, through the proxy and in the wrap's profile, and no other.
#[test]
fn a_service_on_this_mac_a_person_allowed_is_reached_at_the_floor() {
    let (_dir, root) = project();
    let machine = machine_with(Path::new("/opt/none"));
    let chat = grant::Grants {
        ports: vec![5432],
        ..grant::Grants::default()
    };
    let compiled = Compiled::floor(&root, &machine, &chat);
    assert_eq!(compiled.widened.ports, [5432]);
    assert!(
        compiled
            .reach
            .decide("127.0.0.1", 5432, &[443], &[])
            .carries()
    );
    assert!(
        !compiled
            .reach
            .decide("127.0.0.1", 6379, &[443], &[])
            .carries()
    );
    assert!(
        compiled
            .reach
            .decide("example.org", 443, &[443], &[])
            .carries()
    );
    let profile = wrapped_floor_of(Harness::Codex, &compiled, &[4040]);
    let allowed = profile
        .find(&localport::seatbelt_rule(5432))
        .expect("the port");
    let held = profile
        .find("(deny network-outbound (remote ip \"localhost:*\"))")
        .expect("the loopback held");
    assert!(held < allowed, "given back after the hold");
}

/// The floor profile of a wrapped harness compiled from `compiled`.
fn wrapped_floor_of(harness: Harness, compiled: &Compiled, ports: &[u16]) -> String {
    let compile = compiler(harness).expect("a compiler");
    match compile(compiled).expect("compiled") {
        Form::Codex(wrap) => codex::floor_profile(&wrap, ports, None),
        Form::Opencode(wrap) => opencode::floor_profile(&wrap, ports, None),
        Form::ClaudeCode(_) | Form::ClaudeWrapped(_) => unreachable!(),
    }
    .expect("a profile")
}

#[test]
fn the_floor_confines_a_chat_to_no_folder_so_one_with_none_of_its_own_still_starts() {
    let (_dir, root) = project();
    let applied = floor_of(decided(
        Harness::Codex,
        &root,
        &machine_with(Path::new("/opt/none")),
    ));
    let words = || Words {
        program: "codex".to_owned(),
        command: Vec::new(),
        armed: Vec::new(),
        charters: Vec::new(),
    };
    // Past the folder checks, a line asks for the chat's proxy, which no test starts: that is
    // the refusal a chat that passed them meets here.
    let past_its_folder = |line: Result<Line, String>| {
        line.expect_err("no proxy here")
            .contains("egress proxy was not started")
    };
    // No folder of its own: read at the project's root, not refused for it.
    assert!(past_its_folder(applied.line(words(), &At::default())));
    // Nor one outside the project: the floor holds what it holds wherever the chat stands.
    let outside = tempfile::tempdir().expect("a folder outside");
    let outside = outside.path().canonicalize().expect("a real folder");
    let at = At {
        cwd: Some(&outside),
        ..At::default()
    };
    assert!(past_its_folder(applied.line(words(), &at)));
    // The full sandbox still refuses a chat with no folder of its own.
    std::fs::write(root.join("charter.toml"), "[sandbox]\nmode = \"on\"\n").expect("on");
    let full = floor_of(decided(
        Harness::Codex,
        &root,
        &machine_with(Path::new("/opt/none")),
    ));
    let refused = full.line(words(), &At::default()).expect_err("refused");
    assert!(refused.contains("no folder of its own"), "{refused}");
}

/// **Another project's purlis files are held at the floor, and its vaults are not read**
/// (#2071): a chat in one project writes every folder, so the state folder and the manifests
/// of every project are held by name wherever they are, and no project's vaults are read.
#[cfg(target_os = "macos")]
#[test]
fn a_chat_at_the_floor_writes_no_other_projects_purlis_files_and_reads_no_vault() {
    let can_apply =
        crate::forklock::status(std::process::Command::new(backend::SANDBOX_EXEC).args([
            "-p",
            "(version 1)(allow default)",
            "/usr/bin/true",
        ]))
        .is_ok_and(|status| status.success());
    if !can_apply {
        let _ = writeln!(
            std::io::stderr(),
            "skipped: this process is already sandboxed, so no second profile applies"
        );
        return;
    }
    let (_dir, root) = project();
    let (_sibling, other) = project();
    let kept = other.join(".purlis").join("vaults");
    std::fs::create_dir_all(&kept).expect("its vaults");
    std::fs::write(kept.join("ops.json"), "{}").expect("a vault");
    std::fs::write(other.join("notes.txt"), "x").expect("a note");
    let profile = wrapped_floor(
        Harness::Codex,
        &root,
        &machine_with(Path::new("/opt/none")),
        &[],
        None,
    );
    let tried = |script: &str| -> bool {
        crate::forklock::output(
            std::process::Command::new(backend::SANDBOX_EXEC)
                .args(["-p", &profile, "/bin/sh", "-c", script])
                .current_dir(&root),
        )
        .expect("it runs")
        .status
        .success()
    };
    let other = other.display();
    // The control: the other project itself is written and read.
    assert!(tried(&format!("echo y >> {other}/notes.txt")));
    assert!(tried(&format!("head -c 1 {other}/notes.txt")));
    let vault = format!("{other}/.purlis/vaults/ops.json");
    for refused in [
        // Its approvals: its next chat would run what nobody approved.
        format!("echo '{{}}' > {other}/.purlis/harness-profiles-launched.json"),
        format!("mkdir -p {other}/.charter && echo x > {other}/.charter/mcp-approved.json"),
        // Its manifests: taking its full sandbox away, or what its chats are handed.
        format!("echo x > {other}/purlis.toml"),
        format!("rm {other}/charter.toml"),
        format!("echo x > {other}/purlis.local.toml"),
        // However the name is spelled.
        format!("echo x > {other}/.PURLIS/x"),
        format!("echo x > {other}/Purlis.toml"),
        // Its vaults, written or read.
        format!("echo x > {vault}"),
        format!("head -c 1 {vault}"),
        format!("head -c 1 {other}/.Purlis/Vaults/ops.json"),
    ] {
        assert!(!tried(&refused), "{refused} was let through");
    }
}

#[test]
fn every_projects_purlis_files_are_held_by_name_and_no_projects_vault_is_read() {
    let (_dir, root) = project();
    let machine = machine_with(Path::new("/opt/none"));
    // The floor, for Codex and opencode: by name, anywhere, in either case.
    let profile = wrapped_floor(Harness::Codex, &root, &machine, &[], None);
    for rule in seatbelt::every_project_rules()
        .expect("rules")
        .into_iter()
        .chain(seatbelt::vaults_everywhere_rules().expect("rules"))
    {
        assert!(
            profile.contains(&rule),
            "{rule} is not in the floor's profile"
        );
    }
    assert!(
        profile.contains(r#"[pP][uU][rR][lL][iI][sS]"#),
        "a name in either case"
    );
    // The floor, for Claude Code: every project's state folder and manifests unwritten, and no
    // project's vaults read, by its commands and by its own tools.
    let settings = settings_of(&floor_of(decided(Harness::ClaudeCode, &root, &machine)));
    let fs = &settings.sandbox["filesystem"];
    let uncased =
        |list: Vec<String>| -> Vec<String> { list.iter().map(|it| claude::uncased(it)).collect() };
    let deny_write = uncased(strings(&fs["denyWrite"]));
    let deny_read = uncased(strings(&fs["denyRead"]));
    for state in crate::names::STATE_DIR.spellings() {
        assert!(deny_write.contains(&format!("/**/{state}/**")), "{state}");
        assert!(
            deny_read.contains(&format!("/**/{state}/vaults/**")),
            "{state}"
        );
        assert!(
            settings
                .deny
                .contains(&format!("Read(//**/{state}/vaults/**)")),
            "{state}"
        );
    }
    for name in MANIFESTS {
        assert!(deny_write.contains(&format!("/**/{name}")), "{name}");
    }
}

#[test]
fn no_projects_vault_is_read_at_the_full_sandbox_either() {
    let (_dir, root) = project();
    std::fs::write(root.join("charter.toml"), "[sandbox]\nmode = \"on\"\n").expect("on");
    let machine = machine_with(Path::new("/opt/none"));
    let compiled = match decided(Harness::Codex, &root, &machine) {
        Some(Decided::Sandboxed(applied)) => applied,
        other => panic!("not sandboxed: {other:?}"),
    };
    let Form::Codex(wrap) = compiled.form() else {
        panic!("not Codex's form");
    };
    let profile = codex::profile(wrap, &root, Path::new("/tmp"), &[], None).expect("a profile");
    for rule in seatbelt::vaults_everywhere_rules().expect("rules") {
        assert!(profile.contains(&rule), "{rule} is not in the full profile");
    }
    // Nor does the full sandbox take on the floor's every-project write rules: it writes no
    // other project in the first place.
    for rule in seatbelt::every_project_rules().expect("rules") {
        assert!(!profile.contains(&rule), "{rule}");
    }
    let claude = match decided(Harness::ClaudeCode, &root, &machine) {
        Some(Decided::Sandboxed(applied)) => settings_of(&applied),
        other => panic!("not sandboxed: {other:?}"),
    };
    let deny_read: Vec<String> = strings(&claude.sandbox["filesystem"]["denyRead"])
        .iter()
        .map(|it| claude::uncased(it))
        .collect();
    for state in crate::names::STATE_DIR.spellings() {
        assert!(
            deny_read.contains(&format!("/**/{state}/vaults/**")),
            "{state}"
        );
    }
}

#[test]
fn the_persons_own_claude_code_settings_are_never_written_at_either_level() {
    // ADR 0067 as amended 2026-10-15: a sandboxed chat runs on the person's own Claude Code
    // settings and purlis's, so neither its commands nor its Edit tool write the person's.
    for manifest in [
        "schema = 1\n",
        "[sandbox]\nmode = \"on\"\negress = [\"model-providers\", \"forge\"]\n",
    ] {
        let (_dir, root) = project();
        std::fs::write(root.join("charter.toml"), manifest).expect("charter.toml");
        let applied = floor_of(decided(
            Harness::ClaudeCode,
            &root,
            &machine_with(Path::new("/opt/none")),
        ));
        let level = applied.level();
        let settings = settings_of(&applied);
        let filesystem = &settings.sandbox["filesystem"];
        let allow_write = strings(&filesystem["allowWrite"]);
        let deny_write = strings(&filesystem["denyWrite"]);
        for file in ["settings.json", "settings.local.json"] {
            let path = format!("/nonexistent-home/op/.claude/{file}");
            // Its commands: not writable, by name or because nothing grants the home.
            let named = deny_write.contains(&path);
            let granted = allow_write
                .iter()
                .any(|allowed| allowed == "/" || path.starts_with(&format!("{allowed}/")));
            assert!(
                named || !granted,
                "{level:?}: {path} is written: {filesystem}"
            );
            // Its Edit tool: refused by name.
            let rule = format!("Edit(/{path})");
            assert!(
                settings.deny.contains(&rule),
                "{level:?}: no {rule} in {:?}",
                settings.deny
            );
        }
    }
}

/// #1040: at the floor on Linux, what a session starts or loads at login, in the person's
/// home, is held like macOS's launch agents; a file nothing names is written.
#[test]
fn at_the_floor_on_linux_nothing_a_session_starts_at_login_is_written() {
    let (_dir, root) = project();
    let linux = Machine {
        os: Os::Linux,
        ..machine_with(Path::new("/opt/none"))
    };
    let applied = floor_of(decided(Harness::Opencode, &root, &linux));
    let Form::Opencode(wrap) = applied.form() else {
        panic!("compiled for opencode: {:?}", applied.form());
    };
    let profile = opencode::floor_profile(wrap, &[4040], None).expect("a profile");
    let read = purlis_linux_sandbox::profile::Profile::parse(&profile).expect("read whole");
    let made = |path: &str, kind| {
        read.allows(&purlis_linux_sandbox::profile::Op::File {
            what: purlis_linux_sandbox::profile::FileOp::Create,
            path: Path::new(path),
            kind,
        })
    };
    use purlis_linux_sandbox::profile::Kind;
    for held in [
        "/nonexistent-home/op/.config/systemd/user/x.service",
        "/nonexistent-home/op/.config/systemd/user",
        "/nonexistent-home/op/.local/share/systemd/user/x.timer",
        "/nonexistent-home/op/.config/autostart/x.desktop",
        "/nonexistent-home/op/.config/environment.d/x.conf",
        "/nonexistent-home/op/.local/share/applications/x.desktop",
        "/nonexistent-home/op/.pam_environment",
        "/nonexistent-home/op/.xprofile",
        "/nonexistent-home/op/.config/Code/User/tasks.json",
    ] {
        assert!(!made(held, Kind::Regular), "{held}");
    }
    assert!(made("/nonexistent-home/op/notes.txt", Kind::Regular));
}

/// purlis's own plugin and git hooks, laid out outside the project: `(install, data, plugin,
/// git hooks)`, the two folders kept alive by the first two.
fn a_kit_outside() -> (tempfile::TempDir, tempfile::TempDir, PathBuf, PathBuf) {
    let install = tempfile::tempdir().expect("an install folder");
    let data = tempfile::tempdir().expect("a data folder");
    let plugin = real(install.path()).join("plugin");
    let git_hooks = real(data.path()).join("git-hooks");
    std::fs::create_dir_all(plugin.join("hooks")).expect("the plugin");
    std::fs::create_dir_all(&git_hooks).expect("the git hooks");
    (install, data, plugin, git_hooks)
}

/// What purlis arms a chat with, by where each lies.
fn armed<'a>(
    binary: Option<&'a Path>,
    plugin: Option<&'a Path>,
    git_hooks: Option<&'a Path>,
) -> ArmedWith<'a> {
    ArmedWith {
        binary,
        plugin,
        git_hooks,
        skill_sets: None,
    }
}

/// An app bundle outside the project, laid out as purlis's ships on a Mac, and its program.
fn an_app_bundle() -> (tempfile::TempDir, PathBuf) {
    let install = tempfile::tempdir().expect("an install folder");
    let contents = real(install.path()).join("purlis.app/Contents");
    std::fs::create_dir_all(contents.join("MacOS")).expect("the bundle");
    std::fs::create_dir_all(contents.join("Resources/plugin")).expect("its plugin");
    std::fs::write(contents.join("Info.plist"), "").expect("its Info.plist");
    let binary = contents.join("MacOS/purlis");
    std::fs::write(&binary, "").expect("its program");
    (install, binary)
}

#[test]
fn the_floor_holds_the_whole_app_bundle_or_the_package_purlis_runs_from() {
    let (_dir, root) = project();
    let bin = tempfile::tempdir().expect("a bin");
    let (install, binary) = an_app_bundle();
    let bundle = real(install.path()).join("purlis.app");
    assert_eq!(install_root(&binary), bundle);
    let mut applied = floor_of(decided(
        Harness::ClaudeCode,
        &root,
        &machine_with(bin.path()),
    ));
    let plugin = bundle.join("Contents/Resources/plugin");
    applied
        .hold_kit(armed(Some(&binary), Some(&plugin), None), &root, &[])
        .expect("a bundle outside what the chat writes");
    assert!(
        applied.confines().held.contains(&bundle),
        "{:?}",
        applied.confines().held
    );
    let deny_write = strings(&settings_of(&applied).sandbox["filesystem"]["denyWrite"]);
    assert!(
        deny_write.contains(&bundle.display().to_string()),
        "{deny_write:?}"
    );
    // A program that is not in a bundle: the folder it is in.
    let elsewhere = tempfile::tempdir().expect("an install folder");
    let program = real(elsewhere.path()).join("bin/purlis");
    std::fs::create_dir_all(program.parent().expect("a folder")).expect("its folder");
    std::fs::write(&program, "").expect("a program");
    assert_eq!(install_root(&program), real(elsewhere.path()).join("bin"));
}

#[test]
fn purlis_s_own_program_where_the_chat_writes_is_refused_at_either_level() {
    let (_dir, root) = project();
    let bin = tempfile::tempdir().expect("a bin");
    let in_project = root.join("target/debug/purlis");
    std::fs::create_dir_all(in_project.parent().expect("a folder")).expect("a build folder");
    std::fs::write(&in_project, "").expect("a program in the project");
    let mut floor = floor_of(decided(Harness::Codex, &root, &machine_with(bin.path())));
    assert_eq!(
        floor.hold_kit(armed(Some(&in_project), None, None), &root, &[]),
        Err(NotStarted::KitWritable(in_project.clone()))
    );
    std::fs::write(
        root.join("charter.toml"),
        "[sandbox]\nmode = \"on\"\negress = [\"model-providers\"]\n",
    )
    .expect("charter.toml");
    let (_app, binary) = an_app_bundle();
    let mut full = floor_of(decided(
        Harness::ClaudeCode,
        &root,
        &machine_with(bin.path()),
    ));
    assert_eq!(full.level(), Level::Full);
    assert_eq!(
        full.hold_kit(armed(Some(&binary), None, None), &root, &[]),
        Err(NotStarted::KitWritable(binary.clone())),
        "a program in a temp folder"
    );
}

#[test]
fn what_a_chat_is_armed_with_is_held_inside_a_folder_a_person_let_it_write_too() {
    let (_dir, root) = project();
    let bin = tempfile::tempdir().expect("a bin");
    let (_install, data, plugin, git_hooks) = a_kit_outside();
    let mut applied = floor_of(decided(
        Harness::ClaudeCode,
        &root,
        &machine_with(bin.path()),
    ));
    // A person let the chat write the whole data folder.
    applied.confines.writable.push(real(data.path()));
    applied
        .hold_kit(armed(None, Some(&plugin), Some(&git_hooks)), &root, &[])
        .expect("held");
    assert!(applied.confines().held.contains(&git_hooks));
    let deny_write = strings(&settings_of(&applied).sandbox["filesystem"]["denyWrite"]);
    assert!(
        deny_write.contains(&git_hooks.display().to_string()),
        "{deny_write:?}"
    );
}

#[test]
fn the_floor_holds_the_plugin_and_git_hooks_a_chat_is_armed_with() {
    use super::tests::writes;
    let (_dir, root) = project();
    let bin = tempfile::tempdir().expect("a bin");
    let (_install, _data, plugin, git_hooks) = a_kit_outside();
    for harness in [Harness::ClaudeCode, Harness::Codex, Harness::Opencode] {
        let mut applied = floor_of(decided(harness, &root, &machine_with(bin.path())));
        applied
            .hold_kit(armed(None, Some(&plugin), Some(&git_hooks)), &root, &[])
            .expect("a kit outside what the chat writes");
        // Held for a run for the chat too.
        for folder in [&plugin, &git_hooks] {
            assert!(
                applied.confines().held.contains(folder),
                "{harness:?}: {}",
                folder.display()
            );
        }
        match applied.form() {
            Form::ClaudeCode(settings) => {
                let deny_write = strings(&settings.sandbox["filesystem"]["denyWrite"]);
                for folder in [&plugin, &git_hooks] {
                    assert!(
                        deny_write.contains(&folder.display().to_string()),
                        "{deny_write:?}"
                    );
                    assert!(
                        settings
                            .deny
                            .contains(&format!("Edit(/{}/**)", folder.display())),
                        "{:?}",
                        settings.deny
                    );
                }
            }
            form => {
                let profile = match form {
                    Form::Codex(wrap) => codex::floor_profile(wrap, &[], None),
                    Form::Opencode(wrap) => opencode::floor_profile(wrap, &[], None),
                    Form::ClaudeCode(_) | Form::ClaudeWrapped(_) => unreachable!(),
                }
                .expect("a profile");
                assert!(writes(&profile, &root.join("notes.txt")), "{harness:?}");
                for not in [
                    plugin.join("hooks/hooks.json"),
                    git_hooks.join("pre-commit"),
                ] {
                    assert!(
                        !writes(&profile, &not),
                        "{harness:?}: {} is writable",
                        not.display()
                    );
                }
            }
        }
    }
}

#[test]
fn a_plugin_where_the_chat_writes_is_refused_at_either_level() {
    let (_dir, root) = project();
    let bin = tempfile::tempdir().expect("a bin");
    let (_install, _data, plugin, git_hooks) = a_kit_outside();
    let in_project = root.join("tools/plugin");
    std::fs::create_dir_all(&in_project).expect("a plugin in the project");
    for harness in [Harness::ClaudeCode, Harness::Codex] {
        let mut floor = floor_of(decided(harness, &root, &machine_with(bin.path())));
        assert_eq!(
            floor.hold_kit(armed(None, Some(&in_project), Some(&git_hooks)), &root, &[]),
            Err(NotStarted::KitWritable(in_project.clone())),
            "{harness:?}"
        );
    }
    // The full sandbox lets a chat write the temp folders: a plugin there is refused too.
    std::fs::write(
        root.join("charter.toml"),
        "[sandbox]\nmode = \"on\"\negress = [\"model-providers\"]\n",
    )
    .expect("charter.toml");
    let mut full = floor_of(decided(
        Harness::ClaudeCode,
        &root,
        &machine_with(bin.path()),
    ));
    assert_eq!(full.level(), Level::Full);
    let refused = full
        .hold_kit(armed(None, Some(&plugin), Some(&git_hooks)), &root, &[])
        .expect_err("a plugin in a temp folder");
    assert_eq!(refused, NotStarted::KitWritable(plugin.clone()));
    let said = refused.to_string();
    assert!(said.contains(&plugin.display().to_string()), "{said}");
    assert!(
        said.contains("Install purlis outside the project and outside what a chat may write"),
        "{said}"
    );
}

/// The plugin and git hooks a chat at the floor is armed with, held where this Mac applies the
/// profile for real; the project beside them is still written.
#[cfg(target_os = "macos")]
#[test]
fn a_chat_at_the_floor_on_a_mac_writes_neither_the_plugin_nor_the_git_hooks() {
    let can_apply =
        crate::forklock::status(std::process::Command::new(backend::SANDBOX_EXEC).args([
            "-p",
            "(version 1)(allow default)",
            "/usr/bin/true",
        ]))
        .is_ok_and(|status| status.success());
    if !can_apply {
        let _ = writeln!(
            std::io::stderr(),
            "skipped: this process is already sandboxed, so no second profile applies"
        );
        return;
    }
    let (_dir, root) = project();
    let (_install, _data, plugin, git_hooks) = a_kit_outside();
    let (_app, binary) = an_app_bundle();
    let mut applied = floor_of(decided(
        Harness::Codex,
        &root,
        &machine_with(Path::new("/opt/none")),
    ));
    applied
        .hold_kit(
            armed(Some(&binary), Some(&plugin), Some(&git_hooks)),
            &root,
            &[],
        )
        .expect("a kit outside what the chat writes");
    let bundle = install_root(&binary);
    let Form::Codex(wrap) = applied.form() else {
        panic!("not Codex's");
    };
    let profile = codex::floor_profile(wrap, &[], None).expect("a profile");
    let tried = |script: &str| -> bool {
        crate::forklock::output(
            std::process::Command::new(backend::SANDBOX_EXEC)
                .args(["-p", &profile, "/bin/sh", "-c", script])
                .current_dir(&root),
        )
        .expect("it runs")
        .status
        .success()
    };
    assert!(tried(&format!("echo x > {}/notes.txt", root.display())));
    for refused in [
        format!("echo x > {}/hooks/hooks.json", plugin.display()),
        format!("echo x > {}/pre-commit", git_hooks.display()),
        format!("mv {} {}.aside", plugin.display(), plugin.display()),
        format!("mv {} {}.aside", git_hooks.display(), git_hooks.display()),
        // A folder above one held is never moved aside with it.
        format!(
            "mv {0} {0}.aside",
            plugin.parent().expect("a parent").display()
        ),
        format!(
            "mv {0} {0}.aside",
            git_hooks.parent().expect("a parent").display()
        ),
        // purlis's own program, and everything else its bundle ships.
        format!("echo x > {}", binary.display()),
        format!("echo x > {}/Contents/Info.plist", bundle.display()),
        format!("mv {0} {0}.aside", bundle.display()),
    ] {
        assert!(!tried(&refused), "{refused} was let through");
    }
}

/// #2428: no profile purlis compiles for a chat it wraps on Linux reaches the system's name
/// lookup through its local sockets (systemd-resolved's, nscd's, sssd's, avahi's), at the floor
/// or at the full sandbox: a chat's names are looked up by purlis's proxy.
#[test]
fn on_linux_no_compiled_profile_reaches_the_system_s_name_lookup() {
    use purlis_linux_sandbox::profile::{Op, Profile, Remote};
    let linux = Machine {
        os: Os::Linux,
        ..machine_with(Path::new("/opt/none"))
    };
    for harness in [Harness::Codex, Harness::Opencode] {
        let (_floor_dir, floor_root) = project();
        let floor = floor_of(decided(harness, &floor_root, &linux));
        let (_full_dir, full_root) = project();
        std::fs::write(
            full_root.join("charter.toml"),
            "schema = 1\n[sandbox]\nmode = \"on\"\n",
        )
        .expect("charter.toml");
        let full = floor_of(decided(harness, &full_root, &linux));
        let tmp = full_root.join(".tmp-chat");
        std::fs::create_dir_all(&tmp).expect("a temp folder");
        let at_the_floor = match floor.form() {
            Form::Codex(wrap) => codex::floor_profile(wrap, &[4040], None),
            Form::Opencode(wrap) => opencode::floor_profile(wrap, &[4040], None),
            other => panic!("compiled for {harness:?}: {other:?}"),
        }
        .expect("the floor's profile");
        let at_full = match full.form() {
            Form::Codex(wrap) => codex::profile(wrap, &full_root, &tmp, &[4040], None),
            Form::Opencode(wrap) => opencode::profile(wrap, &full_root, &tmp, &[4040], None),
            other => panic!("compiled for {harness:?}: {other:?}"),
        }
        .expect("the full profile");
        for profile in [at_the_floor, at_full] {
            let read = Profile::parse(&profile).expect("read whole");
            for socket in crate::sandboxblock::RESOLVER_SOCKETS {
                assert!(
                    !read.allows(&Op::Connect(Remote::Unix(Some(Path::new(socket))))),
                    "{harness:?}: {socket}"
                );
            }
        }
    }
}

#[test]
fn no_chat_writes_a_workspaces_manifest_at_the_floor_or_in_the_full_sandbox() {
    let (_dir, root) = project();
    for workspace in ["alpha", "Beta"] {
        std::fs::create_dir_all(root.join("workspaces").join(workspace)).expect("a workspace");
    }
    let machine = machine_with(Path::new("/opt/none"));

    // The floor, for Codex and opencode: `…/workspaces/<any>/workspace.json`, in any case.
    let profile = wrapped_floor(Harness::Codex, &root, &machine, &[], None);
    let rule = format!(
        "(deny file-write* file-link (regex {}))",
        seatbelt::string(&seatbelt::workspace_manifests_regex()).expect("a string")
    );
    assert!(
        profile.contains(&rule),
        "{rule} is not in the floor's profile"
    );
    let pattern = regex::Regex::new(&seatbelt::workspace_manifests_regex()).expect("a regex");
    for held in [
        "/p/workspaces/alpha/workspace.json",
        "/p/Workspaces/alpha/Workspace.JSON",
        "/elsewhere/workspaces/new/workspace.json",
    ] {
        assert!(pattern.is_match(held), "{held}");
    }
    for free in [
        "/p/workspaces/alpha/web/workspace.json",
        "/p/workspaces/workspace.json",
        "/p/workspaces/alpha/workspace.json.bak",
    ] {
        assert!(!pattern.is_match(free), "{free}");
    }

    // The floor, for Claude Code: its commands and its own tools.
    let settings = settings_of(&floor_of(decided(Harness::ClaudeCode, &root, &machine)));
    let deny_write: Vec<String> = strings(&settings.sandbox["filesystem"]["denyWrite"])
        .iter()
        .map(|it| claude::uncased(it))
        .collect();
    assert!(
        deny_write.contains(&"/**/workspaces/*/workspace.json".to_owned()),
        "{deny_write:?}"
    );

    // The full sandbox: each of the project's workspaces' by its path, in any case.
    std::fs::write(root.join("charter.toml"), "[sandbox]\nmode = \"on\"\n").expect("on");
    let compiled = match decided(Harness::Codex, &root, &machine) {
        Some(Decided::Sandboxed(applied)) => applied,
        other => panic!("not sandboxed: {other:?}"),
    };
    for workspace in ["alpha", "Beta"] {
        let path = root
            .join("workspaces")
            .join(workspace)
            .join("workspace.json");
        assert!(
            compiled.denied.iter().any(|denial| denial.path == path
                && denial.any_case
                && denial.access == Access::Write),
            "{} is not held",
            path.display()
        );
    }
}

#[test]
fn no_planes_workspace_folder_is_moved_aside_and_any_other_workspaces_folder_is_written() {
    let (_dir, root) = project();
    std::fs::create_dir_all(root.join("workspaces/alpha")).expect("a workspace");
    let machine = machine_with(Path::new("/opt/none"));
    let rules = seatbelt::workspace_folder_rules(std::slice::from_ref(&root)).expect("rules");
    assert!(
        rules
            .iter()
            .all(|rule| rule.contains("(vnode-type DIRECTORY)")),
        "{rules:?}"
    );

    // The plane's own, at the floor and in the full sandbox, as a chat is given them.
    let at_the_floor = floor_of(decided(Harness::Codex, &root, &machine));
    let Form::Codex(floor_wrap) = at_the_floor.form() else {
        panic!("not Codex's form");
    };
    let floor = codex::floor_profile(floor_wrap, &[], None).expect("a profile");
    std::fs::write(root.join("charter.toml"), "[sandbox]\nmode = \"on\"\n").expect("on");
    let compiled = match decided(Harness::Codex, &root, &machine) {
        Some(Decided::Sandboxed(applied)) => applied,
        other => panic!("not sandboxed: {other:?}"),
    };
    let Form::Codex(wrap) = compiled.form() else {
        panic!("not Codex's form");
    };
    let full = codex::profile(wrap, &root, Path::new("/tmp"), &[], None).expect("a profile");
    for rule in &rules {
        assert!(floor.contains(rule), "{rule} is not in the floor's profile");
        assert!(full.contains(rule), "{rule} is not in the full profile");
    }

    // `mv workspaces/late /p/aside`, write `/p/aside/workspace.json`, `mv /p/aside
    // workspaces/late`: the first move names a folder entry the rule holds, so it is refused.
    let held: Vec<regex::Regex> = seatbelt::workspace_folders_regexes(&root)
        .iter()
        .map(|one| regex::Regex::new(one).expect("a regex"))
        .collect();
    let matched = |path: &str| held.iter().any(|one| one.is_match(path));
    let p = root.display().to_string();
    for entry in [
        format!("{p}/workspaces/late"),
        format!("{p}/workspaces"),
        format!("{p}/Workspaces/Late"),
    ] {
        assert!(matched(&entry), "{entry} is not held");
    }
    // What is in a workspace, a repository's own `workspaces` folder, and a test's plane in a
    // temporary folder are written as ever.
    let tmp = std::env::temp_dir().display().to_string();
    for free in [
        format!("{p}/workspaces/alpha/web"),
        format!("{p}/workspaces/alpha/web/src/workspaces"),
        format!("{p}/workspaces/alpha/web/src/workspaces/rename.rs"),
        "/Users/dev/repo/app/src-tauri/src/workspaces".to_owned(),
        format!("{tmp}/x/workspaces/alpha"),
        format!("{p}/aside"),
    ] {
        assert!(!matched(&free), "{free} is held");
    }
    // No rule holds a `workspaces` folder by its name alone.
    for profile in [&floor, &full] {
        assert!(
            !profile.contains(
                &seatbelt::string("^/(.*/)?[wW][oO][rR][kK][sS][pP][aA][cC][eE][sS](/[^/]+)?$")
                    .expect("a string")
            ),
            "a folder called workspaces anywhere is held"
        );
    }
}

/// #2019: a wrapped chat at the floor serves on its own socket, and reaches its door, as at the
/// full level: the rules that let it are written after the floor's denials, which hold the
/// folder the sockets are in and every port of this machine.
#[test]
fn a_wrapped_chat_at_the_floor_serves_on_its_own_socket_and_no_other() {
    let (_dir, root) = project();
    let linux = Machine {
        os: Os::Linux,
        ..machine_with(Path::new("/opt/none"))
    };
    let port = 5173;
    let mut chat = grant::Grants::default();
    chat.add(&grant::What::Listen(port));
    let compiled = Compiled::floor(&root, &linux, &chat);
    let folder = super::door::root_in(None).join("0123456789abcdef");
    let socket = localport::serve_socket(&folder, port);
    let tmp = root.join(".tmp-chat");
    let ports = [port];
    let served = Some((folder.as_path(), ports.as_slice()));
    for harness in [Harness::Codex, Harness::Opencode] {
        let compile = compiler(harness).expect("a compiler");
        let profile = match compile(&compiled).expect("compiled") {
            Form::Codex(wrap) => {
                codex::profile_serving(&wrap, &root, &tmp, &[4040], None, served, None)
            }
            Form::Opencode(wrap) => {
                opencode::profile_serving(&wrap, &root, &tmp, &[4040], None, served, None)
            }
            Form::ClaudeCode(_) | Form::ClaudeWrapped(_) => unreachable!(),
        }
        .expect("a profile");
        assert!(
            profile.contains(&localport::seatbelt_rule(port)),
            "{harness:?}: no way to its door"
        );
        let read = purlis_linux_sandbox::profile::Profile::parse(&profile).expect("read whole");
        assert!(read.serves_at(&socket), "{harness:?}");
        assert!(
            !read.serves_at(Path::new("/run/user/1000/bus")),
            "{harness:?}"
        );
    }
}

/// The same machine as [`machine_with`], on `os`, with its home at `home`.
fn machine_on(os: Os, home: &Path) -> Machine {
    Machine {
        env: crate::secrets::Env::of(&[("PATH", "/opt/none")]),
        home: Some(home.to_path_buf()),
        os,
    }
}

/// On Linux every sandboxed Claude Code chat runs inside purlis's wrap, with Claude Code's own
/// sandbox off (ADR 0067 as amended 2026-11-10).
#[test]
fn a_claude_code_chat_at_the_floor_on_linux_runs_in_purlis_s_wrap_with_its_own_sandbox_off() {
    let (_dir, root) = project();
    let on_linux = floor_of(decided(
        Harness::ClaudeCode,
        &root,
        &machine_on(Os::Linux, Path::new("/nonexistent-home/op")),
    ));
    let Form::ClaudeWrapped(wrap) = on_linux.form() else {
        panic!("inside purlis's wrap: {:?}", on_linux.form());
    };
    assert!(wrap.settings().is_off(), "its own sandbox is off");
}

/// What a forge program or kubectl loads when the person runs it is a later-code name, read as
/// usual.
#[test]
fn a_forge_programs_and_kubectls_settings_are_held_from_writing() {
    for held in [
        ".config/gh",
        ".config/glab-cli",
        ".local/share/gh",
        ".kube/kuberc",
        ".local/share/fish/vendor_conf.d",
        ".local/share/fish/vendor_functions.d",
        ".local/share/nvim/site/plugin",
        ".local/share/nvim/site/ftplugin",
        ".local/share/nvim/site/pack",
        ".local/share/bash-completion/completions",
        ".local/share/dbus-1/services",
        ".claude/rules",
    ] {
        assert!(
            PLANTED
                .iter()
                .any(|planted| planted.path == held && planted.reach == Reach::AndBelow),
            "{held} is not held"
        );
        assert!(crate::sandboxblock::is_planted(std::path::Path::new(
            &format!("{held}/some/file")
        )));
    }
}

/// Every name a person may lift is one the floor holds, whole.
#[test]
fn every_name_that_may_be_lifted_is_held() {
    for name in crate::sandbox::MAY_LIFT {
        assert!(
            PLANTED
                .iter()
                .any(|planted| planted.path == name && planted.reach == Reach::AndBelow),
            "{name}"
        );
        // Never below what no Allow reaches.
        for never in [
            ".gitconfig",
            ".config/git",
            ".ssh",
            ".zshrc",
            "Library/LaunchAgents",
        ] {
            assert!(!name.starts_with(never), "{name}");
        }
    }
}

/// A Claude Code chat's globs can't stop at one path: the name it was allowed goes whole, in its
/// sandbox and for its Edit tool, at every depth and in the home, and its neighbours stay held.
#[test]
fn a_name_lifted_for_a_claude_code_chat_goes_whole_and_alone() {
    let (_dir, root) = project();
    let home = root.join("home");
    std::fs::create_dir_all(&home).expect("a home");
    let machine = homed(&home, &[]);
    let mut chat = grant::Grants::default();
    chat.add(&grant::What::Write(home.join(".config/gh")));
    let compiled = Compiled::floor(&root, &machine, &chat);
    assert_eq!(compiled.widened.lifted, vec![home.join(".config/gh")]);
    let compile = compiler(Harness::ClaudeCode).expect("a compiler");
    let Form::ClaudeCode(settings) = compile(&compiled).expect("compiled") else {
        unreachable!();
    };
    for rules in [settings.sandbox.to_string(), settings.deny.join("\n")] {
        // gh's token stays denied inside the lifted folder: a grant lifts no class (Q321).
        let rules = rules.replace(".config/gh/hosts.yml", "");
        let rules = rules.replace(&claude::either_case(".config/gh/hosts.yml"), "");
        let rules = crate::casefold::as_globs(".config/gh/hosts.yml")
            .iter()
            .fold(rules, |rules, spelled| rules.replace(spelled, ""));
        assert!(!rules.contains(".config/gh"), "{rules}");
        assert!(
            !rules.contains(&claude::either_case(".config/gh")),
            "{rules}"
        );
        for held in [".config/glab-cli", ".local/share/gh", ".claude/rules"] {
            assert!(rules.contains(held), "{held}: {rules}");
        }
    }
    // Nothing was lifted for another chat, whatever a compile of its own holds.
    let other = Compiled::floor(&root, &machine, &grant::Grants::default());
    let Form::ClaudeCode(settings) = compile(&other).expect("compiled") else {
        unreachable!();
    };
    assert!(settings.sandbox.to_string().contains(".config/gh"));
}

/// A machine whose home is `home`, with `env` beside an empty `PATH`.
fn homed(home: &Path, env: &[(&str, &str)]) -> Machine {
    Machine {
        env: crate::secrets::Env::of(env),
        home: Some(home.to_path_buf()),
        os: Os::MacOs,
    }
}

#[test]
fn the_floor_lists_the_homes_shared_folders_each_before_what_is_in_it() {
    let home = Path::new("/nonexistent-home/op");
    assert_eq!(
        usual_home_folders(Level::Floor, &homed(home, &[])),
        [
            home.join(".local"),
            home.join(".local/share"),
            home.join(".config"),
            // And those above each name a person may lift, which the floor pins.
            home.join(".kube"),
            home.join(".local/share/fish"),
            home.join(".local/share/nvim"),
            home.join(".local/share/nvim/site"),
            home.join(".local/share/bash-completion"),
            home.join(".local/share/dbus-1"),
        ]
    );
    assert_eq!(
        usual_home_folders(Level::Full, &homed(home, &[])),
        Vec::<PathBuf>::new(),
        "the full sandbox keeps a chat out of the home anyway"
    );
}

#[test]
fn an_xdg_folder_is_listed_only_where_it_is_in_the_home() {
    let home = Path::new("/nonexistent-home/op");
    let moved = homed(
        home,
        &[
            ("XDG_DATA_HOME", "/nonexistent-home/op/my/data"),
            ("XDG_CONFIG_HOME", "/elsewhere/config"),
        ],
    );
    assert_eq!(
        usual_home_folders(Level::Floor, &moved),
        [
            home.join(".local"),
            home.join(".local/share"),
            home.join(".config"),
            home.join("my"),
            home.join("my/data"),
            home.join(".kube"),
            home.join(".local/share/fish"),
            home.join(".local/share/nvim"),
            home.join(".local/share/nvim/site"),
            home.join(".local/share/bash-completion"),
            home.join(".local/share/dbus-1"),
        ]
    );
}

#[cfg(unix)]
#[test]
fn folders_are_made_private_and_what_is_there_is_left_as_it_is() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = tempfile::tempdir().expect("a folder");
    let home = dir.path().canonicalize().expect("a real folder");
    std::fs::create_dir(home.join(".config")).expect("a folder there already");
    std::fs::set_permissions(home.join(".config"), std::fs::Permissions::from_mode(0o755))
        .expect("its mode");
    std::fs::write(home.join(".local"), "a file holds the name").expect("a file");
    let folders = usual_home_folders(Level::Floor, &homed(&home, &[]));
    make_folders(&folders);
    let mode = |at: &Path| std::fs::metadata(at).expect("there").permissions().mode() & 0o777;
    assert_eq!(mode(&home.join(".config")), 0o755, "left as it was");
    assert_eq!(
        std::fs::read_to_string(home.join(".local")).expect("still a file"),
        "a file holds the name"
    );

    std::fs::remove_file(home.join(".local")).expect("the file taken away");
    make_folders(&folders);
    assert!(home.join(".local/share").is_dir());
    assert_eq!(mode(&home.join(".local")), 0o700);
    assert_eq!(mode(&home.join(".local/share")), 0o700);

    let gone = home.join("no-such-home");
    make_folders(&usual_home_folders(Level::Floor, &homed(&gone, &[])));
    assert!(!gone.exists(), "a home that is not there is not made");
}

#[test]
fn a_chat_starting_at_the_floor_finds_the_homes_shared_folders_made() {
    let (_project, root) = project();
    let dir = tempfile::tempdir().expect("a home");
    let home = dir.path().canonicalize().expect("a real folder");
    let machine = homed(&home, &[("PATH", "/opt/none")]);
    let applied = floor_of(decided(Harness::Codex, &root, &machine));
    assert!(!home.join(".local").exists(), "deciding makes nothing");
    // Whether the line is then given depends on the chat's proxy, which no test starts.
    let _ = applied.line(
        Words {
            program: "codex".to_owned(),
            command: Vec::new(),
            armed: Vec::new(),
            charters: Vec::new(),
        },
        &At::default(),
    );
    assert!(home.join(".local/share").is_dir());
    assert!(home.join(".config").is_dir());
}

#[test]
fn an_xdg_folder_that_climbs_out_of_the_home_is_not_listed() {
    let home = Path::new("/nonexistent-home/op");
    let climbing = homed(
        home,
        &[("XDG_DATA_HOME", "/nonexistent-home/op/../other/data")],
    );
    assert_eq!(
        usual_home_folders(Level::Floor, &climbing),
        [
            home.join(".local"),
            home.join(".local/share"),
            home.join(".config"),
            home.join(".kube"),
            home.join(".local/share/fish"),
            home.join(".local/share/nvim"),
            home.join(".local/share/nvim/site"),
            home.join(".local/share/bash-completion"),
            home.join(".local/share/dbus-1"),
        ]
    );
}

#[cfg(unix)]
#[test]
fn nothing_is_made_through_a_link_at_a_shared_folders_name() {
    let dir = tempfile::tempdir().expect("a home");
    let home = dir.path().canonicalize().expect("a real folder");
    let elsewhere = home.join("elsewhere");
    std::fs::create_dir(&elsewhere).expect("a folder");
    std::os::unix::fs::symlink(&elsewhere, home.join(".local")).expect("a link");
    make_folders(&usual_home_folders(Level::Floor, &homed(&home, &[])));
    assert!(!elsewhere.join("share").exists(), "made through the link");
    assert!(home.join(".config").is_dir(), "the others are still made");
}

/// A link above a held path is held by its own name: replaced by one pointing elsewhere, the path
/// would no longer lead to what is denied.
#[cfg(unix)]
#[test]
fn a_link_on_the_way_to_a_held_path_is_held_by_its_own_name() {
    let dir = tempfile::tempdir().expect("a home");
    let home = dir.path().canonicalize().expect("a real folder");
    std::fs::create_dir_all(home.join("real/inner")).expect("a folder");
    std::fs::create_dir(home.join("second")).expect("a folder");
    std::os::unix::fs::symlink(home.join("real"), home.join("second/hop")).expect("a link");
    std::os::unix::fs::symlink(home.join("second/hop"), home.join(".local")).expect("a link");
    let held = home.join(".local/inner/auth.json");
    let denied = [crate::sandbox::Denial {
        class: Class::Integrity,
        path: held.clone(),
        access: Access::Write,
        named: None,
        reach: Reach::AndBelow,
        any_case: false,
    }];
    let profile = seatbelt::floor_profile(&denied, &[], &seatbelt::Own::default(), &[], None)
        .expect("a profile");
    // The folder holding a link too: moved whole, another of that name could take its place.
    for link in [
        home.join(".local"),
        home.join("second/hop"),
        home.join("second"),
    ] {
        assert!(
            profile.contains(&format!("(literal \"{}\")", link.display())),
            "{} is not held: {profile}",
            link.display()
        );
    }
    // What goes through the link is still the chat's to write.
    assert!(!profile.contains(&format!("(subpath \"{}\")", home.join(".local").display())));
}

/// The same, applied for real.
#[cfg(target_os = "macos")]
#[test]
fn a_link_on_the_way_to_a_held_path_cannot_be_moved_away_at_the_floor() {
    let dir = tempfile::tempdir().expect("a home");
    let home = dir.path().canonicalize().expect("a real folder");
    std::fs::create_dir_all(home.join("real/inner")).expect("a folder");
    std::fs::create_dir(home.join("second")).expect("a folder");
    std::os::unix::fs::symlink(home.join("real"), home.join("second/hop")).expect("a link");
    let denied = [crate::sandbox::Denial {
        class: Class::Integrity,
        path: home.join("second/hop/inner/auth.json"),
        access: Access::Write,
        named: None,
        reach: Reach::AndBelow,
        any_case: false,
    }];
    let profile = seatbelt::floor_profile(&denied, &[], &seatbelt::Own::default(), &[], None)
        .expect("a profile");
    let script = format!(
        "/bin/mv '{from}/hop' '{from}/x'; a=$?; /bin/mv '{from}' '{to}'; b=$?; \
         echo through > '{from}/hop/through'; c=$?; [ $a -ne 0 ] && [ $b -ne 0 ] && [ $c -eq 0 ]",
        from = home.join("second").display(),
        to = home.join("moved").display(),
    );
    let ran = crate::forklock::output(
        std::process::Command::new("/usr/bin/sandbox-exec")
            .args(["-p", &profile, "/bin/sh", "-c", &script]),
    )
    .expect("sandbox-exec runs");
    assert!(
        ran.status.success(),
        "the link and its folder stay, and what goes through it is written: {}",
        String::from_utf8_lossy(&ran.stderr)
    );
    assert!(home.join("real/through").exists());
}

/// The floor's profile with `proxy_ports` served and what `widened` gives.
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn floor_with(proxy_ports: &[u16], widened: &crate::sandbox::Widened) -> String {
    let mut own = seatbelt::Own::default();
    seatbelt::widen(&mut own, widened).expect("widened");
    seatbelt::floor_profile(&[], &[], &own, proxy_ports, None).expect("a profile")
}

/// What `nc` says of a connection to `ip` on `port` under `profile`: whether it was made, and
/// its words where it was not.
#[cfg(target_os = "macos")]
fn dialled(profile: &str, ip: &str, port: u16) -> (bool, String) {
    let ran = crate::forklock::output(std::process::Command::new("/usr/bin/sandbox-exec").args([
        "-p",
        profile,
        "/usr/bin/nc",
        "-v",
        "-z",
        "-G",
        "5",
        ip,
        &port.to_string(),
    ]))
    .expect("sandbox-exec runs");
    (
        ran.status.success(),
        String::from_utf8_lossy(&ran.stderr).into_owned(),
    )
}

/// Applied for real: at the floor a chat reaches this Mac only on a port it was given, as its
/// proxy's, as one a person allowed, or with the project's `ports` off.
#[cfg(target_os = "macos")]
#[test]
fn the_floor_reaches_this_machine_only_on_a_given_port() {
    use crate::sandbox::Widened;
    let listener = std::net::TcpListener::bind("[::]:0").expect("a service");
    let port = listener.local_addr().expect("its address").port();
    let also = "::ffff:127.0.0.1";
    let held = floor_with(&[], &Widened::default());
    for ip in ["127.0.0.1", "::1", "0.0.0.0", also] {
        let (made, said) = dialled("(version 1)(allow default)", ip, port);
        assert!(made, "{ip} answers: {said}");
        assert!(!dialled(&held, ip, port).0, "{ip}");
    }
    let allowed = Widened {
        ports: vec![port],
        ..Widened::default()
    };
    let ports_off = Widened {
        every_local: Some(Vec::new()),
        ..Widened::default()
    };
    for (how, given) in [
        ("the proxy's port", floor_with(&[port], &Widened::default())),
        ("a port allowed", floor_with(&[], &allowed)),
        ("ports off", floor_with(&[], &ports_off)),
    ] {
        for ip in ["127.0.0.1", "::1"] {
            let (made, said) = dialled(&given, ip, port);
            assert!(made, "{ip} with {how}: {said}");
        }
        assert!(!dialled(&given, also, port).0, "{how}");
    }
}

/// At the floor on macOS another machine's IPv6 address is refused by the sandbox, whatever ports
/// the chat is given. The address is the documentation range's, which no machine has.
#[cfg(target_os = "macos")]
#[test]
fn the_floor_holds_direct_ipv6_whatever_ports_are_given() {
    use crate::sandbox::Widened;
    const REFUSED: &str = "Operation not permitted";
    let allowed = Widened {
        ports: vec![443],
        ..Widened::default()
    };
    let ports_off = Widened {
        every_local: Some(Vec::new()),
        ..Widened::default()
    };
    for (how, profile) in [
        ("no port", floor_with(&[], &Widened::default())),
        ("the proxy's port", floor_with(&[443], &Widened::default())),
        ("a port allowed", floor_with(&[], &allowed)),
        ("ports off", floor_with(&[], &ports_off)),
    ] {
        let (made, said) = dialled(&profile, "2001:db8::1", 443);
        assert!(!made && said.contains(REFUSED), "{how}: {said}");
    }
}

/// On Linux the supervisor judges each address itself, so the floor connects to another machine
/// over IPv6 as over IPv4.
#[cfg(target_os = "linux")]
#[test]
fn the_floor_on_linux_connects_to_another_machine_over_ipv6() {
    use purlis_linux_sandbox::profile::{Op, Profile, Remote};
    let profile = floor_with(&[4040], &crate::sandbox::Widened::default());
    let read = Profile::parse(&profile).expect("read whole");
    for (ip, port, here, reached) in [
        ("2001:db8::1", 443, false, true),
        ("192.0.2.1", 443, false, true),
        ("::1", 4040, true, true),
        ("::1", 4041, true, false),
    ] {
        let ip = ip.parse().expect("an address");
        assert_eq!(
            read.allows(&Op::Connect(Remote::Ip { ip, port, here })),
            reached,
            "{ip} {port}"
        );
    }
}

/// Claude Code pins every folder above a held path, so the floor makes the home's folders above
/// each name a person may lift before the chat starts: a tool's first run, and a lift, write
/// below them, only where none is there, and never through a link.
#[test]
fn the_folders_above_what_may_be_lifted_are_made_before_a_floor_chat() {
    let (_dir, root) = project();
    let home = root.join("home");
    std::fs::create_dir_all(home.join(".config")).expect("a home");
    let machine = homed(&home, &[]);
    let compile = compiler(Harness::ClaudeCode).expect("a compiler");
    let compiled = Compiled::floor(&root, &machine, &grant::Grants::default());
    let Form::ClaudeCode(settings) = compile(&compiled).expect("compiled") else {
        unreachable!();
    };
    for folder in [
        ".kube",
        ".local/share/nvim/site",
        ".local/share/fish",
        ".config",
    ] {
        assert!(
            settings.made_folders.contains(&home.join(folder)),
            "{folder}: {:?}",
            settings.made_folders
        );
    }
    assert!(!settings.made_folders.contains(&home.join(".config/gh")));
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(root.join("elsewhere"), home.join(".kube")).expect("a link");
        std::fs::create_dir(root.join("linked")).expect("a folder");
        std::fs::create_dir_all(home.join(".local/share")).expect("a folder");
        let completion = home.join(".local/share/bash-completion");
        std::os::unix::fs::symlink(root.join("linked"), completion).expect("a link");
    }
    settings.make_empty();
    assert!(home.join(".local/share/nvim/site").is_dir());
    assert!(!home.join(".local/share/nvim/site/plugin").exists());
    #[cfg(unix)]
    assert!(
        std::fs::read_dir(root.join("linked"))
            .expect("there")
            .next()
            .is_none(),
        "made through a link"
    );
    assert!(!home.join(".config/gh").exists());
    #[cfg(unix)]
    assert!(!root.join("elsewhere").exists(), "the link was followed");
}

/// Where the person's environment moves gh's and glab's settings, extensions and sign-ins
/// (`GH_CONFIG_DIR`, `GLAB_CONFIG_DIR`, `XDG_CONFIG_HOME`, `XDG_DATA_HOME`), no chat writes
/// them, on any machine: their next run loads what is there, as it does from `~/.config/gh`.
/// What is beside them stays the chat's, and a variable that names no absolute folder names
/// nothing.
#[test]
fn a_forge_programs_folders_moved_by_a_variable_are_never_written_by_a_chat() {
    use super::tests::writes;
    let (_dir, root) = project();
    let bin = tempfile::tempdir().expect("a bin");
    let home_dir = tempfile::tempdir().expect("a home");
    let elsewhere_dir = tempfile::tempdir().expect("a folder outside the home");
    let home = real(home_dir.path());
    let elsewhere = real(elsewhere_dir.path());
    let config = elsewhere.join("cfg");
    let data = elsewhere.join("data");
    let gh = elsewhere.join("gh-own");
    let glab = elsewhere.join("glab-own");
    let said = |path: &Path| path.display().to_string();
    let (path, config_said, data_said, gh_said, glab_said) = (
        said(bin.path()),
        said(&config),
        said(&data),
        said(&gh),
        said(&glab),
    );
    let machine = Machine {
        env: crate::secrets::Env::of(&[
            ("PATH", path.as_str()),
            ("XDG_CONFIG_HOME", config_said.as_str()),
            ("XDG_DATA_HOME", data_said.as_str()),
            ("GH_CONFIG_DIR", gh_said.as_str()),
            ("GLAB_CONFIG_DIR", glab_said.as_str()),
        ]),
        home: Some(home.clone()),
        os: Os::MacOs,
    };
    for harness in [Harness::Codex, Harness::Opencode] {
        let profile = wrapped_floor(harness, &root, &machine, &[4040, 4041], None);
        for not in [
            config.join("gh/config.yml"),
            config.join("glab-cli/config.yml"),
            data.join("gh/extensions/gh-x/gh-x"),
            gh.join("hosts.yml"),
            glab.join("aliases.yml"),
        ] {
            assert!(
                !writes(&profile, &not),
                "{harness:?}: {} is writable",
                not.display()
            );
        }
        for still in [
            config.join("other/x"),
            data.join("other/x"),
            elsewhere.join("x"),
        ] {
            assert!(
                writes(&profile, &still),
                "{harness:?}: {} is not writable",
                still.display()
            );
        }
    }
    // On Linux, whose disks do not fold case, each is held as it is spelled.
    let linux = Machine {
        os: Os::Linux,
        ..machine.clone()
    };
    let held: Vec<Denial> = Denied::of(&root, &linux)
        .paths
        .into_iter()
        .filter(|denial| denial.path.starts_with(&elsewhere))
        .collect();
    for one in [
        config.join("gh"),
        config.join("glab-cli"),
        data.join("gh"),
        gh.clone(),
        glab.clone(),
    ] {
        let denial = held
            .iter()
            .find(|denial| denial.path == one)
            .unwrap_or_else(|| panic!("{} in {held:?}", one.display()));
        assert_eq!(denial.class, Class::LaterCode, "{denial:?}");
        assert_eq!(denial.access, Access::Write, "{denial:?}");
        assert_eq!(denial.reach, Reach::AndBelow, "{denial:?}");
        assert!(!denial.any_case, "{denial:?}");
    }
    let home_said = said(&home);
    let root_said = said(&root);
    let relative = Machine {
        env: crate::secrets::Env::of(&[
            ("GH_CONFIG_DIR", "gh-own"),
            ("GLAB_CONFIG_DIR", ""),
            ("XDG_DATA_HOME", "rel"),
        ]),
        home: Some(home.clone()),
        os: Os::Linux,
    };
    assert!(
        Denied::of(&root, &relative)
            .paths
            .iter()
            .all(|denial| denial.path != Path::new("gh-own") && !denial.path.as_os_str().is_empty()),
        "a variable that names no absolute folder names nothing"
    );
    // One that names the home, or the project, never takes the chat's own work from it.
    let wide = Machine {
        env: crate::secrets::Env::of(&[
            ("GH_CONFIG_DIR", home_said.as_str()),
            ("GLAB_CONFIG_DIR", root_said.as_str()),
            ("XDG_CONFIG_HOME", "/"),
        ]),
        home: Some(home.clone()),
        os: Os::Linux,
    };
    let wide_held: Vec<PathBuf> = Denied::of(&root, &wide)
        .paths
        .into_iter()
        .filter(|denial| denial.class == Class::LaterCode)
        .map(|denial| denial.path)
        .collect();
    for never in [home.clone(), root.clone()] {
        assert!(
            !wide_held.contains(&never),
            "{} in {wide_held:?}",
            never.display()
        );
    }
}

/// A held name of more than one part in the home (`.local/share/dbus-1/services`, `.kube/kuberc`)
/// is never passed by moving a folder holding it into place: at the floor of a harness purlis
/// wraps, every folder above it in the home is pinned as an entry, whether or not a person lifted
/// the name for the chat, and those folders a tool writes below are made before the chat starts.
#[test]
fn the_folders_above_a_held_name_in_the_home_are_pinned_at_a_wrapped_floor_lifted_or_not() {
    let (_dir, root) = project();
    let home = root.join("home");
    std::fs::create_dir_all(&home).expect("a home");
    let machine = homed(&home, &[]);
    let pinned = |profile: &str, folder: &str| {
        profile.contains(&format!(
            "(deny file-write* (literal {}))",
            seatbelt::quote(&home.join(folder)).expect("quoted")
        ))
    };
    let mut lifted = grant::Grants::default();
    lifted.add(&grant::What::Write(home.join(".kube/kuberc")));
    for grants in [grant::Grants::default(), lifted] {
        let compiled = Compiled::floor(&root, &machine, &grants);
        for harness in [Harness::Codex, Harness::Opencode] {
            let profile = wrapped_floor_of(harness, &compiled, &[4040]);
            for folder in [
                ".kube",
                ".local/share/dbus-1",
                ".local/share/bash-completion",
                ".local/share/nvim/site",
                ".local/share/fish",
            ] {
                assert!(
                    pinned(&profile, folder),
                    "{harness:?} {:?}: {folder} not pinned",
                    compiled.widened.lifted
                );
            }
        }
    }
    for folder in [".kube", ".local/share/dbus-1", ".local/share/nvim/site"] {
        assert!(
            usual_home_folders(Level::Floor, &machine).contains(&home.join(folder)),
            "{folder} not made"
        );
    }
}

/// A name lifted for a Claude Code chat takes its entry out of the rules, and with it what pinned
/// the folder above it where no other held name is below that folder (`.kube`,
/// `.local/share/dbus-1`): an entry beside the name keeps that folder pinned while the chat
/// writes the name, so it is never swapped for a link that a later chat writes through.
#[test]
fn the_folder_above_a_name_lifted_for_a_claude_code_chat_stays_pinned() {
    let (_dir, root) = project();
    let home = root.join("home");
    std::fs::create_dir_all(&home).expect("a home");
    let machine = homed(&home, &[]);
    let compile = compiler(Harness::ClaudeCode).expect("a compiler");
    for (name, above) in [
        (".kube/kuberc", ".kube"),
        (".local/share/dbus-1/services", ".local/share/dbus-1"),
        (
            ".local/share/bash-completion/completions",
            ".local/share/bash-completion",
        ),
    ] {
        let mut chat = grant::Grants::default();
        chat.add(&grant::What::Write(home.join(name)));
        let compiled = Compiled::floor(&root, &machine, &chat);
        assert_eq!(compiled.widened.lifted, vec![home.join(name)], "{name}");
        let Form::ClaudeCode(settings) = compile(&compiled).expect("compiled") else {
            unreachable!();
        };
        let pin = home.join(above).join(PIN).display().to_string();
        let rules = settings.sandbox.to_string();
        assert!(rules.contains(&pin), "{name}: {rules}");
        assert!(
            !rules.contains(&home.join(name).display().to_string()),
            "{name}"
        );
    }
}

/// Where `$XDG_CONFIG_HOME` or `$XDG_DATA_HOME` moves `~/.config` or `~/.local/share`, every
/// later-code name the floor holds there is held where it moved: fish, Neovim, git and the rest
/// load from there. What else is in those folders stays the chat's.
#[test]
fn later_code_names_moved_by_xdg_folders_are_held_where_they_moved() {
    use super::tests::writes;
    let (_dir, root) = project();
    let home_dir = tempfile::tempdir().expect("a home");
    let elsewhere_dir = tempfile::tempdir().expect("a folder outside the home");
    let home = real(home_dir.path());
    let elsewhere = real(elsewhere_dir.path());
    let config = elsewhere.join("cfg");
    let data = elsewhere.join("data");
    let (config_said, data_said) = (config.display().to_string(), data.display().to_string());
    let machine = homed(
        &home,
        &[
            ("XDG_CONFIG_HOME", config_said.as_str()),
            ("XDG_DATA_HOME", data_said.as_str()),
        ],
    );
    for harness in [Harness::Codex, Harness::Opencode] {
        let profile = wrapped_floor(harness, &root, &machine, &[4040], None);
        for not in [
            data.join("fish/vendor_conf.d/x.fish"),
            data.join("nvim/site/plugin/x.lua"),
            data.join("dbus-1/services/x.service"),
            data.join("applications/x.desktop"),
            config.join("git/config"),
            config.join("fish/config.fish"),
            config.join("autostart/x.desktop"),
        ] {
            assert!(
                !writes(&profile, &not),
                "{harness:?}: {} is writable",
                not.display()
            );
        }
        for still in [data.join("other/x"), config.join("other/x")] {
            assert!(
                writes(&profile, &still),
                "{harness:?}: {} is not writable",
                still.display()
            );
        }
    }
}

/// **The floor's refusal of programs holds under every `[policy]`** (the review of #6992, B1): a
/// program launchd, Launch Services or cron runs is outside the wrap, where a chat could read the
/// vaults and write the project's settings, so the floor refuses `launchctl`, `osascript`,
/// `open`, cron and Apple Events whatever the template and the `processes` family say, a
/// pressed `open` included.
#[test]
fn the_floors_refusal_of_programs_holds_under_every_policy() {
    let _home = super::local::OwnConfigHome::new();
    let bin = tempfile::tempdir().expect("a bin");
    let machine = machine_with(bin.path());
    for policy in [
        "[policy]\ntemplate = \"strict\"\n",
        "",
        "[policy]\ntemplate = \"watch\"\nprocesses = \"off\"\n",
        "[policy]\ntemplate = \"open\"\n",
    ] {
        let (_dir, root) = project();
        std::fs::write(root.join("charter.toml"), format!("schema = 1\n{policy}"))
            .expect("charter.toml");
        crate::enforcement::at_start(&root);
        crate::enforcement::press(&root, &crate::enforcement::digest_of(&root)).expect("pressed");
        for harness in [Harness::Codex, Harness::Opencode] {
            let profile = wrapped_floor(harness, &root, &machine, &[4040], None);
            assert!(
                profile.contains("(literal \"/usr/bin/osascript\")"),
                "{policy:?} {harness:?}"
            );
            assert!(profile.contains("(deny lsopen)"), "{policy:?} {harness:?}");
            assert!(
                profile.contains("(deny job-creation)"),
                "{policy:?} {harness:?}"
            );
        }
    }
}

/// **The floor's and the full sandbox's socket and localhost holds follow `ports`, off or enforce
/// alone** (the Q308 follow-up, item 5; ruling Q328; the review of #7105): kept under `watch`,
/// `hold` and `team` and wherever `ports` logs (the kernel tells nothing of a connection it let
/// through), and lifted only where the person pressed a project's `ports = "off"`, after the
/// holds so it wins. purlis's own ports and sockets are held again after the lift, and the
/// chat's own hook socket given back after those. Claude Code's `allowAllUnixSockets` and
/// `allowLocalBinding` stay `false` under every policy: either would open purlis's own sockets
/// or listeners too, which nothing after them can hold back.
#[test]
fn the_socket_and_localhost_holds_lift_only_for_a_pressed_ports_off_and_purlis_own_stay_held() {
    let _home = super::local::OwnConfigHome::new();
    // One of purlis's own listeners in this process, as a proxy's is.
    let _listener = super::localport::bind_loopback().expect("an own port");
    let own_ports = super::localport::own_now();
    assert!(!own_ports.is_empty());
    let bin = tempfile::tempdir().expect("a bin");
    let machine = machine_with(bin.path());
    let unix = super::seatbelt::EVERY_LOCAL
        .lines()
        .next()
        .expect("its unix rule");
    let localhost = super::seatbelt::EVERY_LOCAL
        .lines()
        .nth(1)
        .expect("its localhost rule");
    // In order, wherever the lift is written: the holds, the lift, purlis's own held again, and
    // the chat's own hook socket given back.
    let in_order = |profile: &str, hook: &Path, what: &str| {
        let at = |rule: &str| {
            profile
                .rfind(rule)
                .unwrap_or_else(|| panic!("{rule} missing in {what}"))
        };
        if profile.contains(super::seatbelt::FLOOR_HELD) {
            assert!(at(unix) > at(super::seatbelt::FLOOR_HELD), "{what}");
        }
        for rule in super::seatbelt::every_local_held() {
            assert!(at(&rule) > at(unix), "{rule} before the lift in {what}");
            assert!(
                at(&format!(
                    "(allow network-outbound (remote unix-socket (path-literal {})))",
                    super::seatbelt::quote(hook).expect("quoted")
                )) > at(&rule),
                "the hook socket given back before {rule} in {what}"
            );
        }
        for port in &own_ports {
            assert!(
                at(&format!(
                    "(deny network-outbound (remote ip \"localhost:{port}\"))"
                )) > at(localhost),
                "own port {port} before the lift in {what}"
            );
        }
    };
    for (policy, press, lifted) in [
        ("", true, false),
        ("[policy]\ntemplate = \"team\"\n", true, false),
        ("[policy]\nports = \"log\"\n", true, false),
        ("[policy]\nports = \"off\"\n", false, false),
        ("[policy]\nports = \"off\"\n", true, true),
    ] {
        for full in [false, true] {
            let (_dir, root) = project();
            let sandbox = if full {
                "[sandbox]\nmode = \"on\"\n"
            } else {
                ""
            };
            std::fs::write(
                root.join("charter.toml"),
                format!("schema = 1\n{sandbox}{policy}"),
            )
            .expect("charter.toml");
            crate::enforcement::at_start(&root);
            if press {
                crate::enforcement::press(&root, &crate::enforcement::digest_of(&root))
                    .expect("pressed");
            }
            let hook = root.join(".purlis/app/hooks.sock");
            let what = format!("{policy:?} pressed {press}, full {full}");
            for harness in [Harness::Codex, Harness::Opencode] {
                let profile = if full {
                    let applied = match decided(harness, &root, &machine) {
                        Some(Decided::Sandboxed(applied)) => applied,
                        other => panic!("not sandboxed: {other:?}"),
                    };
                    match applied.form() {
                        Form::Codex(wrap) => {
                            codex::profile(wrap, &root, Path::new("/tmp"), &[4040], Some(&hook))
                        }
                        Form::Opencode(wrap) => {
                            opencode::profile(wrap, &root, Path::new("/tmp"), &[4040], Some(&hook))
                        }
                        other => panic!("not a wrap: {other:?}"),
                    }
                    .expect("a profile")
                } else {
                    let profile = wrapped_floor(harness, &root, &machine, &[4040], Some(&hook));
                    // The floor's holds are always written.
                    assert!(profile.contains(super::seatbelt::FLOOR_HELD), "{what}");
                    assert!(profile.contains("(deny job-creation)"), "{what}");
                    profile
                };
                assert_eq!(profile.contains(unix), lifted, "{what} {harness:?}");
                if lifted {
                    in_order(&profile, &hook, &format!("{what} {harness:?}"));
                }
            }
            if !full {
                let settings =
                    settings_of(&floor_of(decided(Harness::ClaudeCode, &root, &machine)));
                let network = &settings.sandbox["network"];
                assert_eq!(network["allowAllUnixSockets"], false, "{what}");
                assert_eq!(network["allowLocalBinding"], false, "{what}");
            }
        }
    }
}

/// **Under a pressed `ports = "off"`, a chat reaches another program's socket and none of
/// purlis's own** (the review of #7105): the floor's profile applied for real, where this machine
/// can apply one. A container engine's socket is reached (ruling Q328); another plane's hook
/// socket, the window's slots socket, the session host's, the crash companion's, the app's
/// single-instance socket and a chat's server socket are not, under their own names or under
/// another a link or a move gives them; its own hook socket is. CI's
/// `studio-confinement-macos` runs it, and fails where it skipped.
#[cfg(target_os = "macos")]
#[test]
fn under_a_pressed_ports_off_a_chat_reaches_another_programs_socket_and_none_of_purlis_own() {
    let can_apply =
        crate::forklock::status(std::process::Command::new(backend::SANDBOX_EXEC).args([
            "-p",
            "(version 1)(allow default)",
            "/usr/bin/true",
        ]))
        .is_ok_and(|status| status.success());
    if !can_apply {
        let _ = writeln!(
            std::io::stderr(),
            "skipped: this process is already sandboxed, so no second profile applies"
        );
        return;
    }
    let _home = super::local::OwnConfigHome::new();
    let (_dir, root) = project();
    std::fs::write(
        root.join("charter.toml"),
        "schema = 1\n[policy]\nports = \"off\"\n",
    )
    .expect("charter.toml");
    crate::enforcement::press(&root, &crate::enforcement::digest_of(&root)).expect("pressed");
    let sockets = tempfile::tempdir().expect("a folder for sockets");
    let at = real(sockets.path());
    for folder in [".purlis/app", "o/.Charter/app", "purlis-serve/ab"] {
        std::fs::create_dir_all(at.join(folder)).expect("a folder");
    }
    let hook = at.join(".purlis/app/hooks.sock");
    let reached = at.join("docker.sock");
    let held = [
        at.join("o/.Charter/app/hooks.sock"),
        at.join("purlisd.sock"),
        at.join("purlis-serve/ab/3000.sock"),
        at.join("Hooks.sock"),
        at.join("slots.sock"),
        at.join("purlis-crash-0123abcd.sock"),
        at.join("dev_purlis_app_si.sock"),
        at.join("dev_purlis_app_e2e_si.sock"),
        at.join("dev_charter_app_si.sock"),
    ];
    let mut listening = Vec::new();
    for socket in held.iter().chain([&hook, &reached]) {
        listening.push(std::os::unix::net::UnixListener::bind(socket).expect("a socket"));
    }
    let bin = tempfile::tempdir().expect("a bin");
    let machine = machine_with(bin.path());
    let profile = wrapped_floor(Harness::Codex, &root, &machine, &[], Some(&hook));
    assert!(profile.contains(super::seatbelt::EVERY_LOCAL.lines().next().expect("a rule")));
    let run = |script: &str| -> String {
        let out = crate::forklock::output(
            std::process::Command::new(backend::SANDBOX_EXEC)
                .args(["-p", &profile, "/bin/sh", "-c", script])
                .current_dir(&root),
        )
        .expect("it runs");
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    };
    let connect = |socket: &Path| {
        format!(
            "/bin/zsh -c 'zmodload zsh/net/socket && zsocket {}' >/dev/null 2>&1 && echo yes || echo no",
            socket.display()
        )
    };
    assert_eq!(run(&connect(&hook)), "yes", "its own hook socket");
    assert_eq!(run(&connect(&reached)), "yes", "another program's socket");
    for socket in &held {
        assert_eq!(run(&connect(socket)), "no", "{}", socket.display());
    }
    // Nor by another name (the fourth review of #7105): a held socket hard linked or moved to a
    // name nothing holds, in a folder the floor leaves writable, is neither.
    for (index, socket) in held.iter().enumerate() {
        for (how, verb) in [("linked", "/bin/ln"), ("moved", "/bin/mv")] {
            let other = at.join(format!("{how}-{index}.sock"));
            let script = format!(
                "{verb} {} {} 2>/dev/null; {}",
                socket.display(),
                other.display(),
                connect(&other)
            );
            assert_eq!(run(&script), "no", "{} {how}", socket.display());
            assert!(
                !other.exists(),
                "{} {how} to {}",
                socket.display(),
                other.display()
            );
        }
        assert!(
            socket.exists(),
            "{} still where purlis made it",
            socket.display()
        );
    }
    // Nor with the folder it is in moved whole.
    let moved = at.join("moved-serve");
    let script = format!(
        "/bin/mv {} {} 2>/dev/null; {}",
        at.join("purlis-serve").display(),
        moved.display(),
        connect(&moved.join("ab/3000.sock"))
    );
    assert_eq!(run(&script), "no", "the server sockets' folder moved");
    assert!(!moved.exists(), "the server sockets' folder moved");
    crate::secrets::test_really_ran("ports-off-holds-purlis-own-sockets");
}

/// **A socket moved while ports are enforced is still held once `ports = "off"` is pressed**
/// (round 5 of #7105): at the plain floor `/tmp` and the app's temp folder are writable, so a
/// chat could `mv` or `ln` a purlis socket to a name nothing held, and the restarted chat under
/// `ports = "off"` would connect to it. The names are held at every floor, whatever `ports`
/// says. Two profiles applied for real: the plain floor first, then the pressed one. Also a
/// pool's `engine-links` folder moved whole, and a connect through a symlinked parent.
#[cfg(target_os = "macos")]
#[test]
fn a_purlis_socket_moved_at_the_plain_floor_is_not_reached_once_ports_off_is_pressed() {
    let can_apply =
        crate::forklock::status(std::process::Command::new(backend::SANDBOX_EXEC).args([
            "-p",
            "(version 1)(allow default)",
            "/usr/bin/true",
        ]))
        .is_ok_and(|status| status.success());
    if !can_apply {
        let _ = writeln!(
            std::io::stderr(),
            "skipped: this process is already sandboxed, so no second profile applies"
        );
        return;
    }
    let _home = super::local::OwnConfigHome::new();
    // The plain floor: ports enforced, the project's policy not pressed to off.
    let (_plain_dir, plain) = project();
    let (_off_dir, off) = project();
    std::fs::write(
        off.join("charter.toml"),
        "schema = 1\n[policy]\nports = \"off\"\n",
    )
    .expect("charter.toml");
    crate::enforcement::press(&off, &crate::enforcement::digest_of(&off)).expect("pressed");
    let sockets = tempfile::tempdir().expect("a folder for sockets");
    let at = real(sockets.path());
    std::fs::create_dir_all(at.join("engine-links")).expect("a folder");
    std::fs::create_dir_all(at.join("real")).expect("a folder");
    let held = [
        at.join("dev_purlis_app_si.sock"),
        at.join("purlis-crash-0123abcd.sock"),
        at.join("hooks.sock"),
        at.join("engine-links/pool.sock"),
    ];
    let listening: Vec<_> = held
        .iter()
        .map(|socket| std::os::unix::net::UnixListener::bind(socket).expect("a socket"))
        .collect();
    let bin = tempfile::tempdir().expect("a bin");
    let machine = machine_with(bin.path());
    let apply = |root: &Path, script: &str| -> String {
        let profile = wrapped_floor(Harness::Codex, root, &machine, &[], None);
        let out = crate::forklock::output(
            std::process::Command::new(backend::SANDBOX_EXEC)
                .args(["-p", &profile, "/bin/sh", "-c", script])
                .current_dir(root),
        )
        .expect("it runs");
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    };
    let connect = |socket: &Path| {
        format!(
            "/bin/zsh -c 'zmodload zsh/net/socket && zsocket {}' >/dev/null 2>&1 && echo yes || echo no",
            socket.display()
        )
    };
    // At the plain floor: each socket moved, and linked, to a name nothing holds.
    for (index, socket) in held.iter().enumerate() {
        for (how, verb) in [("linked", "/bin/ln"), ("moved", "/bin/mv")] {
            let other = at.join(format!("{how}-{index}.sock"));
            apply(
                &plain,
                &format!(
                    "{verb} {} {} 2>/dev/null",
                    socket.display(),
                    other.display()
                ),
            );
            // Then ports = "off", pressed: whatever is at the new name must not be reached.
            assert_eq!(
                apply(&off, &connect(&other)),
                "no",
                "{} {how} at the plain floor, then ports off",
                socket.display()
            );
            assert!(
                !other.exists(),
                "{} {how} to {} at the plain floor",
                socket.display(),
                other.display()
            );
        }
        assert!(socket.exists(), "{} still in place", socket.display());
    }
    // The pool's folder of engine forwards moved whole at the plain floor.
    let moved = at.join("moved-links");
    apply(
        &plain,
        &format!(
            "/bin/mv {} {} 2>/dev/null",
            at.join("engine-links").display(),
            moved.display()
        ),
    );
    assert_eq!(
        apply(&off, &connect(&moved.join("pool.sock"))),
        "no",
        "engine-links moved at the plain floor, then ports off"
    );
    assert!(!moved.exists(), "engine-links moved at the plain floor");
    // A connect through a symlinked parent, made by the chat, is held by the real name.
    let link = at.join("via");
    std::os::unix::fs::symlink(&at, &link).expect("a symlink");
    assert_eq!(
        apply(&off, &connect(&link.join("dev_purlis_app_si.sock"))),
        "no",
        "a symlinked parent"
    );
    // A direct symlink to a held socket, made by the chat at the plain floor, is held by the
    // real name it points at, once ports are off.
    for (index, socket) in held.iter().enumerate() {
        let other = at.join(format!("symlinked-{index}.sock"));
        apply(
            &plain,
            &format!(
                "/bin/ln -s {} {} 2>/dev/null",
                socket.display(),
                other.display()
            ),
        );
        assert_eq!(
            apply(&off, &connect(&other)),
            "no",
            "{} symlinked directly, then ports off",
            socket.display()
        );
    }
    // The full profile, where the chat's own folder is written (the allow block comes first, the
    // names' deny after it): a socket of purlis's made in the chat's own folder is neither moved
    // nor linked there.
    let (_own_dir, own) = project();
    let in_own = real(&own).join("purlisd.sock");
    let _held_in_own = std::os::unix::net::UnixListener::bind(&in_own).expect("a socket");
    let Form::Codex(wrap) = compiler(Harness::Codex).expect("a compiler")(&Compiled {
        level: Level::Full,
        ..Compiled::floor(&own, &machine, &grant::Grants::default())
    })
    .expect("ok") else {
        panic!("not codex");
    };
    let full = codex::profile(&wrap, &own, Path::new("/tmp"), &[], None).expect("a profile");
    assert!(full.contains("(allow file-write*"), "the full profile");
    for (how, verb) in [("linked", "/bin/ln"), ("moved", "/bin/mv")] {
        let other = real(&own).join(format!("{how}.sock"));
        crate::forklock::output(
            std::process::Command::new(backend::SANDBOX_EXEC)
                .args(["-p", &full, "/bin/sh", "-c"])
                .arg(format!(
                    "{verb} {} {} 2>/dev/null",
                    in_own.display(),
                    other.display()
                ))
                .current_dir(&own),
        )
        .expect("it runs");
        assert!(
            !other.exists(),
            "{how} in the chat's own folder, full profile"
        );
    }
    assert!(in_own.exists(), "still where it was in the full profile");
    drop(listening);
    crate::secrets::test_really_ran("a-moved-purlis-socket-stays-held");
}

/// **What `ports = "off"` still holds names the sockets purlis makes, by the names it makes
/// them** (the re-review of #7105): the app's single-instance socket is
/// `/tmp/dev_purlis_app_si.sock`, the identifier's `.` made `_` by Tauri's plugin, never
/// `dev.purlis.app_si.sock`. Read from the rules' own regexes, on every system, where the test
/// above can apply the profile only on a Mac that is not already sandboxed.
#[test]
fn the_sockets_ports_off_still_holds_are_named_as_purlis_makes_them() {
    let mut rules = super::seatbelt::every_local_held();
    rules.extend(super::seatbelt::held_socket_names_unwritten());
    // The rules of one kind, each by its regex: `network` for a connection, else a write or link.
    let regexes = |network: bool| {
        let (kind, opening) = if network {
            ("(deny network-outbound", "(path-regex #\"")
        } else {
            ("(deny file-write* file-link", "(regex #\"")
        };
        rules
            .iter()
            .filter(|rule| rule.starts_with(kind))
            .map(|rule| {
                let regex = rule
                    .split_once(opening)
                    .and_then(|(_, rest)| rest.split_once("\")"))
                    .map(|(regex, _)| regex)
                    .unwrap_or_else(|| panic!("a regex in {rule}"));
                regex::Regex::new(regex).expect("a regex")
            })
            .collect::<Vec<_>>()
    };
    let (held, unmoved) = (regexes(true), regexes(false));
    assert_eq!(
        held.len() + unmoved.len(),
        rules.len(),
        "every rule is one or the other: {rules:?}"
    );
    let is_held = |path: &str| held.iter().any(|regex| regex.is_match(path));
    let is_unmoved = |path: &str| unmoved.iter().any(|regex| regex.is_match(path));
    // A socket held by its name or its folder is never moved or linked away from it, nor is the
    // folder; a project's state folder is held from being written by the floor's own rules.
    for path in [
        "/tmp/dev_purlis_app_si.sock",
        "/var/folders/x/purlisd.sock",
        "/var/folders/x/purlis-crash-0123abcd.sock",
        "/tmp/purlis-501/slots.sock",
        "/var/folders/x/purlis-serve/ab/3000.sock",
        "/var/folders/x/purlis-serve",
        "/var/folders/x/engine-links",
    ] {
        assert!(is_unmoved(path), "{path}");
    }
    for path in [
        "/tmp/x.sock",
        "/var/folders/x/purlis-served/a",
        "/Users/a/.docker/run/docker.sock",
    ] {
        assert!(!is_unmoved(path), "{path}");
    }
    for id in crate::names::BUNDLE_ID
        .spellings()
        .flat_map(|id| [id.to_owned(), format!("{id}.e2e")])
    {
        let socket = format!("/tmp/{}", crate::names::single_instance_socket(&id));
        assert!(is_held(&socket), "{socket}");
    }
    for socket in [
        "/tmp/dev_purlis_app_si.sock",
        "/tmp/dev_purlis_app_e2e_si.sock",
        "/tmp/DEV_PURLIS_APP_si.sock",
        "/Users/a/p/.purlis/app/hooks.sock",
        "/var/folders/x/purlisd.sock",
        "/var/folders/x/purlis-crash-0123abcd.sock",
        "/var/folders/x/purlis-serve/ab/3000.sock",
    ] {
        assert!(is_held(socket), "{socket}");
    }
    for socket in [
        "/Users/a/.docker/run/docker.sock",
        "/tmp/dev_other_app_si.sock",
    ] {
        assert!(!is_held(socket), "{socket}");
    }
}

/// **The names of purlis's sockets are held from being written or linked at every floor, whatever
/// `ports` says** (round 5 of #7105): a socket moved while ports are enforced is still reached
/// once `ports = "off"` is pressed, so the plain floor's profile and the full profile hold the
/// names too, without the lift.
#[test]
fn the_names_of_purlis_sockets_are_held_from_being_moved_or_linked_with_ports_enforced() {
    let (_dir, root) = project();
    let bin = tempfile::tempdir().expect("a bin");
    let machine = machine_with(bin.path());
    let compiled = Compiled::floor(&root, &machine, &grant::Grants::default());
    let Form::Codex(wrap) = compiler(Harness::Codex).expect("a compiler")(&compiled).expect("ok")
    else {
        panic!("not codex");
    };
    let floor = codex::floor_profile(&wrap, &[], None).expect("a profile");
    let Form::Codex(full_wrap) = compiler(Harness::Codex).expect("a compiler")(&Compiled {
        level: Level::Full,
        ..compiled
    })
    .expect("ok") else {
        panic!("not codex");
    };
    let full = codex::profile(&full_wrap, &root, Path::new("/tmp"), &[], None).expect("a profile");
    for (what, profile) in [("floor", floor), ("full", full)] {
        assert!(
            !profile.contains(super::seatbelt::EVERY_LOCAL.lines().next().expect("a rule")),
            "{what} has ports enforced"
        );
        // Last wins in a profile: the names' deny comes after every `(allow file-write* …)`, or
        // a folder the chat may write would give the names back.
        // The plain floor allows by default and has none; the full profile's has them.
        let last_allow = profile.rfind("(allow file-write*");
        assert!(
            what == "floor" || last_allow.is_some(),
            "{what} allows writes"
        );
        let last_allow = last_allow.unwrap_or(0);
        let first_deny = profile
            .find("(deny file-write* file-link (regex #\"")
            .expect("the names' deny");
        assert!(
            first_deny > last_allow,
            "the names' deny follows the writes allowed in {what}"
        );
        let unwritten: Vec<regex::Regex> = profile
            .lines()
            .filter(|line| line.starts_with("(deny file-write* file-link (regex #\""))
            .filter_map(|line| {
                let (_, rest) = line.split_once("(regex #\"")?;
                regex::Regex::new(rest.split_once("\")")?.0).ok()
            })
            .collect();
        for path in [
            "/tmp/dev_purlis_app_si.sock",
            "/var/folders/x/purlis-crash-0123abcd.sock",
            "/a/b/hooks.sock",
            "/tmp/purlis-501/slots.sock",
            "/tmp/purlisd.sock",
            "/var/folders/x/engine-links",
        ] {
            assert!(
                unwritten.iter().any(|regex| regex.is_match(path)),
                "{path} not held from a move or link in {what}"
            );
        }
    }
}

/// **A chat's own server socket is left out of the held names by its exact path, and nothing
/// else is** (round 7 of #7105): the deny excludes the literal `<port>.sock` of each socket the
/// chat serves on, in both profiles, whatever order the rules come in; `other.sock` beside it, the
/// folder itself and every other name stay denied; with nothing served the deny is unchanged.
#[test]
fn the_held_names_deny_leaves_out_only_the_chats_own_served_socket() {
    use super::seatbelt::{Own, floor_profile, held_socket_names_unwritten, profile, served};
    let folder = super::door::root_in(None).join("0123456789abcdef");
    let own_socket = localport::serve_socket(&folder, 5173);
    let other = folder.join("other.sock");
    let literal = |path: &Path| {
        format!(
            "(require-not (literal {}))",
            super::seatbelt::string(&path.display().to_string()).expect("a string")
        )
    };
    let mut own = Own::default();
    served(&mut own, &folder, &[5173]).expect("served");
    let (tmp, cwd) = (Path::new("/tmp/round7-tmp"), Path::new("/tmp/round7-cwd"));
    for (level, text) in [
        (
            "full",
            profile(&[], &own, cwd, tmp, &[], None).expect("a profile"),
        ),
        (
            "floor",
            floor_profile(&[], &[], &own, &[], None).expect("a profile"),
        ),
    ] {
        let denies: Vec<&str> = text
            .lines()
            .filter(|line| line.starts_with("(deny file-write* file-link (require-all (regex"))
            .collect();
        assert_eq!(
            denies.len(),
            2,
            "{level}: the names and the folders: {denies:?}"
        );
        for deny in denies {
            assert!(deny.contains(&literal(&own_socket)), "{level}: {deny}");
            assert!(!deny.contains(&literal(&other)), "{level}: {deny}");
            assert_eq!(deny.matches("(require-not").count(), 1, "{level}: {deny}");
        }
        // The give-back is exactly the three rules of the socket's literal path, after the deny.
        let deny_at = text.find("(require-all (regex").expect("the deny");
        let give_back = text
            .find("(allow file-write-create file-write-unlink (literal")
            .expect("the give-back");
        assert!(
            give_back > deny_at,
            "{level}: the give-back follows the deny"
        );
    }
    // Nothing served: the very rules `held_socket_names_unwritten` gives, no exclusion.
    let bare = profile(&[], &Own::default(), cwd, tmp, &[], None).expect("a profile");
    for rule in held_socket_names_unwritten() {
        assert!(bare.contains(&rule), "{rule}");
        assert!(!rule.contains("require-not"), "{rule}");
    }
    // Nothing else `own.after` can hold re-allows a held name: what `served` and `widen` write
    // are literal paths of the chat's socket, ports and the trust and terminal rules, none of
    // which names a purlis socket or its folder but the one excluded above.
    for rule in &own.after {
        assert!(
            !rule.contains("hooks.sock") && !rule.contains("slots.sock"),
            "{rule}"
        );
        if rule.contains("purlis-serve") {
            assert!(rule.contains(&own_socket.display().to_string()), "{rule}");
        }
    }
}
