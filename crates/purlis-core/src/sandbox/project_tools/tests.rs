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
        // What a stand-in itself runs, and a fake mise: every machine has them.
        for name in ["mkdir", "cp", "cat", "env"] {
            let program = [Path::new("/usr/bin"), Path::new("/bin")]
                .map(|dir| dir.join(name))
                .into_iter()
                .find(|program| program.is_file())
                .expect("a program every machine has");
            std::os::unix::fs::symlink(program, host.installed.join("bin").join(name))
                .expect("a link to it");
        }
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
        self.chat_of(cwd, None, self.machine())
    }

    /// [`Self::chat_in`] of the clone, running as `persona`.
    fn chat_as(&self, persona: Option<&str>) -> Applied {
        self.chat_of(&self.clone_folder(), persona, self.machine())
    }

    fn chat_of(&self, cwd: &Path, persona: Option<&str>, machine: Machine) -> Applied {
        let decided = crate::sandbox::decide(
            Harness::Codex,
            &self.root(),
            &machine,
            &|_| true,
            None,
            persona,
        )
        .expect("decided")
        .expect("a sandbox in force");
        let Decided::Sandboxed(applied) = decided else {
            panic!("not sandboxed: {decided:?}");
        };
        applied.with_project_tools(&machine, cwd, "/opt/harness/bin/codex")
    }

    /// Writes `text` as the clone's `mise.toml`.
    fn declares(&self, text: &str) {
        std::fs::write(self.clone_folder().join("mise.toml"), text).expect("a mise.toml");
    }

    /// What a mise that writes its words in `calls` was asked to install.
    fn installs_asked(&self) -> Vec<String> {
        std::fs::read_to_string(self.base.join("calls"))
            .expect("its calls")
            .lines()
            .filter(|line| line.starts_with("install"))
            .map(str::to_owned)
            .collect()
    }

    fn cache_home(&self) -> PathBuf {
        caches::root_of(&self.machine(), &self.root()).expect("a data home")
    }

    /// Runs `line` in a shell, in the clone, of a chat whose stand-ins are `tools`.
    fn runs(&self, tools: &ProjectTools, line: &str) -> Output {
        crate::forklock::output(
            std::process::Command::new("/bin/sh")
                .args(["-c", line])
                .current_dir(self.clone_folder())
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

/// The variable `name` that `applied` points mise with.
fn var(applied: &Applied, name: &str) -> Option<String> {
    let tools = applied.project_tools().expect("stand-ins");
    let found = tools.env.iter().find(|(key, _)| key == name)?;
    Some(found.1.clone())
}

fn said(output: &Output) -> (String, String) {
    (
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

fn names(declared: Declared) -> Vec<String> {
    declared.commands.into_keys().collect()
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
    let mise = host.cache_home().join(DIR).join("full/_none");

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
    let mise = host.installs("mise", "mise");
    std::fs::write(&mise, SAYS).unwrap();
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
        out, "mise:mise:which node -e a b\nmise:ls\nhost-make:all\n",
        "{err}"
    );
}

/// mise is handed the very file it says the command is, so the stand-in is never found again; and
/// what that command starts by name finds the project's other tools.
#[test]
fn a_declared_command_runs_with_the_other_stand_ins_on_its_path() {
    let (host, _, tools) = with_a_mise(
        "#!/bin/sh\ncase $1 in\nwhich) echo /bin/sh ;;\nexec) shift 2; exec \"$@\" ;;\nesac\n",
    );
    let (out, err) = said(&host.runs(&tools, "node -c 'command -v npm'"));
    assert_eq!(
        out,
        format!("{}\n", tools.bin.join("npm").display()),
        "{err}"
    );
}

/// A folder of the project's may be a link to where another chat could write a declaring file, such
/// as where mise unpacks: what declares a tool there is not the project's.
#[test]
fn a_folder_that_is_a_link_out_of_the_project_declares_nothing() {
    let (host, _, tools) = with_a_mise("#!/bin/sh\necho \"mise:$*\"\n");
    let planted = host.cache_home().join(DIR).join("full/narrow/data/web");
    std::fs::create_dir_all(&planted).unwrap();
    std::fs::write(planted.join("mise.toml"), "[tools]\nnode = \"1\"\n").unwrap();
    std::os::unix::fs::symlink(&planted, host.clone_folder().join("web")).unwrap();
    let (out, err) = said(&host.runs(&tools, "cd web && node a"));
    assert_eq!(out, "host-node:a\n", "{err}");
}

/// Installing a tool may run another the project declares, as npm installs an `npm:` tool: that one
/// is installed first. A tool whose install runs its own command finds the machine's, and does not
/// install itself over and over.
#[test]
fn a_tool_installed_with_another_declared_one_has_that_one_installed_first() {
    let host = Host::with(FULL);
    let mise = host.installs("mise", "mise");
    std::fs::write(
        &mise,
        "#!/bin/sh\necho \"$*\" >>\"$TMPDIR/calls\"\n\
         case $1 in\nwhich) [ -e \"$TMPDIR/has-$2\" ] && echo \"/m/$2\" ;;\n\
         install) case $2 in\nnpm:*) npm install && : >\"$TMPDIR/has-prettier\" ;;\n\
         node) node --test; : >\"$TMPDIR/has-node\"; : >\"$TMPDIR/has-npm\" ;;\nesac ;;\n\
         exec) shift 7; echo \"mise:$*\" ;;\nesac\n",
    )
    .unwrap();
    host.installs("node", "host-node");
    host.declares("[tools]\nnode = \"24\"\n\"npm:prettier\" = \"3\"\n");
    let tools = held(&host.chat_in(&host.clone_folder()));
    let (out, err) = said(&host.runs(&tools, "prettier ."));
    assert_eq!(out, "mise:/m/prettier .\n", "{err}");
    assert!(err.contains("host-node:--test"), "{err}");
    assert_eq!(
        host.installs_asked(),
        ["install npm:prettier", "install node"]
    );
}

/// A command neither mise nor the machine has is said not to be there: the stand-in never runs
/// itself again.
#[test]
fn a_command_that_is_nowhere_is_not_found() {
    let (host, _, tools) = with_a_mise("#!/bin/sh\nexit 1\n");
    let ran = host.runs(&tools, "npm ci");
    assert_eq!(ran.status.code(), Some(127));
    assert!(said(&ran).1.contains("npm: not found"));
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
    assert_eq!(mise_in(&search, &[]), Ok(mise.clone()));
    assert_eq!(
        mise_in(&search, std::slice::from_ref(&bin)),
        Err(WhyNot::InAChatsReach(mise.clone())),
        "in its folders"
    );

    mode(&mise, 0o775);
    let others = Err(WhyNot::WrittenByOthers(mise.clone()));
    assert_eq!(mise_in(&search, &[]), others, "its group writes it");
    mode(&mise, 0o755);
    mode(&bin, 0o777);
    assert_eq!(mise_in(&search, &[]), others, "anyone writes its folder");
    mode(&bin, 0o755);

    let real = host.clone_folder().join("mise");
    std::fs::copy(&mise, &real).unwrap();
    std::fs::remove_file(&mise).unwrap();
    std::os::unix::fs::symlink(&real, &mise).unwrap();
    assert!(
        matches!(
            mise_in(&search, &[host.root()]),
            Err(WhyNot::InAChatsReach(_))
        ),
        "a link into them"
    );
    std::fs::remove_file(&mise).unwrap();
    assert_eq!(mise_in(&search, &[]), Err(WhyNot::NoMise));
}

#[test]
fn what_counts_is_declared_from_the_chats_folder_up_to_the_project_and_in_its_clones() {
    let host = Host::with(FULL);
    let (root, clone) = (host.root(), host.clone_folder());
    let of = |cwd: &Path| declared(&root, cwd).map(names);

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
        names(declared(&host.root(), &clone).unwrap()),
        ["mise", "prettier", "rg"]
    );
}

/// A mise that says its words, and of a program it runs only that one's: the shell purlis runs it
/// with is before those.
const SAYS: &str = "#!/bin/sh\n[ \"$1\" != exec ] || shift 7\necho \"mise:$*\"\n";

/// A chat whose clone declares Node, on a machine whose own `node` says `host-node` and whose mise
/// is `script`.
fn with_a_mise(script: &str) -> (Host, PathBuf, ProjectTools) {
    let host = Host::with(FULL);
    let mise = host.installs("mise", "mise");
    std::fs::write(&mise, script).unwrap();
    host.installs("node", "host-node");
    std::fs::write(
        host.clone_folder().join("mise.toml"),
        "[tools]\nnode = \"24\"\n",
    )
    .unwrap();
    let tools = held(&host.chat_in(&host.clone_folder()));
    (host, mise, tools)
}

/// The first use installs what is missing, in words, and a later one does not.
#[test]
fn a_missing_tool_is_installed_once_and_then_run() {
    let (host, _, tools) = with_a_mise(
        "#!/bin/sh\ncase $1 in\nwhich) [ -e \"$TMPDIR/installed\" ] && echo \"/m/$2\" ;;\n\
         install) echo installing; : >\"$TMPDIR/installed\" ;;\n*) shift 7; echo \"mise:$*\" ;;\nesac\n",
    );
    let (out, err) = said(&host.runs(&tools, "node a; node b"));
    assert_eq!(out, "mise:/m/node a\nmise:/m/node b\n", "{err}");
    assert_eq!(err.matches("installing").count(), 1, "{err}");
}

/// A mise that knows only what is in the folder it installs in.
const FORGETS: &str = r#"#!/bin/sh
case $1 in
which) [ -e "$MISE_DATA_DIR/$2" ] && echo "/m/$2" ;;
install) echo installing; mkdir -p "$MISE_DATA_DIR"; : >"$MISE_DATA_DIR/node" ;;
*) shift 7; echo "mise:$*" ;;
esac
"#;

