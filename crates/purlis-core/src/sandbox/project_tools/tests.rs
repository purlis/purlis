// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A project's declared tools on a native host (#10270).

use std::os::unix::fs::PermissionsExt as _;
use std::process::Output;

use super::*;
use crate::harness::Harness;
use crate::sandbox::{Applied, Decided, Os, caches};

/// A Linux machine with a home, a data home and a folder on its `PATH`, and a project on it.
///
/// Its programs and data home are beside this test binary, outside every temp folder, as a
/// machine's are: a chat in the full sandbox writes the temp folders, and is handed no mise from
/// one. The project is in a temp folder, outside this repository, whose history would otherwise be
/// read as the project's own.
struct Host {
    _dir: tempfile::TempDir,
    _installed: tempfile::TempDir,
    base: PathBuf,
    installed: PathBuf,
}

const FULL: &str = "[sandbox]\nmode = \"on\"\negress = [\"model-providers\", \"toolchains\"]\n";

impl Host {
    fn with(manifest: &str) -> Host {
        let dir = tempfile::tempdir().expect("a folder");
        let base = dir.path().canonicalize().expect("a real folder");
        let beside = std::env::current_exe().expect("this test binary");
        let beside = beside.parent().expect("its folder");
        let programs = tempfile::tempdir_in(beside).expect("a folder outside the temp folders");
        let installed = programs.path().canonicalize().expect("a real folder");
        let host = Host {
            _dir: dir,
            _installed: programs,
            base,
            installed,
        };
        for folder in [
            host.base.join("home"),
            host.clone_folder(),
            host.installed.join("bin"),
            host.installed.join("data"),
        ] {
            std::fs::create_dir_all(folder).expect("a folder");
        }
        mode(&host.installed.join("bin"), 0o755);
        std::fs::write(host.root().join("charter.toml"), manifest).expect("the project's file");
        host
    }

    fn root(&self) -> PathBuf {
        self.base.join("project")
    }

    fn clone_folder(&self) -> PathBuf {
        self.root().join("workspaces/w/web")
    }

    fn machine(&self) -> Machine {
        let at = |name: &str| self.installed.join(name).display().to_string();
        Machine {
            env: crate::secrets::Env::of(&[
                ("PATH", &at("bin")),
                (crate::datahome::HOME_VAR, &at("data")),
            ]),
            home: Some(self.base.join("home")),
            os: Os::Linux,
        }
    }

    /// A program `name` on the machine's `PATH` that says it is `says`, then its words.
    fn installs(&self, name: &str, says: &str) -> PathBuf {
        let path = self.installed.join("bin").join(name);
        std::fs::write(&path, format!("#!/bin/sh\necho \"{says}:$*\"\n")).expect("a program");
        mode(&path, 0o755);
        path
    }

    /// The sandbox of a chat in `cwd`, with the tools its project declares.
    fn chat_in(&self, cwd: &Path) -> Applied {
        let machine = self.machine();
        let decided = crate::sandbox::decide(
            Harness::Codex,
            &self.root(),
            &machine,
            &|_| true,
            None,
            None,
        )
        .expect("decided")
        .expect("a sandbox in force");
        let Decided::Sandboxed(applied) = decided else {
            panic!("not sandboxed: {decided:?}");
        };
        applied.with_project_tools(&machine, cwd)
    }

    fn cache_home(&self) -> PathBuf {
        caches::root_of(&self.machine(), &self.root()).expect("a data home")
    }

    /// Runs `line` in a shell of a chat whose stand-ins are `tools`.
    fn runs(&self, tools: &ProjectTools, line: &str) -> Output {
        crate::forklock::output(
            std::process::Command::new("/bin/sh")
                .args(["-c", line])
                .env_clear()
                .env(
                    "PATH",
                    format!(
                        "{}:{}",
                        tools.bin.display(),
                        self.installed.join("bin").display()
                    ),
                )
                .env("TMPDIR", &self.base),
        )
        .expect("sh runs")
    }
}

fn mode(path: &Path, mode: u32) {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).expect("its mode");
}

/// The stand-ins of `applied`, written, and then as a sandbox holds them: not writable.
fn held(applied: &Applied) -> ProjectTools {
    let tools = applied.project_tools().expect("stand-ins").clone();
    tools.write().expect("written");
    for (name, _) in &tools.stand_ins {
        mode(&tools.bin.join(name), 0o555);
    }
    tools
}

