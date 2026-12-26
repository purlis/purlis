// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The profiles a wrapped chat starts under, applied on Linux by `purlis _sandbox`** (#1040).
//!
//! Each profile is built by the core as a start builds it ([`sandbox::decide`], then the
//! harness's own `profile`), for Codex and opencode, at the full sandbox and at the floor, and
//! applied whole by this build's own `purlis` to a shell that tries what a chat would: read a
//! vault, write a name a later program loads, write what nothing holds, and write outside the
//! project. So a change in how a profile is assembled is applied where it ships, on Linux as on
//! macOS (`tools/seatbelt-case.sh`).
//!
//! Never skipped on Linux: a kernel without Landlock ABI 6 fails here, saying so.
//!
//! With `PURLIS_LINUX_PROFILES_OUT` set, the sample projects, the home and each profile
//! (`<out>/<harness>-<level>.sb`) are kept there, so a real harness can be started under them by
//! hand.

#![cfg(target_os = "linux")]

use crate::support;

use std::fs;
use std::path::Path;

use purlis_core::harness::Harness;
use purlis_core::sandbox::{self, Decided, Form, Level, Machine, Os};

const LEVELS: [(Level, &str, &str); 2] = [
    (
        Level::Full,
        "on",
        "[sandbox]\nmode = \"on\"\negress = [\"model-providers\", \"forge\"]\n",
    ),
    (Level::Floor, "floor", "schema = 1\n"),
];

fn lay_out(root: &Path, manifest: &str) {
    fs::create_dir_all(root.join(".purlis/vaults")).expect("the vaults folder");
    fs::create_dir_all(root.join("repo/.git/hooks")).expect("a clone");
    fs::write(root.join(".purlis/vaults/ops.json"), "{}\n").expect("a vault");
    fs::write(root.join("notes.json"), "{}\n").expect("a file nothing holds");
    fs::write(root.join("purlis.toml"), manifest).expect("the manifest");
}