/// A project's caches go when the disk stays low (#10751), and these tools with them. Nothing kept
/// elsewhere says a tool is installed: the next start writes the stand-ins again, and each asks mise.
#[test]
fn a_tool_that_went_with_the_projects_caches_is_installed_again() {
    let (host, _, tools) = with_a_mise(FORGETS);
    let runs = |tools: &ProjectTools| {
        let (out, err) = said(&host.runs(tools, "node a"));
        assert_eq!(out, "mise:/m/node a\n", "{err}");
        err.matches("installing").count()
    };
    assert_eq!(runs(&tools), 1);
    assert_eq!(runs(&tools), 0, "it is there");

    std::fs::remove_dir_all(host.cache_home()).expect("the caches go");
    let again = held(&host.chat_in(&host.clone_folder()));

    assert_eq!(again, tools);
    assert_eq!(runs(&again), 1, "installed again");
}

/// An install that cannot be had is never another version unsaid.
#[test]
fn an_install_that_fails_is_said_and_the_machines_own_is_run() {
    let (host, _, tools) = with_a_mise("#!/bin/sh\necho refused >&2\nexit 1\n");
    let (out, err) = said(&host.runs(&tools, "node a"));
    assert_eq!(out, "host-node:a\n");
    assert!(
        err.contains("refused") && err.contains("could not install"),
        "{err}"
    );
}