fn said(output: &Output) -> (String, String) {
    (
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

fn commands(tools: &ProjectTools) -> Vec<&str> {
    tools
        .stand_ins
        .iter()
        .map(|(name, _)| name.as_str())
        .collect()
}

#[test]
fn a_project_that_declares_tools_has_a_mise_folder_and_one_that_does_not_has_none() {
    let host = Host::with(FULL);
    host.installs("mise", "mise");
    let mise = host.cache_home().join(DIR);

    let without = host.chat_in(&host.clone_folder());
    assert!(!without.writable().contains(&mise));
    assert!(without.project_tools().is_none());

    std::fs::write(
        host.clone_folder().join("mise.toml"),
        "[tools]\nnode = \"24\"\n",
    )
    .unwrap();
    let with = host.chat_in(&host.clone_folder());
    assert!(with.writable().contains(&mise), "{:?}", with.writable());
    let env = &with.project_tools().expect("stand-ins").env;
    let data = env.iter().find(|(name, _)| name == "MISE_DATA_DIR");
    assert!(data.is_some_and(|(_, dir)| Path::new(dir).starts_with(&mise)));
}

/// What a chat runs outside its sandbox's reach is never what a chat could write.
#[test]
fn a_chat_never_writes_the_stand_ins_nor_the_config_mise_reads() {
    let host = Host::with(FULL);
    host.installs("mise", "mise");
    std::fs::write(
        host.clone_folder().join("mise.toml"),
        "[tools]\nnode = \"24\"\n",
    )
    .unwrap();
    let applied = host.chat_in(&host.clone_folder());
    let tools = applied.project_tools().expect("stand-ins");
    let config = tools
        .env
        .iter()
        .find(|(name, _)| name == "MISE_CONFIG_DIR")
        .map(|(_, dir)| PathBuf::from(dir))
        .expect("a config folder");
    for ours in [&tools.bin, &config] {
        assert!(
            !applied.writable().iter().any(|dir| ours.starts_with(dir)),
            "{}",
            ours.display()
        );
    }
}

/// The folder is the project's, not a version's: nothing of purlis's version is in its path.
#[test]
fn two_versions_of_purlis_give_a_project_the_same_folder() {
    let host = Host::with(FULL);
    host.installs("mise", "mise");
    std::fs::write(
        host.clone_folder().join("mise.toml"),
        "[tools]\nnode = \"24\"\n",
    )
    .unwrap();
    let dir = |applied: &Applied| applied.project_tools().expect("stand-ins").env.clone();
    let first = dir(&host.chat_in(&host.clone_folder()));
    assert_eq!(first, dir(&host.chat_in(&host.clone_folder())));
    assert!(
        first
            .iter()
            .all(|(_, value)| !value.contains(env!("CARGO_PKG_VERSION"))),
        "{first:?}"
    );
}

#[test]
fn a_declared_tools_commands_run_through_mise_and_an_undeclared_one_is_the_machines() {
    let host = Host::with(FULL);
    host.installs("mise", "mise");
    host.installs("node", "host-node");
    host.installs("make", "host-make");
    std::fs::write(
        host.clone_folder().join(".tool-versions"),
        "# ours\nnodejs 24.1.0\n",
    )
    .unwrap();
    let tools = held(&host.chat_in(&host.clone_folder()));

    assert_eq!(commands(&tools), ["corepack", "mise", "node", "npm", "npx"]);
    let (out, err) = said(&host.runs(&tools, "node -e 'a b'; mise ls; make all"));
    assert_eq!(
        out, "mise:exec -- node -e a b\nmise:ls\nhost-make:all\n",
        "{err}"
    );
}

/// mise finds the machine's own command where the chat's folder declares none, never the
/// stand-in again.
#[test]
fn a_stand_in_is_not_on_the_path_mise_is_run_with() {
    let host = Host::with(FULL);
    let mise = host.installs("mise", "mise");
    std::fs::write(&mise, "#!/bin/sh\nshift 2\nexec \"$@\"\n").unwrap();
    host.installs("node", "host-node");
    std::fs::write(
        host.clone_folder().join("mise.toml"),
        "[tools]\nnode = \"24\"\n",
    )
    .unwrap();
    let tools = held(&host.chat_in(&host.clone_folder()));
    let (out, err) = said(&host.runs(&tools, "node -v"));
    assert_eq!(out, "host-node:-v\n", "{err}");
}

/// A stand-in outside the chat's sandbox, where its own file can be written, runs no mise.
#[test]
fn outside_the_sandbox_a_stand_in_runs_the_machines_own_command() {
    let host = Host::with(FULL);
    host.installs("mise", "mise");
    host.installs("node", "host-node");
    std::fs::write(
        host.clone_folder().join("mise.toml"),
        "[tools]\nnode = \"24\"\n",
    )
    .unwrap();
    let applied = host.chat_in(&host.clone_folder());
    let tools = applied.project_tools().expect("stand-ins");
    tools.write().expect("written");
    let text = std::fs::read(tools.bin.join("node")).unwrap();
    let (out, _) = said(&host.runs(tools, "node -v"));
    assert_eq!(out, "host-node:-v\n");
    assert_eq!(std::fs::read(tools.bin.join("node")).unwrap(), text);
}

#[test]
fn a_machine_with_no_mise_says_so_once_and_runs_its_own_tools() {
    let host = Host::with(FULL);
    host.installs("node", "host-node");
    std::fs::write(
        host.clone_folder().join("mise.toml"),
        "[tools]\nnode = \"24\"\n",
    )
    .unwrap();
    let applied = host.chat_in(&host.clone_folder());
    assert!(!applied.writable().contains(&host.cache_home().join(DIR)));
    let tools = held(&applied);
    let (out, err) = said(&host.runs(&tools, "node a; node b"));
    assert_eq!(out, "host-node:a\nhost-node:b\n");
    assert_eq!(err.matches("no mise").count(), 1, "{err}");
}

#[test]
fn a_chat_with_no_cache_home_says_why_and_runs_the_machines_own_tools() {
    for (manifest, why) in [
        ("", "basic sandbox"),
        (
            "[sandbox]\nmode = \"on\"\negress = [\"model-providers\"]\n",
            "Package registries",
        ),
    ] {
        let host = Host::with(manifest);
        host.installs("mise", "mise");
        host.installs("node", "host-node");
        std::fs::write(
            host.clone_folder().join("mise.toml"),
            "[tools]\nnode = \"24\"\n",
        )
        .unwrap();
        let tools = held(&host.chat_in(&host.clone_folder()));
        let (out, err) = said(&host.runs(&tools, "node a"));
        assert_eq!(out, "host-node:a\n", "{why}");
        assert!(err.contains(why), "{why}: {err}");
    }
}

#[test]
fn a_mise_a_chat_could_have_written_is_not_used() {
    let host = Host::with(FULL);
    let mise = host.installs("mise", "mise");
    let bin = host.installed.join("bin");
    let search = [bin.clone()];
    assert_eq!(mise_in(&search, &[]), Some(mise.clone()));
    assert_eq!(
        mise_in(&search, std::slice::from_ref(&bin)),
        None,
        "in its folders"
    );

    mode(&mise, 0o775);
    assert_eq!(mise_in(&search, &[]), None, "its group writes it");
    mode(&mise, 0o755);
    mode(&bin, 0o777);
    assert_eq!(mise_in(&search, &[]), None, "anyone writes its folder");
    mode(&bin, 0o755);

    let real = host.clone_folder().join("mise");
    std::fs::copy(&mise, &real).unwrap();
    std::fs::remove_file(&mise).unwrap();
    std::os::unix::fs::symlink(&real, &mise).unwrap();
    assert_eq!(mise_in(&search, &[host.root()]), None, "a link into them");
}

#[test]
fn what_counts_is_declared_from_the_chats_folder_up_to_the_project_and_in_its_clones() {
    let host = Host::with(FULL);
    let (root, clone) = (host.root(), host.clone_folder());
    let of = |cwd: &Path| declared(&root, cwd).map(|declared| declared.commands);

    std::fs::write(host.base.join("mise.toml"), "[tools]\ngo = \"1\"\n").unwrap();
    assert_eq!(of(&clone), None, "above the project");

    std::fs::write(root.join("mise.toml"), "[tools]\ndeno = \"2\"\n").unwrap();
    std::fs::write(clone.join(".mise.toml"), "[tools]\nbun = \"1\"\n").unwrap();
    assert_eq!(of(&clone).unwrap(), ["bun", "bunx", "deno", "mise"]);
    // A chat opens in its workspace's folder, with the clones below it.
    assert_eq!(
        of(clone.parent().unwrap()).unwrap(),
        ["bun", "bunx", "deno", "mise"]
    );

    std::fs::remove_file(root.join("mise.toml")).unwrap();
    std::fs::write(
        clone.join(".mise.toml"),
        "[env]\nA = \"1\"\n[tasks.b]\nrun = \"b\"\n",
    )
    .unwrap();
    assert_eq!(of(&clone), None, "no tool in it");
    std::fs::write(clone.join(".mise.toml"), "[tools\n").unwrap();
    assert_eq!(of(&clone), None, "not TOML");
}

/// A repository names its tools, and a name is only ever a command of its own: never a path, a
/// shell, or a program purlis's own guards and forge route stand on.
#[test]
fn a_declared_name_never_stands_in_for_a_shell_git_or_purlis() {
    let host = Host::with(FULL);
    let clone = host.clone_folder();
    std::fs::write(
        clone.join("mise.toml"),
        "[tools]\n\"npm:@scope/prettier\" = \"3\"\n\"github:BurntSushi/ripgrep[bin=rg]\" = \"14\"\n\
         \"npm:purlis\" = \"1\"\ncharter = \"1\"\ngit = \"2\"\ngh = \"2\"\nsh = \"1\"\n\
         \"aqua:evil/bash\" = \"1\"\n\"npm:..\" = \"1\"\n\"npm:a b\" = \"1\"\n\"npm:$(x)\" = \"1\"\n",
    )
    .unwrap();
    assert_eq!(
        declared(&host.root(), &clone).unwrap().commands,
        ["mise", "prettier", "rg"]
    );
}