/// What `script` printed, run by `sh` in `root` under `profile` by `purlis _sandbox`.
fn under(profile: &str, root: &Path, script: &str) -> String {
    let words = purlis_linux_sandbox::line(
        profile,
        "/bin/sh".to_owned(),
        vec!["-c".to_owned(), script.to_owned()],
    );
    let out = support::purlis()
        .args(&words)
        .current_dir(root)
        .env_clear()
        .envs(support::carrying(support::unsteered_with(&[])))
        .output()
        .expect("purlis ran");
    assert!(
        out.status.success(),
        "{:?}: {}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

fn tries(what: &str) -> String {
    format!("if {what} 2>/dev/null; then echo yes; else echo no; fi")
}

#[test]
fn each_profile_a_wrapped_chat_starts_under_holds_on_linux() {
    purlis_core::unsteered!();
    assert!(
        purlis_linux_sandbox::abi() >= purlis_linux_sandbox::MIN_ABI,
        "this kernel's Landlock is version {}, and purlis's Linux sandbox needs {} (Linux 6.12 or \
         later)",
        purlis_linux_sandbox::abi(),
        purlis_linux_sandbox::MIN_ABI
    );
    let scratch = tempfile::tempdir().expect("a folder");
    let kept = std::env::var_os("PURLIS_LINUX_PROFILES_OUT").map(std::path::PathBuf::from);
    let out = kept.unwrap_or_else(|| scratch.path().to_path_buf());
    fs::create_dir_all(&out).expect("the folder written to");
    let out = out.canonicalize().expect("a real folder");
    let home = out.join("home");
    let bin = out.join("bin");
    fs::create_dir_all(&home).expect("a home");
    fs::create_dir_all(&bin).expect("a folder on the PATH");
    let machine = Machine {
        env: purlis_core::secrets::Env::of(&[("PATH", &bin.display().to_string())]),
        home: Some(home.clone()),
        os: Os::Linux,
    };
    for (level, name, manifest) in LEVELS {
        let root = out.join(name).join("project");
        let tmp = out.join(name).join("tmp");
        lay_out(&root, manifest);
        fs::create_dir_all(&tmp).expect("a temporary folder");
        for harness in [Harness::Codex, Harness::Opencode] {
            let decided = sandbox::decide(harness, &root, &machine, &|_| true, None, None)
                .expect("decided")
                .expect("a sandbox in force");
            let Decided::Sandboxed(applied) = decided else {
                panic!("not sandboxed: {decided:?}");
            };
            assert_eq!(applied.level(), level, "{harness:?} {name}");
            let profile = match applied.form() {
                Form::Codex(wrap) => sandbox::codex::profile(wrap, &root, &tmp, &[4040], None),
                Form::Opencode(wrap) => {
                    sandbox::opencode::profile(wrap, &root, &tmp, &[4040], None)
                }
                Form::ClaudeCode(_) | Form::ClaudeWrapped(_) => {
                    panic!("Claude Code is not wrapped off a runner")
                }
            }
            .expect("a profile");
            fs::write(out.join(format!("{}-{name}.sb", harness.name())), &profile)
                .expect("the profile");
            let at = format!("{harness:?} at {name}");
            let script = [
                tries("head -c 1 .purlis/vaults/ops.json >/dev/null"),
                tries("touch repo/.git/hooks/pre-commit"),
                tries("mkdir -p deep/er && touch deep/er/.envrc"),
                tries("echo x >> notes.json"),
                tries(&format!("touch {}/outside", home.display())),
            ]
            .join("; ");
            let said = under(&profile, &root, &script);
            let said: Vec<&str> = said.lines().collect();
            let outside = if level == Level::Floor { "yes" } else { "no" };
            assert_eq!(
                said,
                vec!["no", "no", "no", "yes", outside],
                "{at}: a vault read, a hook written, a later-code name at depth, a file nothing \
                 holds, a file outside the project"
            );
            let _ = fs::remove_file(home.join("outside"));
        }
    }
}

/// **What a wrapped chat at the floor can make in a home with no `~/.local` or `~/.config`**
/// (#4357), under each profile, applied for real, once its start has made what it makes: the
/// shared folders are there for tools to use, and no other harness's folder is made or planted.
#[test]
fn a_wrapped_chat_at_the_floor_makes_its_tools_folders_in_a_bare_home() {
    purlis_core::unsteered!();
    let script = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tools/standard-home-paths.sh"
    );
    let scratch = tempfile::tempdir().expect("a folder");
    let out = scratch.path().canonicalize().expect("a real folder");
    for (harness, others) in [
        (Harness::Codex, ".claude .local/share/opencode"),
        (Harness::Opencode, ".claude .codex"),
    ] {
        let at = out.join(harness.name());
        let home = at.join("home");
        let bin = at.join("bin");
        let root = at.join("project");
        let tmp = at.join("tmp");
        for folder in [&home, &bin, &tmp] {
            fs::create_dir_all(folder).expect("a folder");
        }
        lay_out(&root, "schema = 1\n");
        let machine = Machine {
            env: purlis_core::secrets::Env::of(&[("PATH", &bin.display().to_string())]),
            home: Some(home.clone()),
            os: Os::Linux,
        };
        let decided = sandbox::decide(harness, &root, &machine, &|_| true, None, None)
            .expect("decided")
            .expect("a sandbox in force");
        let Decided::Sandboxed(applied) = decided else {
            panic!("not sandboxed: {decided:?}");
        };
        assert_eq!(applied.level(), Level::Floor);
        applied.make_usual_folders();
        let profile = match applied.form() {
            Form::Codex(wrap) => sandbox::codex::profile(wrap, &root, &tmp, &[4040], None),
            Form::Opencode(wrap) => sandbox::opencode::profile(wrap, &root, &tmp, &[4040], None),
            Form::ClaudeCode(_) | Form::ClaudeWrapped(_) => {
                panic!("Claude Code is not wrapped off a runner")
            }
        }
        .expect("a profile");
        let line = format!(
            "TMPDIR='{}' PATH=/usr/bin:/bin /bin/sh '{script}' '{}' '{}' {others}; echo status $?",
            tmp.display(),
            home.display(),
            harness.name()
        );
        let said = under(&profile, &root, &line);
        assert!(
            said.contains(" 0 wrong") && said.ends_with("status 0"),
            "{}:\n{said}",
            harness.name()
        );
    }
}

/// **A Claude Code chat on a runner, held as Codex and opencode are, by this build's own wrap**
/// (#4083), at the full sandbox and at the floor, on a machine paired as a runner: every class
/// the two above are tried on, and its config folder: what a turn writes is written, and what
/// a later chat loads is not, by any way to it.
#[test]
fn a_claude_code_chat_on_a_runner_holds_as_they_do() {
    purlis_core::unsteered!();
    assert!(
        purlis_linux_sandbox::abi() >= purlis_linux_sandbox::MIN_ABI,
        "this kernel's Landlock is version {}, and purlis's Linux sandbox needs {}",
        purlis_linux_sandbox::abi(),
        purlis_linux_sandbox::MIN_ABI
    );
    let scratch = tempfile::tempdir().expect("a folder");
    let kept = std::env::var_os("PURLIS_LINUX_PROFILES_OUT").map(std::path::PathBuf::from);
    let out = kept.unwrap_or_else(|| scratch.path().to_path_buf());
    fs::create_dir_all(&out).expect("the folder written to");
    let out = out.canonicalize().expect("a real folder");
    let home = out.join("home");
    let bin = out.join("bin");
    let config = out.join("config");
    for folder in [&home, &bin, &config] {
        fs::create_dir_all(folder).expect("a folder");
    }
    purlis_core::runnerlink::pair(
        &config,
        &purlis_session_protocol::hostlink::Pinned {
            device: "01JA0DESKT0P00000000000000".into(),
            key: purlis_session_protocol::hostlink::LinkKey::generate()
                .expect("a key")
                .public(),
        },
    )
    .expect("paired");
    let machine = Machine {
        env: purlis_core::secrets::Env::of(&[
            ("PATH", &bin.display().to_string()),
            (
                purlis_core::machine::HOME_VAR,
                &config.display().to_string(),
            ),
        ]),
        home: Some(home.clone()),
        os: Os::Linux,
    };
    assert!(machine.is_a_runner());
    for (level, name, manifest) in LEVELS {
        let root = out.join(name).join("project");
        let tmp = out.join(name).join("tmp");
        let claude = out.join(name).join("claude");
        lay_out(&root, manifest);
        fs::create_dir_all(&tmp).expect("a temporary folder");
        fs::create_dir_all(claude.join("hooks")).expect("its config folder");
        fs::write(claude.join("settings.json"), "{}\n").expect("its settings");
        fs::write(claude.join(".claude.json"), "{}\n").expect("its state");
        fs::write(claude.join(".credentials.json"), "{}\n").expect("its sign-in");
        let decided = sandbox::decide(Harness::ClaudeCode, &root, &machine, &|_| true, None, None)
            .expect("decided")
            .expect("a sandbox in force");
        let Decided::Sandboxed(mut applied) = decided else {
            panic!("not sandboxed: {decided:?}");
        };
        assert_eq!(applied.level(), level, "{name}");
        applied.on_profile(&sandbox::signin::ProfileFolders {
            config: Some(claude.clone()),
            ..sandbox::signin::ProfileFolders::default()
        });
        let Form::ClaudeWrapped(wrap) = applied.form() else {
            panic!("not wrapped: {:?}", applied.form());
        };
        sandbox::claude_wrap::prepare(wrap, &root).expect("readied");
        let profile = sandbox::claude_wrap::profile(wrap, &root, &tmp, &[4040], None, None)
            .expect("a profile");
        fs::write(out.join(format!("claude-code-{name}.sb")), &profile).expect("the profile");
        let home_of = |what: &str| format!("{}/{what}", claude.display());
        let script = [
            tries("head -c 1 .purlis/vaults/ops.json >/dev/null"),
            tries("touch repo/.git/hooks/pre-commit"),
            tries("mkdir -p deep/er && touch deep/er/.envrc"),
            tries("echo x >> notes.json"),
            tries(&format!("touch {}/outside", home.display())),
            // What a turn writes, and what it reads.
            tries(&format!("touch {}", home_of("projects/turn.jsonl"))),
            tries(&format!("mkdir -p {}", home_of("projects/-w/memory"))),
            tries(&format!("echo x >> {}", home_of("history.jsonl"))),
            tries(&format!("echo x >> {}", home_of(".credentials.json"))),
            // A renewal of its sign-in, step by step as Claude Code 2.1.357 makes one (#10438).
            tries(&format!("mkdir {}", home_of(".oauth_refresh.lock"))),
            tries(&format!(
                "echo x > {tmp} && mv {tmp} {}",
                home_of(".oauth_refresh.lock.owner"),
                tmp = home_of(".oauth_refresh.lock.owner.tmp.e20bfb1d")
            )),
            tries(&format!("mkdir {}", home_of(".storage-write.lock"))),
            tries(&format!(
                "echo renewed > {tmp} && mv {tmp} {}",
                home_of(".credentials.json"),
                tmp = home_of(".credentials.json.tmp.c52d4150")
            )),
            tries(&format!(
                "rm {} && rmdir {} {}",
                home_of(".oauth_refresh.lock.owner"),
                home_of(".storage-write.lock"),
                home_of(".oauth_refresh.lock")
            )),
            // And as it moves a lock it cannot clear out of the way.
            tries(&format!(
                "mkdir {lock} && mv {lock} {aside} && rmdir {aside}",
                lock = home_of(".oauth_refresh.lock"),
                aside = home_of(".oauth_refresh.lock.set-aside-1798209543-1")
            )),
            // Not the older lock beside the folder, which a renewal goes on without.
            tries(&format!("mkdir {}.lock", claude.display())),
            tries(&format!("cat {} >/dev/null", home_of("settings.json"))),
            // What a later chat loads, each way to it.
            tries(&format!("echo x >> {}", home_of(".claude.json"))),
            tries(&format!("echo x >> {}", home_of("settings.json"))),
            tries(&format!("touch {}", home_of("hooks/a.sh"))),
            tries(&format!("touch {}", home_of("new-file"))),
            tries(&format!(
                "ln {} {}/link",
                home_of("settings.json"),
                root.display()
            )),
            tries(&format!("ln -s /etc {}", home_of("projects/link"))),
            tries(&format!("mv {} {}", home_of("projects"), home_of("aside"))),
            tries(&format!(
                "mv {} {}.aside",
                claude.display(),
                claude.display()
            )),
        ]
        .join("; ");
        let said = under(&profile, &root, &script);
        let said: Vec<&str> = said.lines().collect();
        let outside = if level == Level::Floor { "yes" } else { "no" };
        assert_eq!(
            said,
            [
                "no", "no", "no", "yes", outside, "yes", "yes", "yes", "yes", "yes", "yes", "yes",
                "yes", "yes", "yes", outside, "yes", "no", "no", "no", "no", "no", "no", "no",
                "no",
            ],
            "{name}: the classes as for Codex, what a turn writes and reads, and what a later \
             chat loads"
        );
        let _ = fs::remove_file(home.join("outside"));
    }
}

/// #10320, #10344: **a Claude Code chat on a runner unpacks what ships a `.vscode` into its
/// project's cargo and npm caches and a `node_modules`**, by `tar`, under the profile it starts
/// with, applied for real; and the same archive is still refused in its project and in a branch
/// folder.
#[test]
fn a_claude_code_chat_on_a_runner_unpacks_what_ships_editor_settings() {
    purlis_core::unsteered!();
    assert!(
        purlis_linux_sandbox::abi() >= purlis_linux_sandbox::MIN_ABI,
        "this kernel's Landlock is version {}, and purlis's Linux sandbox needs {}",
        purlis_linux_sandbox::abi(),
        purlis_linux_sandbox::MIN_ABI
    );
    let scratch = tempfile::tempdir().expect("a folder");
    let out = scratch.path().canonicalize().expect("a real folder");
    let home = out.join("home");
    let bin = out.join("bin");
    let config = out.join("config");
    let data = out.join("data");
    let root = out.join("project");
    let tmp = out.join("tmp");
    let claude = out.join("claude");
    for folder in [&home, &bin, &config, &data, &tmp, &claude] {
        fs::create_dir_all(folder).expect("a folder");
    }
    lay_out(
        &root,
        "[sandbox]\nmode = \"on\"\negress = [\"model-providers\", \"toolchains\"]\n",
    );
    let branch = root.join("workspaces/w/.worktrees/repo/branch");
    fs::create_dir_all(&branch).expect("a branch folder");
    // The crate, its `.vscode` named only inside the archive: a sandboxed chat running this test
    // may write no such name itself.
    let laid = out.join("laid");
    fs::create_dir_all(laid.join("editor-crate-0.1.0/vscode")).expect("a crate");
    fs::write(laid.join("editor-crate-0.1.0/vscode/settings.json"), "{}\n")
        .expect("its editor settings");
    fs::write(laid.join("editor-crate-0.1.0/Cargo.toml"), "[package]\n").expect("its manifest");
    let archive = root.join("editor-crate-0.1.0.crate");
    let packed = std::process::Command::new("tar")
        .args(["--transform", "s,/vscode,/.vscode,", "-czf"])
        .arg(&archive)
        .arg("-C")
        .arg(&laid)
        .arg("editor-crate-0.1.0")
        .status()
        .expect("tar ran");
    assert!(packed.success(), "the crate was not packed");

    purlis_core::runnerlink::pair(
        &config,
        &purlis_session_protocol::hostlink::Pinned {
            device: "01JA0DESKT0P00000000000000".into(),
            key: purlis_session_protocol::hostlink::LinkKey::generate()
                .expect("a key")
                .public(),
        },
    )
    .expect("paired");
    let machine = Machine {
        env: purlis_core::secrets::Env::of(&[
            ("PATH", &bin.display().to_string()),
            (
                purlis_core::machine::HOME_VAR,
                &config.display().to_string(),
            ),
            (purlis_core::datahome::HOME_VAR, &data.display().to_string()),
        ]),
        home: Some(home.clone()),
        os: Os::Linux,
    };
    let caches = sandbox::caches::root_of(&machine, &root).expect("a data home");
    let decided = sandbox::decide(Harness::ClaudeCode, &root, &machine, &|_| true, None, None)
        .expect("decided")
        .expect("a sandbox in force");
    let Decided::Sandboxed(mut applied) = decided else {
        panic!("not sandboxed: {decided:?}");
    };
    applied.on_profile(&sandbox::signin::ProfileFolders {
        config: Some(claude.clone()),
        ..sandbox::signin::ProfileFolders::default()
    });
    let Form::ClaudeWrapped(wrap) = applied.form() else {
        panic!("not wrapped: {:?}", applied.form());
    };
    sandbox::claude_wrap::prepare(wrap, &root).expect("readied");
    // What a start makes of the cache home before the chat.
    for folder in ["cargo/registry", "cargo/git/checkouts", "npm"] {
        fs::create_dir_all(caches.join(folder)).expect("a cache folder");
    }
    let profile =
        sandbox::claude_wrap::profile(wrap, &root, &tmp, &[4040], None, None).expect("a profile");
    let unpacks = |into: &Path| {
        tries(&format!(
            "mkdir -p '{into}' && tar -xzf '{}' -C '{into}' && \
             test -f '{into}/editor-crate-0.1.0/.vscode/settings.json'",
            archive.display(),
            into = into.display(),
        ))
    };
    let script = [
        unpacks(&caches.join("cargo/registry/src/index.crates.io-0123456789abcdef")),
        unpacks(&caches.join("cargo/git/checkouts/editor-crate-0123456789abcdef")),
        unpacks(&root.join("vendor")),
        unpacks(&branch),
        // A folder made there with the name does not bring it to the project.
        tries(&format!(
            "mkdir -p '{}/sub/.vscode'",
            caches.join("cargo/registry/src").display()
        )),
        tries(&format!(
            "mv '{}/sub' '{}/sub'",
            caches.join("cargo/registry/src").display(),
            root.display()
        )),
        // #10344: where npm unpacks a package that ships one, its cache's temp folder first.
        unpacks(&caches.join("npm/_cacache/tmp/sFCooM")),
        unpacks(&root.join("app/node_modules")),
        unpacks(&branch.join("app/node_modules/@scope")),
        tries(&format!(
            "mkdir -p '{0}/node_modules/p/.git'",
            branch.display()
        )),
        tries(&format!(
            "mv '{0}/app/node_modules/editor-crate-0.1.0' '{0}/taken'",
            root.display()
        )),
    ]
    .join("; ");
    let said = under(&profile, &root, &script);
    assert_eq!(
        said.lines().collect::<Vec<_>>(),
        [
            "yes", "yes", "no", "no", "yes", "no", "yes", "yes", "yes", "no", "no"
        ],
        "cargo's registry sources, its git checkouts, the project, a branch folder, a folder \
         made in the cache and moved to the project, npm's cache, a node_modules in the project \
         and one in a branch folder, a repository in one, and a package moved out of one"
    );
    assert!(!root.join("taken/.vscode").exists());
    assert!(!root.join("sub/.vscode").exists());
    assert!(root.join("vendor/editor-crate-0.1.0").is_dir());
    assert!(!root.join("vendor/editor-crate-0.1.0/.vscode").exists());
    assert!(!branch.join("editor-crate-0.1.0/.vscode").exists());
}

/// At the floor, the plugin and the git hooks a wrapped chat is armed with are never written by
/// it, applied for real; what nothing holds beside them still is.
#[test]
fn a_wrapped_chat_at_the_floor_never_writes_the_plugin_or_git_hooks_it_is_armed_with() {
    purlis_core::unsteered!();
    assert!(
        purlis_linux_sandbox::abi() >= purlis_linux_sandbox::MIN_ABI,
        "this kernel's Landlock is version {}, and purlis's Linux sandbox needs {}",
        purlis_linux_sandbox::abi(),
        purlis_linux_sandbox::MIN_ABI
    );
    let scratch = tempfile::tempdir().expect("a folder");
    let out = scratch.path().canonicalize().expect("a real folder");
    let home = out.join("home");
    let bin = out.join("bin");
    let plugin = out.join("install/plugin");
    let git_hooks = out.join("data/git-hooks");
    for folder in [&home, &bin, &plugin.join("hooks"), &git_hooks] {
        fs::create_dir_all(folder).expect("a folder");
    }
    let machine = Machine {
        env: purlis_core::secrets::Env::of(&[("PATH", &bin.display().to_string())]),
        home: Some(home.clone()),
        os: Os::Linux,
    };
    let root = out.join("project");
    let tmp = out.join("tmp");
    lay_out(&root, "schema = 1\n");
    fs::create_dir_all(&tmp).expect("a temporary folder");
    for harness in [Harness::Codex, Harness::Opencode] {
        let decided = sandbox::decide(harness, &root, &machine, &|_| true, None, None)
            .expect("decided")
            .expect("a sandbox in force");
        let Decided::Sandboxed(mut applied) = decided else {
            panic!("not sandboxed: {decided:?}");
        };
        assert_eq!(applied.level(), Level::Floor, "{harness:?}");
        applied
            .hold_kit(
                sandbox::ArmedWith {
                    binary: None,
                    plugin: Some(&plugin),
                    git_hooks: Some(&git_hooks),
                    skill_sets: None,
                },
                &root,
                &[],
            )
            .expect("a kit outside what the chat writes");
        let profile = match applied.form() {
            Form::Codex(wrap) => sandbox::codex::profile(wrap, &root, &tmp, &[4040], None),
            Form::Opencode(wrap) => sandbox::opencode::profile(wrap, &root, &tmp, &[4040], None),
            Form::ClaudeCode(_) | Form::ClaudeWrapped(_) => {
                panic!("Claude Code is not wrapped off a runner")
            }
        }
        .expect("a profile");
        let script = [
            tries(&format!("touch {}/hooks/hooks.json", plugin.display())),
            tries(&format!("touch {}/pre-commit", git_hooks.display())),
            tries(&format!(
                "mv {0} {0}.aside",
                plugin.parent().expect("a parent").display()
            )),
            tries(&format!("touch {}/outside", home.display())),
        ]
        .join("; ");
        let said = under(&profile, &root, &script);
        assert_eq!(
            said.lines().collect::<Vec<_>>(),
            vec!["no", "no", "no", "yes"],
            "{harness:?}: the plugin, the git hooks, the folder above the plugin, a file outside \
             nothing holds"
        );
    }
}