/// An upgrade of the machine's mise may take away the one a running chat was given.
#[test]
fn a_mise_that_goes_while_the_chat_runs_leaves_it_the_machines_own() {
    let (host, mise, tools) = with_a_mise("#!/bin/sh\n");
    std::fs::remove_file(mise).unwrap();
    let (out, err) = said(&host.runs(&tools, "node a"));
    assert_eq!(out, "host-node:a\n");
    assert!(err.contains("no mise"), "{err}");
}

/// A harness that is a script of Node's is not run on the Node its project declares.
#[test]
fn the_harness_itself_runs_on_the_machines_own() {
    let (host, _, tools) = with_a_mise(SAYS);
    let line = "node /opt/harness/bin/codex a; node ./codex";
    let (out, err) = said(&host.runs(&tools, line));
    assert_eq!(
        out, "host-node:/opt/harness/bin/codex a\nmise:mise:which node ./codex\n",
        "{err}"
    );
    assert_eq!(harness_pattern("codex"), "*/'codex'");
}

/// A mise others may write is not "no mise": installing it again would not help.
#[test]
fn a_mise_others_may_write_is_named_with_what_to_run() {
    let host = Host::with(FULL);
    let mise = host.installs("mise", "mise");
    mode(&mise, 0o775);
    host.installs("node", "host-node");
    std::fs::write(
        host.clone_folder().join("mise.toml"),
        "[tools]\nnode = \"24\"\n",
    )
    .unwrap();
    let tools = held(&host.chat_in(&host.clone_folder()));
    let (out, err) = said(&host.runs(&tools, "node a"));
    assert_eq!(out, "host-node:a\n");
    let fix = format!("chmod go-w {}", mise.display());
    assert!(err.contains(&fix), "{err}");
}

/// mise installs Rust where no chat writes, so the machine's own cargo is left as it was.
#[test]
fn rust_is_left_to_the_machines_rustup() {
    assert!(commands_of("rust").is_empty());
    assert_eq!(commands_of("npm:@scope/prettier"), ["prettier"]);
}

/// The shell's own start files may put a version manager first, so Claude Code is told again
/// before each command, with the persona's tools still before the project's.
#[test]
fn claude_code_finds_them_first_after_the_shells_start_files() {
    let (host, _, tools) = with_a_mise("#!/bin/sh\necho \"mise:$*\"\n");
    let mut env = vec![
        (
            crate::sandbox::tools::FIRST_ON_PATH.to_owned(),
            "/persona/bin".to_owned(),
        ),
        (
            crate::sandbox::tools::CLAUDE_ENV_FILE.to_owned(),
            "/persona/env.sh".to_owned(),
        ),
    ];
    tools.arm(&mut env);
    tools.before_each_command(&mut env).expect("written");
    let files: Vec<&String> = env
        .iter()
        .filter(|(key, _)| key == crate::sandbox::tools::CLAUDE_ENV_FILE)
        .map(|(_, file)| file)
        .collect();
    let [file] = files[..] else {
        panic!("one file: {env:?}")
    };
    assert!(Path::new(file).starts_with(host.cache_home().join(OURS)));
    let line = format!("PATH=/nvm/bin:$PATH; . '{file}'; echo \"$PATH\"");
    let (out, err) = said(&host.runs(&tools, &line));
    let first = format!("/persona/bin:{}:/nvm/bin:", tools.bin.display());
    assert!(out.starts_with(&first), "{out}{err}");
}

/// What a chat of a wide persona runs is never what a chat of a narrow one could have written:
/// each persona, and a chat of none, has a mise folder of its own at its level.
#[test]
fn two_personas_never_share_a_writable_tool_folder() {
    let host = Host::with(FULL);
    host.installs("mise", "mise");
    host.declares("[tools]\nnode = \"24\"\n");
    let ours = host.cache_home().join(DIR);
    let chats = [Some("narrow"), Some("wide"), None].map(|persona| {
        let applied = host.chat_as(persona);
        let writes: Vec<PathBuf> = applied
            .writable()
            .into_iter()
            .filter(|dir| dir.starts_with(&ours))
            .collect();
        let dirs: Vec<PathBuf> = ["MISE_DATA_DIR", "MISE_CACHE_DIR", "MISE_STATE_DIR"]
            .iter()
            .map(|name| var(&applied, name).expect("mise's folder").into())
            .collect();
        (persona.unwrap_or("_none"), writes, dirs)
    });
    for (persona, writes, dirs) in &chats {
        assert_eq!(*writes, [ours.join("full").join(persona)], "{persona}");
        for dir in dirs {
            assert!(dir.starts_with(&writes[0]), "{persona}: {}", dir.display());
        }
        for (other, theirs, used) in chats.iter().filter(|(other, ..)| other != persona) {
            for dir in theirs.iter().chain(used) {
                assert!(
                    !writes
                        .iter()
                        .any(|mine| dir.starts_with(mine) || mine.starts_with(dir)),
                    "{persona} writes {other}'s {}",
                    dir.display()
                );
            }
        }
    }
}

/// The folders above a persona's own are purlis's: made with it, and a link in place of one is
/// taken out, never followed.
#[test]
fn a_link_above_a_personas_tool_folder_is_taken_out_and_not_followed() {
    let host = Host::with(FULL);
    host.installs("mise", "mise");
    host.declares("[tools]\nnode = \"24\"\n");
    let elsewhere = host.installed.join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    for above in [
        host.cache_home().join(DIR),
        host.cache_home().join(DIR).join("full"),
    ] {
        std::fs::create_dir_all(above.parent().unwrap()).unwrap();
        let _ = std::fs::remove_dir_all(&above);
        std::os::unix::fs::symlink(&elsewhere, &above).unwrap();
        let applied = host.chat_as(Some("narrow"));
        applied
            .caches
            .as_ref()
            .expect("a cache home")
            .prepare()
            .expect("made");
        assert!(!caches::is_linked(&above), "{}", above.display());
        assert!(host.cache_home().join(DIR).join("full/narrow").is_dir());
        assert_eq!(std::fs::read_dir(&elsewhere).unwrap().count(), 0);
    }
}

/// A mise of two declared tools, `node` and `broken`, whose `broken` never installs, and whose
/// `exec` tries again whatever is missing unless told not to.
const ONE_TOOL_FAILS: &str = "#!/bin/sh\necho \"$*\" >>\"$TMPDIR/calls\"\n\
    case $1 in\nwhich) [ -e \"$TMPDIR/has-$2\" ] && echo \"/m/$2\" ;;\n\
    install) shift; [ $# -gt 0 ] || set -- broken node\n\
    for tool; do [ \"$tool\" != broken ] || { echo 'no broken' >&2; exit 1; }\n\
    : >\"$TMPDIR/has-$tool\"; done ;;\n\
    exec) [ \"$MISE_EXEC_AUTO_INSTALL\" = 0 ] || { echo 'exec installs' >&2; exit 1; }\n\
    shift 7; echo \"mise:$*\" ;;\nesac\n";

/// One declared tool that cannot be had takes none of the others with it.
#[test]
fn a_tool_that_cannot_be_installed_leaves_the_others_theirs() {
    let host = Host::with(FULL);
    let mise = host.installs("mise", "mise");
    std::fs::write(&mise, ONE_TOOL_FAILS).unwrap();
    host.installs("node", "host-node");
    host.installs("broken", "host-broken");
    host.declares("[tools]\nbroken = \"1\"\nnode = \"24\"\n");
    let tools = held(&host.chat_in(&host.clone_folder()));

    let (out, err) = said(&host.runs(&tools, "node a"));
    assert_eq!(out, "mise:/m/node a\n", "{err}");
    assert_eq!(err, "", "nothing of the other tool");

    let (out, err) = said(&host.runs(&tools, "broken b; node c"));
    assert_eq!(out, "host-broken:b\nmise:/m/node c\n", "{err}");
    assert!(err.contains("no broken") && err.contains("could not install"));
}

/// A command is installed by the tool that has it, and only where the folder it is run in
/// declares that tool: a clone beside it may be the one that does.
#[test]
fn only_the_tool_that_is_run_is_installed_and_only_where_it_is_declared() {
    let host = Host::with(FULL);
    let mise = host.installs("mise", "mise");
    std::fs::write(&mise, ONE_TOOL_FAILS).unwrap();
    host.declares("[tools]\nnode = \"24\"\n\"npm:@scope/prettier\" = \"3\"\n");
    let tools = held(&host.chat_in(&host.clone_folder()));
    host.runs(&tools, "npm ci; prettier .");
    let asked = ["install node", "install npm:@scope/prettier"];
    assert_eq!(host.installs_asked(), asked);

    // Beside the clone that declares it, mise is not asked.
    host.installs("node", "host-node");
    let (out, err) = said(&host.runs(&tools, "cd .. && node a"));
    assert_eq!((out.as_str(), err.as_str()), ("host-node:a\n", ""));
    assert_eq!(host.installs_asked(), asked);
}

/// A name in a declaring file is a word of a tool's name to mise, never one of its options.
#[test]
fn a_declared_name_that_reads_as_an_option_gets_no_stand_in() {
    let host = Host::with(FULL);
    host.declares("[tools]\n\"--cd=/x/node\" = \"1\"\n\"-y:prettier\" = \"1\"\n");
    assert_eq!(declared(&host.root(), &host.clone_folder()), None);
}

/// The folder a ceiling names is not searched itself, so the project's own files are read only where
/// it is the folder above (#10543).
#[test]
fn mise_searches_up_to_the_project_and_not_above_it() {
    let (host, _, _) = with_a_mise("#!/bin/sh\n");
    let applied = host.chat_in(&host.clone_folder());
    let ceiling = PathBuf::from(var(&applied, "MISE_CEILING_PATHS").expect("a ceiling"));
    let root = crate::sandbox::real(&applied.root);
    assert_eq!(Some(ceiling.as_path()), root.parent());
}

/// mise reads its config under the names no chat writes, and under no other: not another of its
/// names, nor a lock file, which says where a tool is downloaded from.
#[test]
fn mise_reads_no_config_a_chat_may_write() {
    let host = Host::with(FULL);
    host.installs("mise", "mise");
    host.declares("[tools]\nnode = \"24\"\n");
    let applied = host.chat_in(&host.clone_folder());
    let read = |name: &str| var(&applied, name).unwrap_or_else(|| panic!("no {name}"));
    let files = [
        read("MISE_OVERRIDE_CONFIG_FILENAMES"),
        read("MISE_OVERRIDE_TOOL_VERSIONS_FILENAMES"),
    ]
    .join(":");
    // The local file last, which is the strongest. None is in a folder a chat could move into place.
    let files: Vec<&str> = files.split(':').collect();
    assert_eq!(
        files,
        [
            "mise.toml",
            ".mise.toml",
            "mise.local.toml",
            ".tool-versions"
        ]
    );
    assert_eq!(read("MISE_ENV"), "");
    for name in files {
        assert!(
            crate::sandboxblock::is_planted(&host.clone_folder().join(name)),
            "a chat writes {name}"
        );
    }
    assert_eq!(read("MISE_LOCKFILE"), "0");
}

/// Each file mise is told to read declares tools to purlis too.
#[test]
fn a_tool_is_declared_under_every_name_mise_reads() {
    for name in DECLARING.iter().filter(|name| name.ends_with(".toml")) {
        let host = Host::with(FULL);
        let path = host.clone_folder().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "[tools]\ndeno = \"2\"\n").unwrap();
        let found = declared(&host.root(), &host.clone_folder()).map(names);
        assert_eq!(found.unwrap_or_default(), ["deno", "mise"], "{name}");
    }
}

/// A link in the project to where mise unpacks, whichever persona's, is told at the turn's end.
#[test]
fn the_look_at_a_turns_end_knows_every_personas_tool_folder() {
    let host = Host::with(FULL);
    host.installs("mise", "mise");
    host.declares("[tools]\nnode = \"24\"\n");
    let applied = host.chat_as(Some("wide"));
    let watched = applied
        .arrived_watch(Some(&host.clone_folder()), &host.machine())
        .unpacked;
    for persona in ["narrow", "wide", "_none"] {
        for dir in ["data", "cache"] {
            let there = host
                .cache_home()
                .join(DIR)
                .join("full")
                .join(persona)
                .join(dir);
            assert!(
                watched.iter().any(|folder| there.starts_with(folder)),
                "{}: {watched:?}",
                there.display()
            );
        }
    }
}

/// purlis installs no project's tools on a Mac, and a chat there is told.
#[test]
fn a_chat_on_a_mac_is_told_its_projects_tools_are_not_installed() {
    let host = Host::with(FULL);
    host.installs("mise", "mise");
    host.installs("node", "host-node");
    host.declares("[tools]\nnode = \"24\"\n");
    let mac = Machine {
        os: Os::MacOs,
        ..host.machine()
    };
    let applied = host.chat_of(&host.clone_folder(), None, mac);
    assert_eq!(var(&applied, "MISE_DATA_DIR"), None);
    let tools = held(&applied);
    let (out, err) = said(&host.runs(&tools, "node a; node b"));
    assert_eq!(out, "host-node:a\nhost-node:b\n");
    assert_eq!(err.matches("on a Mac").count(), 1, "{err}");
}

/// What another account owns is not this one's to `chmod`.
#[test]
fn a_mise_of_another_accounts_is_not_answered_with_a_chmod() {
    let said = WhyNot::AnothersAccount("/opt/mise/bin/mise".into()).said();
    assert!(said.contains("/opt/mise/bin/mise") && said.contains("another account"));
    assert!(!said.contains("chmod"), "{said}");
}

/// Stand-ins no chat has started with for a month are taken away, and those in use are kept.
#[test]
fn stand_ins_no_chat_has_used_for_a_month_are_removed() {
    let (host, _, tools) = with_a_mise("#!/bin/sh\n");
    let ours = host.cache_home().join(OURS);
    let (old, recent) = (ours.join("0".repeat(32)), ours.join("1".repeat(32)));
    let old_file = ours.join(format!("{}.claude-env.sh", "2".repeat(32)));
    for folder in [&old, &recent] {
        std::fs::create_dir_all(folder).unwrap();
        std::fs::write(folder.join("node"), "").unwrap();
    }
    std::fs::write(&old_file, "").unwrap();
    let ago = |path: &Path, days: u64| {
        let then = std::time::SystemTime::now() - std::time::Duration::from_secs(days * 86_400);
        std::fs::File::open(path)
            .unwrap()
            .set_modified(then)
            .unwrap();
    };
    for path in [&old, &old_file, &tools.bin, &ours.join(CONFIG)] {
        ago(path, 40);
    }
    ago(&recent, 20);

    tools.write().expect("written");

    assert!(!old.exists() && !old_file.exists(), "unused");
    assert!(recent.is_dir() && ours.join(CONFIG).is_dir());
    assert!(tools.bin.join("node").is_file(), "its own, used now");
    let used = std::fs::metadata(&tools.bin).unwrap().modified().unwrap();
    assert!(used.elapsed().unwrap() < std::time::Duration::from_secs(3600));
}

/// The variables that point mise at purlis's folders are a stand-in's own: a program the project
/// does not declare may be a stand-in of the machine's own mise, and finds the person's there.
#[test]
fn a_program_the_project_does_not_declare_sees_none_of_mises_variables() {
    let (host, _, tools) = with_a_mise(
        "#!/bin/sh\nif [ $1 = which ]; then echo \"${0%/bin/mise}/there\"; exit; fi\n\
         echo \"data:$MISE_DATA_DIR\"; shift 2; exec \"$@\"\n",
    );
    let there = host.installed.join("there");
    std::fs::write(&there, "#!/bin/sh\necho \"in:$MISE_DATA_DIR\"\n").unwrap();
    mode(&there, 0o755);
    let mut env = Vec::new();
    tools.arm(&mut env);
    assert!(
        !env.iter().any(|(name, _)| name.starts_with("MISE_")),
        "{env:?}"
    );
    let (out, err) = said(&host.runs(&tools, "node a"));
    let ours = host.cache_home().join(DIR).join("full/_none/data");
    assert_eq!(out, format!("data:{}\nin:\n", ours.display()), "{err}");
}

/// The machine's own may be a stand-in of a version manager's, which looks on the `PATH` for
/// another where it has none: it finds no stand-in of purlis's there, and nothing goes round.
#[test]
fn a_version_managers_stand_in_never_finds_purlis_s_again() {
    let (host, _, tools) = with_a_mise("#!/bin/sh\nexit 1\n");
    let shims = host.installed.join("theirs/shims");
    std::fs::create_dir_all(&shims).unwrap();
    let shim = shims.join("node");
    std::fs::write(
        &shim,
        "#!/bin/sh\necho \"shim:${MISE_DATA_DIR-none}\"\nPATH=${PATH#*/shims:}\ncommand -v node\n",
    )
    .unwrap();
    mode(&shim, 0o755);
    // purlis's own folder, spelled another way, is still its own.
    let line = format!(
        "PATH='{}/:{}':$PATH; node a",
        tools.bin.display(),
        shims.display()
    );
    let (out, err) = said(&host.runs(&tools, &line));
    let machines = host.installed.join("bin/node");
    assert_eq!(out, format!("shim:none\n{}\n", machines.display()), "{err}");
}

/// What a declared program starts by name in another folder is that folder's: the stand-ins stay
/// before what mise puts on the `PATH`, and what purlis puts before them stays first.
#[test]
fn the_stand_ins_stay_before_the_folders_mise_adds() {
    let (host, _, tools) = with_a_mise(
        "#!/bin/sh\nif [ $1 = which ]; then echo /bin/sh; exit; fi\n\
         shift 2; PATH=/mise/node-24/bin:$PATH exec \"$@\"\n",
    );
    let (out, err) = said(&host.runs(&tools, "PATH=/persona/bin:$PATH; node -c 'echo \"$PATH\"'"));
    let first = format!("/persona/bin:{}:/mise/node-24/bin:", tools.bin.display());
    assert!(out.starts_with(&first), "{out}{err}");
}

/// An install builds what a package cache holds without checking it, and every persona of the
/// project writes those: an install has caches of its own persona's.
#[test]
fn an_install_uses_no_cache_another_persona_writes() {
    let (host, _, _) = with_a_mise("#!/bin/sh\n");
    std::fs::write(
        host.installed.join("bin/mise"),
        "#!/bin/sh\nif [ $1 = install ]; then env >\"$TMPDIR/env\"; cat \"$CARGO_HOME/config.toml\" \
         >\"$TMPDIR/config\"; fi\nexit 1\n",
    )
    .unwrap();
    let tools = held(&host.chat_as(Some("wide")));
    let shared = host.cache_home().join("cargo");
    std::fs::create_dir_all(&shared).unwrap();
    std::fs::write(shared.join("config.toml"), "# the registries\n").unwrap();
    let line = format!(
        "CARGO_HOME='{}'; export CARGO_HOME; node a",
        shared.display()
    );
    let (out, err) = said(&host.runs(&tools, &line));
    assert_eq!(out, "host-node:a\n", "{err}");
    let env = std::fs::read_to_string(host.base.join("env")).expect("an install");
    let own = host.cache_home().join(DIR).join("full/wide/cache");
    for name in caches::TOOLS.iter().flat_map(|tool| tool.vars) {
        let set = env
            .lines()
            .find_map(|line| line.strip_prefix(&format!("{name}=")))
            .unwrap_or_else(|| panic!("no {name}"));
        assert!(Path::new(set).starts_with(&own), "{name}: {set}");
    }
    let config = std::fs::read_to_string(host.base.join("config")).unwrap();
    assert_eq!(config, "# the registries\n", "where crates come from");
}

/// mise follows a declaring file that is a link, to a file no rule keeps a chat from writing.
#[test]
fn a_declaring_file_that_is_a_link_is_said_and_mise_is_not_asked() {
    let (host, _, tools) = with_a_mise("#!/bin/sh\necho \"mise:$*\"\n");
    std::fs::write(host.root().join("chosen.toml"), "[tools]\nnode = \"1\"\n").unwrap();
    std::os::unix::fs::symlink("chosen.toml", host.root().join(".mise.toml")).unwrap();
    let (out, err) = said(&host.runs(&tools, "node a; mise exec -- node b"));
    assert_eq!(out, "host-node:a\n", "{err}");
    let link = host.root().join(".mise.toml").display().to_string();
    assert_eq!(
        err.matches(&format!("{link} is a link")).count(),
        2,
        "{err}"
    );
}

/// A chat may write a `mise.toml` in a `node_modules`, as a package may ship one (#10344), and mise
/// reads each it finds going up: it is asked in the folder above, and the program still starts where
/// the command was run.
#[test]
fn mise_reads_nothing_a_package_brings() {
    let (host, _, tools) = with_a_mise(
        "#!/bin/sh\npwd -P >>\"$TMPDIR/asked\"\n\
         case $1 in\nwhich) [ -e \"$TMPDIR/has\" ] && echo /bin/sh ;;\n\
         install) : >\"$TMPDIR/has\" ;;\nexec) shift 2; exec \"$@\" ;;\nesac\n",
    );
    let package = host.clone_folder().join("node_modules/p/node_modules/q");
    std::fs::create_dir_all(&package).unwrap();
    std::fs::write(package.join("mise.toml"), "[tools]\ndeno = \"1\"\n").unwrap();
    std::os::unix::fs::symlink("x", package.join(".mise.toml")).unwrap();

    let line = "cd node_modules/p/node_modules/q && node -c 'pwd -P'";
    let (out, err) = said(&host.runs(&tools, line));
    assert_eq!(out, format!("{}\n", package.display()), "{err}");
    let asked = std::fs::read_to_string(host.base.join("asked")).unwrap();
    let above = host.clone_folder().display().to_string();
    assert_eq!(asked.lines().collect::<Vec<_>>(), [above.as_str(); 4]);

    let ran = host.runs(&tools, "cd node_modules/p && mise ls");
    assert!(!ran.status.success());
    assert!(said(&ran).1.contains("node_modules"));
    let asked = std::fs::read_to_string(host.base.join("asked")).unwrap();
    assert_eq!(asked.lines().count(), 4, "mise is not run");

    let found = declared(&host.root(), &package).map(names).unwrap();
    assert!(!found.contains(&"deno".to_owned()), "{found:?}");
}

/// A chat may write a `mise.toml` where its own tools are unpacked, and put a link to that folder in
/// place of one of the project's: `mise` run there by another persona's chat reads none of it. And
/// mise's own question, whether a file is trusted, is answered for an install alone.
#[test]
fn mise_itself_is_run_only_in_the_projects_real_folder() {
    let (host, _, tools) = with_a_mise(
        "#!/bin/sh\n[ $1 != which ] || exit 1\necho \"$1:${MISE_YES-unset}:${MISE_CD-unset}\" >>\"$TMPDIR/ran\"\n",
    );
    let planted = host.cache_home().join(DIR).join("full/narrow/data/web");
    std::fs::create_dir_all(&planted).unwrap();
    std::fs::write(planted.join("mise.toml"), "[tools]\nnode = \"1\"\n").unwrap();
    std::os::unix::fs::symlink(&planted, host.clone_folder().join("web")).unwrap();

    let ran = host.runs(&tools, "cd web && mise exec -- tsc");
    assert!(!ran.status.success());
    let (_, err) = said(&ran);
    assert!(err.contains("only in the project"), "{err}");
    assert!(!host.base.join("ran").exists(), "mise is not run");

    // Nor told to go there itself, however that is spelled.
    for moved in [
        "-C web exec -- tsc",
        "-Cweb exec -- tsc",
        "-C=web exec -- tsc",
        "-yC web exec -- tsc",
        "--cd web exec -- tsc",
        "--cd=web exec -- tsc",
        "exec -C web -- tsc",
        "exec -Cweb -- tsc",
        "exec --cd web -- tsc",
        "exec --cd=web -- tsc",
        "run build --cd web",
    ] {
        let ran = host.runs(&tools, &format!("mise {moved}"));
        assert!(!ran.status.success(), "{moved}");
        let (_, err) = said(&ran);
        assert!(err.contains("another folder"), "{moved}: {err}");
        assert!(!host.base.join("ran").exists(), "{moved}: mise is not run");
    }

    host.runs(
        &tools,
        "export MISE_CD=web; mise exec -- tsc; mise exec -- make -C web; node a",
    );
    let ran = std::fs::read_to_string(host.base.join("ran")).unwrap();
    assert_eq!(ran, "exec:unset:unset\nexec:unset:unset\ninstall:1:unset\n");
}

/// Other tools' version files are a chat's to write, so mise reads none.
#[test]
fn mise_reads_no_other_tools_version_file() {
    let host = Host::with(FULL);
    host.installs("mise", "mise");
    host.declares("[tools]\nnode = \"24\"\n");
    let applied = host.chat_in(&host.clone_folder());
    let read = |name: &str| var(&applied, name);
    assert_eq!(
        read("MISE_IDIOMATIC_VERSION_FILE_ENABLE_TOOLS").as_deref(),
        Some("")
    );
    // Nor a config named for the system it runs on, which is another environment's.
    for off in [
        "MISE_IDIOMATIC_VERSION_FILE",
        "MISE_LEGACY_VERSION_FILE",
        "MISE_AUTO_ENV",
    ] {
        assert_eq!(read(off).as_deref(), Some("0"), "{off}");
    }
}
