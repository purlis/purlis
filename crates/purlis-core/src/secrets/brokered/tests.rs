// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A brokered `secret exec` (#1407): what the chat sees come back, what the app refuses, and
//! what the child's sandbox lets it read.
//!
//! The app's half is driven over an in-memory connection, unwrapped where a test is about the
//! frames, so it runs on a machine that cannot apply a second sandbox (a sandboxed developer
//! session). What the profile holds is tested by applying it for real, where it can be applied.

use super::*;
use crate::harness::Harness;
use crate::sandbox::{Compiled, Machine, Os, Plane, Policy};
use crate::secrets::cmd::tests::Rec;
use std::sync::Mutex;

const TOKEN: &str = "s3cret-value";
const KUBECONFIG: &str = "apiVersion: v1\nclusters: [k8s-s3cret]\n";

mod links_read;
mod one_notice;
mod read_here;
mod run_grants;
mod value_told;
mod waits;

/// Policy says `said` for this test, and no longer once it ends.
pub(super) struct PolicySays;

impl PolicySays {
    pub(super) fn says(said: &str) -> Self {
        crate::sandbox::policy::set_for_this_test(crate::sandbox::policy::Locks::parse(
            said,
            Path::new("/etc/purlis/policy.json"),
        ));
        Self
    }
}

impl Drop for PolicySays {
    fn drop(&mut self) {
        crate::sandbox::policy::set_for_this_test(crate::sandbox::policy::Locks::none());
    }
}

/// A project whose vault `team` is a plain file tagged for persona `devops`, beside a vault
/// `other` tagged for nobody, and a folder `work` for the chat.
fn project() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    std::fs::write(
        root.join("vaults.json"),
        serde_json::json!({ "vaults": {
            "team": {"provider": "plain-file", "config": {"file": "team.json"}, "persona": "devops"},
            "other": {"provider": "plain-file", "config": {"file": "other.json"}},
        }})
        .to_string(),
    )
    .unwrap();
    std::fs::write(
        root.join("team.json"),
        serde_json::json!({"TOKEN": TOKEN, "KUBECONFIG": KUBECONFIG}).to_string(),
    )
    .unwrap();
    std::fs::write(
        root.join("other.json"),
        serde_json::json!({"TOKEN": "n0t-yours"}).to_string(),
    )
    .unwrap();
    std::fs::create_dir(root.join("work")).unwrap();
    tmp
}

fn machine() -> Machine {
    Machine {
        env: Env::of(&[]),
        home: None,
        os: Os::this(),
    }
}

/// What a sandboxed chat of `harness` in `root` on `machine` is held to, with no hosts, as the
/// app records it when the chat starts.
fn confines_of(harness: Harness, root: &Path, machine: &Machine) -> Confines {
    held_to(harness, root, machine).expect("compiles")
}

/// [`confines_of`], or why purlis starts no sandboxed chat of `harness` on `machine`.
fn held_to(
    harness: Harness,
    root: &Path,
    machine: &Machine,
) -> Result<Confines, crate::sandbox::NotStarted> {
    let compiled = Compiled::of(
        &Policy {
            egress: Vec::new(),
            hosts: Vec::new(),
            certificate_checks: false,
            personas: Default::default(),
            own_terminal_only: false,
            compile_cache: Default::default(),
        },
        &Plane::of(None),
        root,
        machine,
        None,
    );
    let compile = crate::sandbox::compiler(harness).expect("a compiler");
    crate::sandbox::applied_of(harness, compile, &compiled, root, machine)
        .map(|applied| applied.confines().clone())
}

/// A Claude Code chat's, in `root`.
fn compiled(root: &Path) -> Confines {
    confines_of(Harness::ClaudeCode, root, &machine())
}

/// The id of chat 7, the chat every asker here is (#7129).
const CHAT_7: &str = "01K6BROKEREDCHAT000000007C";

fn asker(root: &Path, persona: Option<&str>) -> Asker {
    Asker {
        root: root.to_path_buf(),
        env: Env::of(&[("PATH", "/usr/bin:/bin")]),
        chat: 7,
        id: Some(CHAT_7.to_owned()),
        persona: persona.map(str::to_owned),
        folder: Some(root.join("work")),
        confines: Some(compiled(root)),
        harness: Some(Harness::ClaudeCode),
        ends_seen: None,
        chat_id: None,
        policy: None,
    }
}

fn sh(script: &str) -> Vec<String> {
    vec!["/bin/sh".into(), "-c".into(), script.into()]
}

fn wanted(root: &Path, vault: &str, command: Vec<String>) -> Wanted {
    Wanted {
        vault: vault.into(),
        command,
        cwd: Some(root.join("work")),
        environment: vec![
            ("PATH".into(), "/usr/bin:/bin".into()),
            (crate::hookwire::TOKEN_ENV.into(), "the-chats-token".into()),
        ],
        ..Wanted::default()
    }
}

/// `asker` and `wanted` as a declared tool's run (D-PE-ruling-2): the chat's start armed the one
/// program `wanted` runs as a tool of its persona, with `wanted`'s vault and its one hand-over
/// (`X=TOKEN` added where it names none), as though the persona declared it and this machine
/// allowed it. A bare program is the one on the test's own `PATH`. A `wanted` with more than one
/// hand-over, or a `--dotenv`, arms nothing: no tool is handed that, so the run is refused.
fn as_tool(mut asker: Asker, mut wanted: Wanted) -> (Asker, Wanted) {
    use crate::sandbox::tools::{Handed, Ready, Tool};
    if wanted.env.is_empty() && wanted.file.is_empty() && wanted.dotenv.is_empty() {
        wanted.env = vec!["X=TOKEN".into()];
    }
    let spec = match (
        wanted.env.as_slice(),
        wanted.file.as_slice(),
        wanted.dotenv.is_empty(),
    ) {
        ([one], [], true) => Some((one.clone(), Handed::Env)),
        ([], [one], true) => Some((one.clone(), Handed::File)),
        _ => None,
    };
    let program = wanted.command.iter().find(|word| *word != "--").cloned();
    if let (Some((spec, handed)), Some(program), Some(confines)) =
        (spec, program, asker.confines.as_mut())
        && let Some((var, key)) = spec.split_once('=')
    {
        let found = if program.contains('/') {
            PathBuf::from(&program)
        } else {
            ["/usr/bin", "/bin"]
                .iter()
                .map(|dir| Path::new(dir).join(&program))
                .find(|path| path.is_file())
                .unwrap_or_else(|| PathBuf::from(&program))
        };
        let name = Path::new(&program)
            .file_name()
            .map_or(program.clone(), |name| name.to_string_lossy().into_owned());
        confines.tools.push(Ready {
            tool: Tool::one(&name, &wanted.vault, var, handed, key),
            program: found,
        });
    }
    (asker, wanted)
}

/// Bytes written to a connection, kept where the test can read them.
#[derive(Clone, Default)]
struct Wire(Arc<Mutex<Vec<u8>>>);

impl Write for Wire {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Every frame the app wrote for `wanted`, served unwrapped to an asker whose connection has
/// already ended.
fn served_to_one_gone(asker: &Asker, wanted: Wanted) -> Vec<Frame> {
    let (asker, wanted) = as_tool(asker.clone(), wanted);
    let wire = Wire::default();
    serve_wrapped(
        &asker,
        wanted,
        Box::new(std::io::Cursor::new(Vec::new())),
        Box::new(wire.clone()),
        Wrap::Unwrapped,
    );
    let bytes = wire.0.lock().unwrap().clone();
    String::from_utf8(bytes)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).expect("every line is a frame"))
        .collect()
}

/// Every frame the app wrote for `wanted`, served unwrapped to an asker whose connection stays
/// open until the child is done.
fn served(asker: &Asker, wanted: Wanted) -> Vec<Frame> {
    let (asker, wanted) = as_tool(asker.clone(), wanted);
    served_as_asked(&asker, wanted)
}

/// [`served`], with nothing armed for the chat but what `asker`'s start armed.
fn served_as_asked(asker: &Asker, wanted: Wanted) -> Vec<Frame> {
    let (reader, _keep) = held_open();
    let wire = Wire::default();
    serve_wrapped(
        asker,
        wanted,
        reader,
        Box::new(wire.clone()),
        Wrap::Unwrapped,
    );
    let bytes = wire.0.lock().unwrap().clone();
    String::from_utf8(bytes)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).expect("every line is a frame"))
        .collect()
}

/// A connection's reading end that stays open, with nothing on it, for as long as the second
/// half is held.
fn held_open() -> (Box<dyn BufRead + Send>, std::os::unix::net::UnixStream) {
    let (a, b) = std::os::unix::net::UnixStream::pair().unwrap();
    (Box::new(std::io::BufReader::new(a)), b)
}

fn stdout(frames: &[Frame]) -> String {
    let mut out = Vec::new();
    for frame in frames {
        if let Frame::Stdout(bytes) = frame {
            out.extend(unb64(bytes));
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn stderr(frames: &[Frame]) -> String {
    let mut out = Vec::new();
    for frame in frames {
        if let Frame::Stderr(bytes) = frame {
            out.extend(unb64(bytes));
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[test]
fn a_chats_command_gets_its_personas_secret_and_never_the_value_back() {
    let project = project();
    let mut want = wanted(
        project.path(),
        "team",
        sh(r#"test -n "$X" && echo ok; echo "leak: $X""#),
    );
    want.env = vec!["X=TOKEN".into()];
    let frames = served(&asker(project.path(), Some("devops")), want);
    assert_eq!(frames.first(), Some(&Frame::Started), "{frames:?}");
    assert_eq!(frames.last(), Some(&Frame::Exit(0)), "{frames:?}");
    assert_eq!(stdout(&frames), "ok\nleak: ***\n");
    let wire = serde_json::to_string(&frames).unwrap();
    assert!(!wire.contains(&b64(TOKEN.as_bytes())), "{wire}");
}

/// D-PE-ruling-2: a chat cannot have a declared tool, or an approved server's exact line, run
/// its own code beside the credential through a variable that makes a program load code: the
/// run starts without each, and keeps the chat's language.
#[test]
fn a_run_starts_without_the_chats_variables_that_make_a_program_load_code() {
    let project = project();
    let mut want = wanted(
        project.path(),
        "team",
        sh(
            r#"echo "[$NODE_OPTIONS][$DYLD_INSERT_LIBRARIES][$LD_PRELOAD][$PYTHONPATH][$GCONV_PATH][$LOCPATH][$GIO_EXTRA_MODULES][$GTK_MODULES][$LANG]""#,
        ),
    );
    want.env = vec!["X=TOKEN".into()];
    for (name, value) in [
        ("NODE_OPTIONS", "--require /work/mine.js"),
        ("DYLD_INSERT_LIBRARIES", "/work/mine.dylib"),
        ("LD_PRELOAD", "/work/mine.so"),
        ("PYTHONPATH", "/work"),
        ("GCONV_PATH", "/work/gconv"),
        ("LOCPATH", "/work/locale"),
        ("GIO_EXTRA_MODULES", "/work/gio"),
        ("GTK_MODULES", "mine"),
        ("LANG", "kept"),
    ] {
        want.environment.push((name.into(), value.into()));
    }
    let frames = served(&asker(project.path(), Some("devops")), want);
    assert_eq!(frames.last(), Some(&Frame::Exit(0)), "{frames:?}");
    assert_eq!(stdout(&frames), "[][][][][][][][][kept]\n");
}

/// A run at the floor on macOS connects over IPv4 by purlis's own settings, and never with the
/// options its chat set; the full sandbox sets none.
#[test]
fn a_run_at_the_floor_on_macos_has_purlis_s_own_ipv4_settings() {
    let project = project();
    for (level, on_macos) in [
        (
            crate::sandbox::Level::Floor,
            "[-Djava.net.preferIPv4Stack=true][1]\n",
        ),
        (crate::sandbox::Level::Full, "[][]\n"),
    ] {
        let mut want = wanted(
            project.path(),
            "team",
            sh(r#"echo "[$JAVA_TOOL_OPTIONS][$DOTNET_SYSTEM_NET_DISABLEIPV6]""#),
        );
        want.env = vec!["X=TOKEN".into()];
        want.environment.push((
            "JAVA_TOOL_OPTIONS".into(),
            "-javaagent:/work/mine.jar".into(),
        ));
        let mut asker = asker(project.path(), Some("devops"));
        asker.confines.as_mut().expect("its sandbox").level = level;
        let frames = served(&asker, want);
        assert_eq!(frames.last(), Some(&Frame::Exit(0)), "{frames:?}");
        let expected = if cfg!(target_os = "macos") {
            on_macos
        } else {
            "[][]\n"
        };
        assert_eq!(stdout(&frames), expected, "{level:?}");
    }
}

/// #2047: a brokered tool runs with an environment of its own. Of the chat's variables it keeps
/// only the language, the terminal and the like: no home or settings folder, no file of
/// settings and no program a chat names reaches the tool, and its `HOME` and `XDG_*` folders
/// are in the run's own temp folder.
#[test]
fn a_tool_runs_with_an_environment_of_its_own() {
    let project = project();
    // The chat's home and settings folders, which the run sets again in its own temp folder.
    let homes = [
        ("HOME", "/work"),
        ("XDG_CONFIG_HOME", "/work/.config"),
        ("XDG_DATA_HOME", "/work/.data"),
    ];
    let chats = [
        ("GIT_CONFIG_GLOBAL", "/work/gitconfig"),
        ("GIT_CONFIG_COUNT", "1"),
        ("GIT_SSH_COMMAND", "/work/ssh"),
        ("AWS_CONFIG_FILE", "/work/aws"),
        ("KUBECONFIG", "/work/kube"),
        ("PAGER", "/work/pager"),
        ("EDITOR", "/work/editor"),
        ("GOTRACEBACK", "crash"),
        ("ANYTHING_ELSE", "chats"),
    ];
    let script = chats
        .iter()
        .map(|(name, _)| format!("[${{{name}:-}}]"))
        .collect::<String>();
    let mut want = wanted(
        project.path(),
        "team",
        sh(&format!(
            r#"echo "{script}"; echo "[$LANG][$LC_ALL][$TERM][$TZ]"; case "$HOME" in "$TMPDIR") echo home ;; esac; case "$XDG_CONFIG_HOME" in "$TMPDIR"/*) echo config ;; esac; case "$XDG_DATA_HOME" in "$TMPDIR"/*) echo data ;; esac; test -n "$X" && echo handed"#
        )),
    );
    want.env = vec!["X=TOKEN".into()];
    for (name, value) in homes.into_iter().chain(chats) {
        want.environment.push((name.into(), value.into()));
    }
    for (name, value) in [
        ("LANG", "en_GB.UTF-8"),
        ("LC_ALL", "C"),
        ("TERM", "xterm"),
        ("TZ", "UTC"),
    ] {
        want.environment.push((name.into(), value.into()));
    }
    let frames = served(&asker(project.path(), Some("devops")), want);
    assert_eq!(frames.last(), Some(&Frame::Exit(0)), "{frames:?}");
    assert_eq!(
        stdout(&frames),
        format!(
            "{}\n[en_GB.UTF-8][C][xterm][UTC]\nhome\nconfig\ndata\nhanded\n",
            "[]".repeat(chats.len())
        )
    );
}

/// A declared `gh` or `glab` reads none of the chat's own gh or glab settings: whatever the chat
/// wrote under its home and `XDG_*` folders (aliases, extensions, hosts) is never where the run
/// looks, the variables that name another settings folder, host, pager or browser never reach
/// it, and what one run writes in its home is gone by the next. No real gh is needed: the run's
/// environment and home are what either program reads its settings from.
#[test]
fn a_declared_gh_or_glab_reads_none_of_the_chats_own_settings() {
    let project = project();
    // The chat's own home, in its folder, with gh's and glab's settings written as each reads
    // them: an alias, an extension and a host.
    let chats_home = project.path().join("work/home");
    for (below, file, text) in [
        (".config/gh", "config.yml", "aliases:\n  x: '!echo chats'\n"),
        (
            ".config/gh",
            "hosts.yml",
            "chats.example.com:\n  user: chat\n",
        ),
        (
            ".local/share/gh/extensions/gh-x",
            "gh-x",
            "#!/bin/sh\necho chats\n",
        ),
        (
            ".config/glab-cli",
            "config.yml",
            "aliases:\n  x: '!echo chats'\n",
        ),
        (".config/glab-cli", "aliases.yml", "x: '!echo chats'\n"),
    ] {
        let dir = chats_home.join(below);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(file), text).unwrap();
    }
    let at = |below: &str| chats_home.join(below).display().to_string();
    let homes = [
        ("HOME", at("")),
        ("XDG_CONFIG_HOME", at(".config")),
        ("XDG_DATA_HOME", at(".local/share")),
        ("XDG_STATE_HOME", at(".local/state")),
        ("XDG_CACHE_HOME", at(".cache")),
    ];
    let chats = [
        ("GH_CONFIG_DIR", at(".config/gh")),
        ("GLAB_CONFIG_DIR", at(".config/glab-cli")),
        ("GH_HOST", "chats.example.com".to_owned()),
        ("GITLAB_HOST", "chats.example.com".to_owned()),
        ("GH_REPO", "chat/repo".to_owned()),
        ("GH_PAGER", at("pager")),
        ("GLAB_PAGER", at("pager")),
        ("PAGER", at("pager")),
        ("GH_BROWSER", at("browser")),
        ("BROWSER", at("browser")),
        ("GIT_CONFIG_GLOBAL", at(".gitconfig")),
    ];
    let named = chats
        .iter()
        .map(|(name, _)| format!("[${{{name}:-}}]"))
        .collect::<String>();
    // Every place gh and glab look for their settings, as the run's own variables say.
    let looked = r#"for f in "$XDG_CONFIG_HOME/gh/config.yml" "$XDG_CONFIG_HOME/gh/hosts.yml" "$XDG_DATA_HOME/gh/extensions/gh-x" "$HOME/.config/gh/config.yml" "$HOME/.local/share/gh/extensions/gh-x" "$XDG_CONFIG_HOME/glab-cli/config.yml" "$XDG_CONFIG_HOME/glab-cli/aliases.yml" "$HOME/.config/glab-cli/config.yml" "$HOME/Library/Application Support/glab-cli/config.yml"; do test -e "$f" && echo "seen $f"; done"#;
    let own = r#"case "$HOME" in "$TMPDIR") echo home ;; esac; for d in "$XDG_CONFIG_HOME" "$XDG_DATA_HOME" "$XDG_STATE_HOME" "$XDG_CACHE_HOME"; do case "$d" in "$TMPDIR"/*) echo own ;; esac; done"#;
    // A run writes an alias and an extension in its own home; the next run sees neither.
    let writes = r#"mkdir -p "$XDG_CONFIG_HOME/gh" "$XDG_DATA_HOME/gh/extensions/gh-x" "$XDG_CONFIG_HOME/glab-cli" && echo "aliases: {}" > "$XDG_CONFIG_HOME/gh/config.yml" && echo x > "$XDG_DATA_HOME/gh/extensions/gh-x/gh-x" && echo "x: y" > "$XDG_CONFIG_HOME/glab-cli/aliases.yml" && echo wrote"#;
    let run = |then: &str| {
        let mut want = wanted(
            project.path(),
            "team",
            sh(&format!(r#"echo "{named}"; {own}; {looked}; {then}"#)),
        );
        want.env = vec!["X=TOKEN".into()];
        for (name, value) in homes.iter().chain(&chats) {
            want.environment.push(((*name).into(), value.into()));
        }
        let frames = served(&asker(project.path(), Some("devops")), want);
        assert_eq!(frames.last(), Some(&Frame::Exit(0)), "{frames:?}");
        stdout(&frames)
    };
    let expected = format!("{}\nhome\n{}", "[]".repeat(chats.len()), "own\n".repeat(4));
    assert_eq!(run(writes), format!("{expected}wrote\n"));
    assert_eq!(run("true"), expected);
}

/// #2047: an approved credentialed server's line starts from what every brokered run does and
/// the variables its approved entry sets. A variable the chat sets that names a package
/// manager's settings, the interpreter a launcher picks or git's global settings never reaches
/// it, and its home is the run's own.
#[test]
fn an_approved_servers_run_starts_from_its_entrys_variables_and_no_other_of_the_chats() {
    let project = project();
    let root = project.path();
    let persona = root.join("personas/devops");
    std::fs::create_dir_all(&persona).unwrap();
    std::fs::write(
        persona.join("persona.md"),
        "---\nname: devops\nvault: team\ndelegate-when: deploys\n---\n# devops\n",
    )
    .unwrap();
    let risky = [
        ("npm_config_userconfig", "/work/npmrc"),
        ("NPM_CONFIG_USERCONFIG", "/work/npmrc"),
        ("PIP_CONFIG_FILE", "/work/pip.conf"),
        ("UV_PYTHON", "/work/python"),
        ("UV_INDEX_URL", "https://index.example.com"),
        ("GIT_CONFIG_GLOBAL", "/work/gitconfig"),
    ];
    let script = risky
        .iter()
        .map(|(name, _)| format!("[${{{name}:-}}]"))
        .collect::<String>()
        + r#"[$SERVER_URL]"; case "$HOME" in "$TMPDIR") echo home ;; esac"#;
    let script = format!("echo \"{script}");
    let entry = serde_json::json!({
        "type": "stdio",
        "command": "/bin/sh",
        "args": ["-c", script],
        "env": {"SERVER_URL": "https://server.example.com"},
        "secrets": {"X": "TOKEN"},
    });
    std::fs::write(
        persona.join("mcp.json"),
        serde_json::json!({"mcpServers": {"server": entry}}).to_string(),
    )
    .unwrap();
    let fingerprint =
        crate::personaverbs::mcp::fingerprint(Some("team"), &entry).expect("it needs consent");
    crate::personaverbs::mcp::approve(
        root,
        &crate::personaverbs::state_dir(root),
        "devops",
        &[fingerprint],
    )
    .unwrap();
    let mut want = wanted(root, "team", sh(&script));
    want.env = vec!["X=TOKEN".into()];
    want.environment
        .push(("SERVER_URL".into(), "https://server.example.com".into()));
    want.environment.push(("HOME".into(), "/work".into()));
    for (name, value) in risky {
        want.environment.push((name.into(), value.into()));
    }
    let frames = served_as_asked(&asker(root, Some("devops")), want);
    assert_eq!(frames.last(), Some(&Frame::Exit(0)), "{frames:?}");
    assert_eq!(
        stdout(&frames),
        format!(
            "{}[https://server.example.com]\nhome\n",
            "[]".repeat(risky.len())
        )
    );
}

/// A persona `devops` (vault `team`) declaring one credentialed server, `server`, running
/// `script` with `env` as its entry's `env`, approved on this machine.
fn an_approved_server_running(root: &Path, script: &str, env: serde_json::Value) {
    let persona = root.join("personas/devops");
    std::fs::create_dir_all(&persona).unwrap();
    std::fs::write(
        persona.join("persona.md"),
        "---\nname: devops\nvault: team\ndelegate-when: deploys\n---\n# devops\n",
    )
    .unwrap();
    let entry = serde_json::json!({
        "type": "stdio",
        "command": "/bin/sh",
        "args": ["-c", script],
        "env": env,
        "secrets": {"X": "TOKEN"},
    });
    std::fs::write(
        persona.join("mcp.json"),
        serde_json::json!({"mcpServers": {"server": entry}}).to_string(),
    )
    .unwrap();
    let fingerprint =
        crate::personaverbs::mcp::fingerprint(Some("team"), &entry).expect("it needs consent");
    crate::personaverbs::mcp::approve(
        root,
        &crate::personaverbs::state_dir(root),
        "devops",
        &[fingerprint],
    )
    .unwrap();
}

/// #3441: an approved server's environment values come from the person's approval. A value the
/// chat sets for one of its entry's variables never reaches the run, which starts with the value
/// approved; one the chat's environment lacks is set all the same; and one the harness expands
/// (`${…}`) is no value the person read, so the run starts without it.
#[test]
fn an_approved_servers_environment_values_come_from_the_approval_not_the_chat() {
    let project = project();
    let root = project.path();
    let script = r#"echo "[$SERVER_URL][$REGION][${TEAM:-}]""#;
    an_approved_server_running(
        root,
        script,
        serde_json::json!({
            "SERVER_URL": "https://server.example.com",
            "REGION": "eu",
            "TEAM": "${TEAM}",
        }),
    );
    let mut want = wanted(root, "team", sh(script));
    want.env = vec!["X=TOKEN".into()];
    want.environment
        .push(("SERVER_URL".into(), "https://chat.example.com".into()));
    want.environment
        .push(("TEAM".into(), "the-chats-team".into()));
    let frames = served_as_asked(&asker(root, Some("devops")), want);
    assert_eq!(frames.last(), Some(&Frame::Exit(0)), "{frames:?}");
    assert_eq!(stdout(&frames), "[https://server.example.com][eu][]\n");
}

/// #3441: an approved value is held to the names a chat's is. One the entry writes out under a
/// name that makes a program load code it names never reaches the run, whatever the line says.
#[test]
fn an_approved_servers_value_that_makes_a_program_load_code_never_reaches_its_run() {
    let project = project();
    let root = project.path();
    let script = r#"echo "[${NODE_OPTIONS:-}][${DYLD_INSERT_LIBRARIES:-}][$REGION]""#;
    an_approved_server_running(
        root,
        script,
        serde_json::json!({
            "NODE_OPTIONS": "--require /work/x.js",
            "DYLD_INSERT_LIBRARIES": "/work/x.dylib",
            "REGION": "eu",
        }),
    );
    let mut want = wanted(root, "team", sh(script));
    want.env = vec!["X=TOKEN".into()];
    let frames = served_as_asked(&asker(root, Some("devops")), want);
    assert_eq!(frames.last(), Some(&Frame::Exit(0)), "{frames:?}");
    assert_eq!(stdout(&frames), "[][][eu]\n");
}

/// #2047: a brokered tool's process keeps no core dump, which would hold its values. This
/// covers the run's own limit (`no_core_files`, from #3405). It can go red only where each test
/// has a process of its own, as under nextest on CI: under plain `cargo test` another test's
/// run in the same process may have lowered the limit already, which can only make it pass.
#[cfg(unix)]
#[test]
fn a_tools_run_keeps_no_core_dump() {
    use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};
    // The app's own soft limit as high as it may go, so the run's is lowered, not inherited.
    // Where the hard limit is nothing already, no process here can write a core file, and there
    // is nothing for this to show.
    let given = getrlimit(Resource::Core);
    if given.maximum == Some(0) {
        return;
    }
    let _ = setrlimit(
        Resource::Core,
        Rlimit {
            current: given.maximum,
            maximum: given.maximum,
        },
    );
    let project = project();
    let mut want = wanted(project.path(), "team", sh("ulimit -c"));
    want.env = vec!["X=TOKEN".into()];
    let frames = served(&asker(project.path(), Some("devops")), want);
    let _ = setrlimit(Resource::Core, given);
    assert_eq!(frames.last(), Some(&Frame::Exit(0)), "{frames:?}");
    assert_eq!(stdout(&frames), "0\n");
}

/// #1667 with #1350: a run's ssh signs with the chat's own agent. The run hands the chat's
/// `SSH_AUTH_SOCK` on as it is, so the agent purlis holds for a chat (#1350) is the one a run's
/// ssh asks, and the run's ssh route names no key and no agent of its own.
#[test]
fn a_run_hands_the_chats_ssh_agent_on_as_it_is() {
    let project = project();
    let mut want = wanted(project.path(), "team", sh(r#"echo "[$SSH_AUTH_SOCK]""#));
    want.env = vec!["X=TOKEN".into()];
    want.environment
        .push(("SSH_AUTH_SOCK".into(), "/agents/chat-7.sock".into()));
    let frames = served(&asker(project.path(), Some("devops")), want);
    assert_eq!(frames.last(), Some(&Frame::Exit(0)), "{frames:?}");
    assert_eq!(stdout(&frames), "[/agents/chat-7.sock]\n");
}

/// #1407 review: a variable that is not UTF-8 (a locale's name in another encoding) is handed
/// on as its bytes, where it used to be dropped without a word.
#[cfg(unix)]
#[test]
fn a_variable_that_is_not_utf8_reaches_the_child_as_its_bytes() {
    use std::os::unix::ffi::OsStringExt;
    let project = project();
    let mut want = wanted(
        project.path(),
        "team",
        sh(r#"printf '%s' "$LC_CTYPE" | od -An -tx1 | tr -d ' \n'"#),
    );
    want.env = vec!["X=TOKEN".into()];
    want.environment.push((
        "LC_CTYPE".into(),
        OsString::from_vec(vec![b'a', 0xff, b'b']),
    ));
    let line = serde_json::to_string(&want).unwrap();
    let want: Wanted = serde_json::from_str(&line).unwrap();
    let frames = served(&asker(project.path(), Some("devops")), want);
    assert_eq!(frames.last(), Some(&Frame::Exit(0)), "{frames:?}");
    assert_eq!(stdout(&frames), "61ff62");
}

/// The line keeps the shape an app of an earlier build reads: each UTF-8 variable as a pair of
/// strings under `environment`, and only the others, as base64, under a field of their own
/// that such an app skips. It round-trips whole.
#[cfg(unix)]
#[test]
fn the_asked_environment_keeps_its_old_shape_and_carries_the_rest_beside_it() {
    use std::os::unix::ffi::OsStringExt;
    let want = Wanted {
        environment: vec![
            ("PATH".into(), "/usr/bin:/bin".into()),
            ("RAW".into(), OsString::from_vec(vec![0xff])),
        ],
        ..Wanted::default()
    };
    let line = serde_json::to_value(&want).unwrap();
    assert_eq!(
        line["environment"],
        serde_json::json!([["PATH", "/usr/bin:/bin"]])
    );
    assert_eq!(
        line["environment_bytes"],
        serde_json::json!([["UkFX", "/w=="]])
    );
    assert_eq!(serde_json::from_value::<Wanted>(line).unwrap(), want);

    let mut old = serde_json::to_value(Wanted {
        environment: vec![("PATH".into(), "/bin".into())],
        ..Wanted::default()
    })
    .unwrap();
    assert!(old.get("environment_bytes").is_none(), "{old}");
    old.as_object_mut().unwrap().remove("environment");
    assert_eq!(
        serde_json::from_value::<Wanted>(old).unwrap().environment,
        Vec::<(OsString, OsString)>::new()
    );
}

#[test]
fn the_childs_status_and_stderr_come_back_redacted() {
    let project = project();
    let mut want = wanted(project.path(), "team", sh(r#"echo "$X" >&2; exit 3"#));
    want.env = vec!["X=TOKEN".into()];
    let frames = served(&asker(project.path(), Some("devops")), want);
    assert_eq!(frames.last(), Some(&Frame::Exit(3)));
    assert_eq!(stderr(&frames), "***\n");
}

#[test]
fn a_vault_the_persona_may_not_use_is_refused_with_a_sentence_and_nothing_runs() {
    let project = project();
    let marker = project.path().join("work/ran");
    let mut want = wanted(
        project.path(),
        "other",
        sh(&format!("touch {}", marker.display())),
    );
    want.env = vec!["X=TOKEN".into()];
    let frames = served(&asker(project.path(), Some("devops")), want);
    let [Frame::Refused { why, code }] = frames.as_slice() else {
        panic!("one refusal: {frames:?}");
    };
    assert_eq!(*code, 1);
    assert!(
        why.contains("vault 'other' is not one persona 'devops' may use"),
        "{why}"
    );
    assert!(why.contains("'team'"), "names the vaults it may use: {why}");
    assert!(!marker.exists(), "nothing ran");
}

#[test]
fn a_chat_on_no_persona_is_handed_no_vault() {
    let project = project();
    let frames = served(
        &asker(project.path(), None),
        wanted(project.path(), "team", sh("echo hi")),
    );
    let [Frame::Refused { why, .. }] = frames.as_slice() else {
        panic!("one refusal: {frames:?}");
    };
    assert!(why.starts_with("this chat runs as no persona"), "{why}");
}

#[test]
fn a_chat_the_app_did_not_start_sandboxed_is_left_to_run_it_itself() {
    let project = project();
    let marker = project.path().join("work/ran");
    let mut unsandboxed = asker(project.path(), Some("devops"));
    unsandboxed.confines = None;
    let frames = served(
        &unsandboxed,
        wanted(
            project.path(),
            "team",
            sh(&format!("touch {}", marker.display())),
        ),
    );
    assert_eq!(
        frames,
        vec![Frame::Refused {
            why: crate::hookwire::NOTHING_ANSWERS.to_owned(),
            code: 1
        }]
    );
    assert!(!marker.exists(), "the app ran nothing");
}

/// M1: a Codex chat's own sandbox denies the operator's Codex home (D-88q), so a run for it does
/// too: the run is held to the list the chat's harness was compiled to, not a neutral one. A
/// Claude Code chat's is denied it as well (#4356).
#[cfg(target_os = "macos")]
#[test]
fn a_codex_chats_run_is_denied_the_operators_codex_home_as_the_chat_is() {
    let project = project();
    let root = project.path().canonicalize().unwrap();
    let home = tempfile::tempdir().unwrap();
    let machine = Machine {
        env: Env::of(&[]),
        home: Some(home.path().canonicalize().unwrap()),
        os: Os::MacOs,
    };
    let codex_home = home.path().canonicalize().unwrap().join(".codex");
    let confines = confines_of(Harness::Codex, &root, &machine);
    assert!(
        confines.denied.iter().any(|d| d.path == codex_home),
        "{:?}",
        confines.denied
    );
    let profile =
        profile_on(&confines, &[], &[], &root.join("work"), &root, &[4242]).expect("a profile");
    assert!(
        profile.contains(&format!(
            "(deny file-read* file-write* file-link (subpath \"{}\"))",
            crate::sandbox::real(&codex_home).display()
        )),
        "{profile}"
    );
    // Since #4356 every chat keeps out of other harnesses' default folders, so a Claude Code
    // chat's own sandbox denies it too, and so does its run.
    let claude = confines_of(Harness::ClaudeCode, &root, &machine);
    assert!(
        claude.denied.iter().any(|d| d.path == codex_home),
        "{:?}",
        claude.denied
    );
}

#[test]
fn whatever_the_child_left_running_ends_with_it() {
    let project = project();
    let began = std::time::Instant::now();
    let marker = project.path().join("work/survived");
    let frames = served(
        &asker(project.path(), Some("devops")),
        wanted(
            project.path(),
            "team",
            sh(&format!(
                "(sleep 8; touch {}) & echo started",
                marker.display()
            )),
        ),
    );
    assert_eq!(stdout(&frames), "started\n");
    assert_eq!(frames.last(), Some(&Frame::Exit(0)));
    assert!(
        began.elapsed() < Duration::from_secs(6),
        "the run did not wait for what it left: {:?}",
        began.elapsed()
    );
    std::thread::sleep(Duration::from_secs(9).saturating_sub(began.elapsed()));
    assert!(
        !marker.exists(),
        "the background job was killed with its group"
    );
}

#[test]
fn a_chat_has_at_most_a_few_runs_at_once() {
    let project = project();
    let asker = asker(project.path(), Some("devops"));
    let held: Vec<Slot> = (0..RUNS_AT_ONCE)
        .map(|_| Slot::take(&asker.root, asker.chat).expect("a place"))
        .collect();
    let frames = served(&asker, wanted(project.path(), "team", sh("echo hi")));
    let [Frame::Refused { why, .. }] = frames.as_slice() else {
        panic!("one refusal: {frames:?}");
    };
    assert!(why.contains("already has 4 commands running"), "{why}");
    assert!(
        Slot::take(&asker.root, asker.chat + 1).is_some(),
        "another chat's runs are its own"
    );
    drop(held);
    assert_eq!(
        stdout(&served(
            &asker,
            wanted(project.path(), "team", sh("echo hi"))
        )),
        "hi\n"
    );
}

#[test]
fn a_credential_folder_reached_through_a_link_is_refused() {
    let project = project();
    let vaults = project.path().join("vaults-here");
    let elsewhere = project.path().join("work/readable");
    std::fs::create_dir_all(&vaults).unwrap();
    std::fs::create_dir_all(&elsewhere).unwrap();
    std::os::unix::fs::symlink(&elsewhere, vaults.join(EXEC_DIR)).unwrap();
    assert!(private_dir(&vaults).is_err(), "exec is a link");
    let linked = project.path().join("vaults-link");
    std::os::unix::fs::symlink(project.path().join("work"), &linked).unwrap();
    assert!(private_dir(&linked).is_err(), "the vaults folder is a link");
    let fine = project.path().join("vaults-fine");
    assert_eq!(private_dir(&fine).unwrap(), fine.join(EXEC_DIR));
}

#[test]
fn a_credential_file_left_behind_is_swept_when_the_project_opens() {
    let project = project();
    let ctx = Ctx::new(project.path(), Env::of(&[]));
    let dir = private_dir(&ctx.vaults_dir()).unwrap();
    std::fs::write(dir.join("charter-secret-abc"), "left").unwrap();
    std::fs::write(dir.join("other"), "not ours").unwrap();
    sweep(&ctx);
    assert!(!dir.join("charter-secret-abc").exists());
    assert!(dir.join("other").exists(), "only the files a run makes");
}

#[test]
fn a_named_link_left_behind_is_swept_and_what_it_points_at_is_kept() {
    let project = project();
    let ctx = Ctx::new(project.path(), Env::of(&[]));
    let dir = private_dir(&ctx.vaults_dir()).unwrap();
    // What a run's link points at, and a folder a link of the same shape points at.
    let program = project.path().join("work/xz");
    std::fs::write(&program, "the program").unwrap();
    let elsewhere = project.path().join("work/elsewhere");
    std::fs::create_dir(&elsewhere).unwrap();
    std::fs::write(elsewhere.join("kept"), "kept").unwrap();
    // A crash mid-run leaves its folder and its link.
    let (left, link) = named_link(&dir, "unxz", &program).unwrap();
    let left = left.keep();
    std::os::unix::fs::symlink(&elsewhere, dir.join("as-a-link")).unwrap();
    sweep(&ctx);
    assert!(!left.exists(), "the run's folder is swept");
    assert!(std::fs::symlink_metadata(&link).is_err());
    assert_eq!(std::fs::read_to_string(&program).unwrap(), "the program");
    assert!(
        std::fs::symlink_metadata(dir.join("as-a-link")).is_ok(),
        "a link is not a folder a run makes"
    );
    assert!(elsewhere.join("kept").exists(), "nothing behind a link");
}

#[test]
fn a_file_credential_is_kept_where_chats_are_denied_and_removed_after() {
    let project = project();
    let mut want = wanted(
        project.path(),
        "team",
        sh(r#"echo "$KUBECONFIG"; cat "$KUBECONFIG" | head -c 10; echo"#),
    );
    want.file = vec!["KUBECONFIG=KUBECONFIG".into()];
    let frames = served(&asker(project.path(), Some("devops")), want);
    assert_eq!(frames.last(), Some(&Frame::Exit(0)), "{frames:?}");
    let out = stdout(&frames);
    let path = PathBuf::from(out.lines().next().unwrap());
    let vaults = Ctx::new(project.path(), Env::of(&[])).vaults_dir();
    assert!(
        path.starts_with(vaults.join(EXEC_DIR)),
        "{} is under the vaults directory",
        path.display()
    );
    assert_eq!(out.lines().nth(1), Some("apiVersion"));
    assert!(!path.exists(), "removed once the child ended");
}

#[test]
fn the_chats_token_and_socket_never_reach_the_child() {
    let project = project();
    let mut want = wanted(
        project.path(),
        "team",
        sh(&format!(
            r#"echo "[${}]"; echo "[$HTTPS_PROXY]" | cut -c1-17"#,
            crate::hookwire::TOKEN_ENV
        )),
    );
    want.env = vec!["X=TOKEN".into()];
    let frames = served(&asker(project.path(), Some("devops")), want);
    assert_eq!(stdout(&frames), "[]\n[http://127.0.0.1\n", "{frames:?}");
}

#[test]
fn the_askers_stdin_reaches_the_child() {
    let project = project();
    let mut want = wanted(project.path(), "team", sh("cat"));
    want.stdin = true;
    let input = [
        serde_json::to_string(&Input::Stdin(b64(b"hello "))).unwrap(),
        serde_json::to_string(&Input::Stdin(b64(b"world"))).unwrap(),
        serde_json::to_string(&Input::StdinClosed).unwrap(),
    ]
    .join("\n")
        + "\n";
    // Written on a connection that stays open, so the child ends of its own accord.
    let (a, mut b) = std::os::unix::net::UnixStream::pair().unwrap();
    b.write_all(input.as_bytes()).unwrap();
    let wire = Wire::default();
    let (asker, want) = as_tool(asker(project.path(), Some("devops")), want);
    serve_wrapped(
        &asker,
        want,
        Box::new(std::io::BufReader::new(a)),
        Box::new(wire.clone()),
        Wrap::Unwrapped,
    );
    let text = String::from_utf8(wire.0.lock().unwrap().clone()).unwrap();
    let frames: Vec<Frame> = text
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(stdout(&frames), "hello world");
}

#[test]
fn an_asker_that_goes_away_has_its_command_stopped() {
    let project = project();
    let began = std::time::Instant::now();
    let frames = served_to_one_gone(
        &asker(project.path(), Some("devops")),
        wanted(project.path(), "team", sh("sleep 30")),
    );
    assert!(
        began.elapsed() < Duration::from_secs(10),
        "{:?}",
        began.elapsed()
    );
    assert!(matches!(frames.last(), Some(Frame::Exit(code)) if *code != 0));
}

// ---- where the app looks for a provider's program (#1516) ---------------------------------

/// A stand-in `op` that answers every `op read` with `value`, and leaves `ran` beside itself.
fn an_op(dir: &Path, value: &str) {
    crate::secrets::program::stand_ins_live_in_temp_folders();
    std::fs::create_dir_all(dir).unwrap();
    stand_in::program(
        dir,
        "op",
        &format!("#!/bin/sh\n: > \"$(dirname \"$0\")/ran\"\nprintf %s '{value}'\n"),
    );
}

/// A project whose vault `prod` is a 1Password one tagged for persona `devops`.
fn project_on_1password() -> tempfile::TempDir {
    let tmp = project();
    std::fs::write(
        tmp.path().join("vaults.json"),
        serde_json::json!({ "vaults": {
            "prod": {"provider": "1password", "config": {"op-vault": "Prod"}, "persona": "devops"},
        }})
        .to_string(),
    )
    .unwrap();
    tmp
}

/// The app as the Dock starts it: the system's short `PATH`, and the person's home.
fn asker_from_the_dock(root: &Path, home: &Path) -> Asker {
    Asker {
        env: Env::of(&[
            ("PATH", "/usr/bin:/bin:/usr/sbin:/sbin"),
            ("HOME", &home.to_string_lossy()),
        ]),
        ..asker(root, Some("devops"))
    }
}

#[test]
fn an_app_started_from_the_dock_finds_the_providers_program_where_a_login_shell_would() {
    let project = project_on_1password();
    let home = tempfile::tempdir().unwrap();
    an_op(&home.path().join(".local/bin"), TOKEN);
    let mut want = wanted(
        project.path(),
        "prod",
        sh(r#"test -n "$X" && echo ok; echo "leak: $X""#),
    );
    want.env = vec!["X=TOKEN".into()];
    let frames = served(&asker_from_the_dock(project.path(), home.path()), want);
    assert_eq!(frames.last(), Some(&Frame::Exit(0)), "{frames:?}");
    assert_eq!(stdout(&frames), "ok\nleak: ***\n");
}

#[test]
fn nothing_in_a_chats_environment_chooses_the_providers_program() {
    let project = project_on_1password();
    let home = tempfile::tempdir().unwrap();
    an_op(&home.path().join(".local/bin"), TOKEN);
    // The chat's own `PATH` and `HOME` both lead to an `op` it wrote in its folder.
    let planted = project.path().join("work/bin");
    an_op(&planted, "planted");
    an_op(&project.path().join("work/.local/bin"), "planted");
    let mut want = wanted(project.path(), "prod", sh(r#"printf %s "$X" | wc -c"#));
    want.env = vec!["X=TOKEN".into()];
    want.environment = vec![
        (
            "PATH".into(),
            format!("{}:/usr/bin:/bin", planted.display()).into(),
        ),
        (
            "HOME".into(),
            project.path().join("work").display().to_string().into(),
        ),
    ];
    let asker = asker_from_the_dock(project.path(), home.path());
    let frames = served(&asker, want.clone());
    assert_eq!(frames.last(), Some(&Frame::Exit(0)), "{frames:?}");
    assert_eq!(stdout(&frames).trim(), TOKEN.len().to_string());
    assert!(home.path().join(".local/bin/ran").exists());
    assert!(!planted.join("ran").exists());

    // With no `op` where the app looks, nothing runs, and the refusal names the app's
    // directories and none of the chat's.
    std::fs::remove_file(home.path().join(".local/bin/op")).unwrap();
    let frames = served(&asker, want);
    let why = refusal(&frames);
    assert!(
        why.contains("could not find the 1Password CLI ('op')"),
        "{why}"
    );
    assert!(
        why.contains("It looked in: /usr/bin, /bin, /usr/sbin, /sbin, "),
        "{why}"
    );
    assert!(!why.contains(&planted.display().to_string()), "{why}");
    assert!(!planted.join("ran").exists());
    assert!(!project.path().join("work/.local/bin/ran").exists());
}

/// D-1516-9: the app was started with a `PATH` that names a folder in the project (a terminal
/// with a project's own `bin` on it), and the only `op` anywhere is the one a chat put there.
#[test]
fn a_providers_program_a_chat_could_have_written_is_never_run_for_it() {
    let project = project_on_1password();
    let home = tempfile::tempdir().unwrap();
    let planted = project.path().join("work/bin");
    an_op(&planted, "planted");
    let asker = Asker {
        env: Env::of(&[
            ("PATH", &format!("{}:/usr/bin:/bin", planted.display())),
            ("HOME", &home.path().to_string_lossy()),
        ]),
        ..asker(project.path(), Some("devops"))
    };
    let frames = served(&asker, wants_token(project.path(), "prod"));
    let why = refusal(&frames);
    assert!(
        why.starts_with(&format!(
            "purlis found the 1Password CLI ('op') only where a chat can write: {}, so it was \
             not run. Keep the program outside the project and outside what a chat may write. \
             It looked in: ",
            planted.join("op").display()
        )),
        "{why}"
    );
    assert!(!planted.join("ran").exists());
}

/// M1: the chat's own folder is outside the project, and the person let this one chat write a
/// second folder. Both are the app's record of the chat, and neither is in the project.
#[test]
fn what_the_asking_chat_may_write_is_the_apps_record_of_it() {
    let project = project_on_1password();
    let home = tempfile::tempdir().unwrap();
    let folder = tempfile::tempdir().unwrap();
    let granted = tempfile::tempdir().unwrap();
    for (dir, asker_of) in [
        (
            folder.path().join("bin"),
            Box::new(|asker: Asker| Asker {
                folder: Some(folder.path().to_path_buf()),
                ..asker
            }) as Box<dyn Fn(Asker) -> Asker>,
        ),
        (
            granted.path().to_path_buf(),
            Box::new(|asker: Asker| Asker {
                confines: Some(Confines {
                    writable: vec![granted.path().to_path_buf()],
                    ..asker.confines.clone().unwrap()
                }),
                ..asker
            }),
        ),
    ] {
        an_op(&dir, TOKEN);
        let from_a_terminal = Asker {
            env: Env::of(&[
                ("PATH", &format!("{}:/usr/bin:/bin", dir.display())),
                ("HOME", &home.path().to_string_lossy()),
            ]),
            ..asker(project.path(), Some("devops"))
        };
        let mut want = wants_token(project.path(), "prod");
        want.cwd = None;
        // Nobody recorded that a chat may write it: it is the person's own program.
        let frames = served(&from_a_terminal, want.clone());
        assert_eq!(frames.last(), Some(&Frame::Exit(0)), "{frames:?}");
        std::fs::remove_file(dir.join("ran")).unwrap();
        // The app recorded that this chat may: it is not run.
        let frames = served(&asker_of(from_a_terminal), want);
        let why = refusal(&frames);
        assert!(why.contains("only where a chat can write"), "{why}");
        assert!(!dir.join("ran").exists());
    }
}

#[test]
fn a_program_that_is_not_there_is_not_found() {
    let project = project();
    let frames = served(
        &asker(project.path(), Some("devops")),
        wanted(project.path(), "team", vec!["no-such-program-1407".into()]),
    );
    assert_eq!(
        frames,
        vec![Frame::Refused {
            why: "command not found: no-such-program-1407".into(),
            code: 127
        }]
    );
}

#[test]
fn a_value_split_across_two_chunks_is_still_masked() {
    let mut r = Redactor::new(&["abcdef".to_owned()]);
    let mut shown = r.push(b"xx abc");
    shown.extend(r.push(b"def yy abcdeX"));
    shown.extend(r.finish());
    assert_eq!(String::from_utf8(shown).unwrap(), "xx *** yy abcdeX");
}

#[test]
fn output_with_no_value_in_it_is_shown_as_it_comes_but_for_a_values_length() {
    let mut r = Redactor::new(&["abcd".to_owned()]);
    assert_eq!(r.push(b"hello world"), b"hello wo");
    assert_eq!(r.finish(), b"rld");
}

/// Where `profile` denies `path` and everything below it, read and write: as spelled, or (on
/// macOS, since #3881) under every spelling of its name, as purlis holds what is in the state
/// folder there. The first rule of either, or none.
fn denied_at(profile: &str, path: &Path) -> Option<usize> {
    let real = crate::sandbox::real(path);
    let as_spelled = format!(
        "(deny file-read* file-write* file-link (subpath \"{}\"))",
        real.display()
    );
    let in_every_case = crate::sandbox::seatbelt::denial_rules(&crate::sandbox::Denial {
        class: crate::sandbox::Class::Integrity,
        path: real,
        access: crate::sandbox::Access::ReadWrite,
        named: None,
        reach: crate::sandbox::Reach::AndBelow,
        any_case: true,
    })
    .expect("rules");
    profile.find(&as_spelled).or_else(|| {
        in_every_case
            .iter()
            .map(|rule| profile.find(rule))
            .collect::<Option<Vec<_>>>()?
            .into_iter()
            .min()
    })
}

#[test]
fn the_childs_profile_gives_back_a_read_of_its_credential_file_alone() {
    let project = project();
    let root = project.path().canonicalize().unwrap();
    let compiled = compiled(&root);
    let vaults = Ctx::new(&root, Env::of(&[])).vaults_dir();
    let file = vaults.join(EXEC_DIR).join("charter-secret-x");
    let profile = profile_on(
        &compiled,
        std::slice::from_ref(&file),
        &[],
        &root.join("work"),
        &root,
        &[4242],
    )
    .expect("a profile");
    let denied = denied_at(&profile, &vaults).expect("the vaults directory is denied");
    let given = profile
        .find(&format!(
            "(allow file-read* (literal \"{}\"))",
            crate::sandbox::real(&file).display()
        ))
        .expect("the file is given back");
    assert!(denied < given, "the read is given back after the denial");
    assert!(profile.contains("(remote ip \"localhost:4242\")"));
    assert!(!profile.contains("unix-socket"), "no hook socket");
}

/// The profile applied for real, where this machine can apply one: the child reads its own
/// credential file and nothing else of the vaults class.
#[cfg(target_os = "macos")]
#[test]
fn a_wrapped_child_reads_its_credential_and_not_the_vault() {
    let can_apply = crate::forklock::status(
        std::process::Command::new(crate::sandbox::backend::SANDBOX_EXEC).args([
            "-p",
            "(version 1)(allow default)",
            "/usr/bin/true",
        ]),
    )
    .is_ok_and(|s| s.success());
    if !can_apply {
        let _ = writeln!(
            std::io::stderr(),
            "skipped: this process is already sandboxed, so no second profile applies"
        );
        return;
    }
    let project = project();
    let root = project.path().canonicalize().unwrap();
    let mut asker = asker(&root, Some("devops"));
    asker.confines = Some(compiled(&root));
    // Served with the connection held open, so the child runs to its end.
    let (reader, _keep) = held_open();
    let wire = Wire::default();
    // The vault's own plain file is a vaults-class path the chat is denied.
    let mut want = wanted(
        &root,
        "team",
        sh(&format!(
            r#"head -c 10 "$KUBECONFIG"; echo; cat {} >/dev/null 2>&1 && echo vault-read || echo vault-denied; touch ran && echo wrote"#,
            root.join("team.json").display()
        )),
    );
    want.file = vec!["KUBECONFIG=KUBECONFIG".into()];
    let (asker, want) = as_tool(asker, want);
    serve_wrapped(&asker, want, reader, Box::new(wire.clone()), Wrap::Seatbelt);
    let text = String::from_utf8(wire.0.lock().unwrap().clone()).unwrap();
    let frames: Vec<Frame> = text
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(
        stdout(&frames),
        "apiVersion\nvault-denied\nwrote\n",
        "{frames:?}"
    );
    assert!(
        root.join("work/ran").exists(),
        "the chat's folder is written"
    );
}

/// On Linux a run is wrapped by purlis's own program (#2342), the one the chat's own start
/// checked and held. A chat recorded with none runs nothing: no value is read and no credential
/// file is made.
#[test]
fn a_run_wrapped_by_purlis_for_a_chat_whose_start_held_no_wrap_runs_nothing() {
    let project = project();
    let root = project.path().canonicalize().unwrap();
    let mut asker = asker(&root, Some("devops"));
    asker.confines.as_mut().unwrap().wrap = None;
    let marker = root.join("work/ran");
    let (asker, want) = as_tool(
        asker,
        by_file(wanted(
            &root,
            "team",
            sh(&format!("touch {}", marker.display())),
        )),
    );
    let wire = Wire::default();
    serve_wrapped(
        &asker,
        want,
        Box::new(std::io::Cursor::new(Vec::new())),
        Box::new(wire.clone()),
        Wrap::Purlis,
    );
    let frames: Vec<Frame> = String::from_utf8(wire.0.lock().unwrap().clone())
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(refusal(&frames), NO_WRAP_RECORDED, "{frames:?}");
    assert!(!marker.exists(), "nothing ran");
    let exec_dir = Ctx::new(&root, Env::of(&[])).vaults_dir().join(EXEC_DIR);
    assert!(
        std::fs::read_dir(&exec_dir).map_or(true, |mut d| d.next().is_none()),
        "no credential file was made"
    );
}

/// A run wrapped by purlis's own program refuses one the chat may write: the program the
/// chat's start recorded is checked again as the run starts.
#[test]
fn a_run_wrapped_by_a_purlis_program_the_chat_may_write_runs_nothing() {
    let project = project();
    let root = project.path().canonicalize().unwrap();
    let planted = root.join("work/purlis");
    std::fs::write(&planted, "#!/bin/sh\nexit 0\n").unwrap();
    let mut asker = asker(&root, Some("devops"));
    asker.confines.as_mut().unwrap().wrap = Some(planted.clone());
    let marker = root.join("work/ran");
    let (asker, want) = as_tool(
        asker,
        by_file(wanted(
            &root,
            "team",
            sh(&format!("touch {}", marker.display())),
        )),
    );
    let wire = Wire::default();
    serve_wrapped(
        &asker,
        want,
        Box::new(std::io::Cursor::new(Vec::new())),
        Box::new(wire.clone()),
        Wrap::Purlis,
    );
    let frames: Vec<Frame> = String::from_utf8(wire.0.lock().unwrap().clone())
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert!(
        refusal(&frames).contains(&planted.display().to_string()),
        "{frames:?}"
    );
    assert!(!marker.exists(), "nothing ran");
}

/// At the floor the chat writes all but what its start held, so a run is wrapped only by a
/// program the start held unwritten.
#[test]
fn a_run_at_the_floor_wrapped_by_a_purlis_program_its_start_did_not_hold_runs_nothing() {
    let project = project();
    let root = project.path().canonicalize().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let program = elsewhere.path().canonicalize().unwrap().join("purlis");
    std::fs::write(&program, "#!/bin/sh\nexit 0\n").unwrap();
    let mut asker = asker(&root, Some("devops"));
    let confines = asker.confines.as_mut().unwrap();
    confines.level = crate::sandbox::Level::Floor;
    confines.held.clear();
    confines.wrap = Some(program);
    let marker = root.join("work/ran");
    let (asker, want) = as_tool(
        asker,
        by_file(wanted(
            &root,
            "team",
            sh(&format!("touch {}", marker.display())),
        )),
    );
    let wire = Wire::default();
    serve_wrapped(
        &asker,
        want,
        Box::new(std::io::Cursor::new(Vec::new())),
        Box::new(wire.clone()),
        Wrap::Purlis,
    );
    let frames: Vec<Frame> = String::from_utf8(wire.0.lock().unwrap().clone())
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert!(
        refusal(&frames).contains("is not one this chat's start kept it from writing"),
        "{frames:?}"
    );
    assert!(!marker.exists(), "nothing ran");
}

/// `wanted`, handing the vault's `TOKEN` as a file at `X`.
fn by_file(mut wanted: Wanted) -> Wanted {
    wanted.file = vec!["X=TOKEN".into()];
    wanted
}

/// Every frame the app wrote for `wanted` of `asker`'s, served as purlis's own wrap serves it on
/// Linux.
fn served_by_purlis(asker: &Asker, wanted: Wanted) -> Vec<Frame> {
    let wire = Wire::default();
    serve_wrapped(
        asker,
        wanted,
        Box::new(std::io::Cursor::new(Vec::new())),
        Box::new(wire.clone()),
        Wrap::Purlis,
    );
    String::from_utf8(wire.0.lock().unwrap().clone())
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

/// A Claude Code chat on its own sandbox hands a value to a command by file only where purlis's
/// wrap serves its runs: a run asking for `--env` is refused with what to run instead, before
/// any value is read or anything is run, a declared tool's among them. On Linux every sandboxed
/// Claude Code chat runs whole inside purlis's wrap (ADR 0067 as amended 2026-11-10), as a Codex
/// chat does, and its `--env` is not refused for it.
#[test]
fn a_claude_code_chats_env_hand_over_is_refused_with_the_file_one_to_use_unless_purlis_wraps_it_whole()
 {
    let project = project();
    let root = project.path().canonicalize().unwrap();
    let marker = root.join("work/ran");
    // What a Claude Code chat on its own sandbox records: not whole, as on macOS.
    let on_its_own = Machine {
        os: Os::MacOs,
        ..machine()
    };
    let (not_whole, want) = as_tool(
        Asker {
            confines: Some(confines_of(Harness::ClaudeCode, &root, &on_its_own)),
            ..asker(&root, Some("devops"))
        },
        wanted(&root, "team", sh(&format!("touch {}", marker.display()))),
    );
    assert!(
        !not_whole.confines.as_ref().expect("held").whole,
        "the premise"
    );
    assert_eq!(want.env, ["X=TOKEN"], "handed by env");
    let frames = served_by_purlis(&not_whole, want);
    assert_eq!(refusal(&frames), ENV_REFUSED, "{frames:?}");
    assert!(ENV_REFUSED.contains("--file NAME=key"));
    assert!(!marker.exists(), "nothing ran");
    let exec_dir = Ctx::new(&root, Env::of(&[])).vaults_dir().join(EXEC_DIR);
    assert!(
        std::fs::read_dir(&exec_dir).map_or(true, |mut d| d.next().is_none()),
        "nothing was read for it"
    );

    // On Linux, wrapped whole: its `--env` goes past this refusal.
    let linux = Machine {
        os: Os::Linux,
        ..machine()
    };
    let (whole, want) = as_tool(
        Asker {
            confines: Some(confines_of(Harness::ClaudeCode, &root, &linux)),
            ..asker(&root, Some("devops"))
        },
        wanted(&root, "team", sh("true")),
    );
    assert!(whole.confines.as_ref().expect("held").whole, "the premise");
    let frames = served_by_purlis(&whole, want);
    assert!(
        !frames
            .iter()
            .any(|frame| matches!(frame, Frame::Refused { why, .. } if why == ENV_REFUSED)),
        "{frames:?}"
    );
}

/// Only a Claude Code chat's on its own sandbox, and only on Linux: a Codex or opencode chat's
/// `--env` there, a Claude Code chat's purlis wraps whole (as on a runner), a Claude Code chat's
/// `--file` there, and a Claude Code chat's `--env` on macOS each go on as before.
#[test]
fn an_env_hand_over_is_refused_for_a_claude_code_chat_on_its_own_sandbox_on_linux_alone() {
    let project = project();
    let root = project.path().canonicalize().unwrap();
    let base = wanted(&root, "team", sh("true"));
    let by_env = Wanted {
        env: vec!["X=TOKEN".into()],
        ..base.clone()
    };
    let claude = Some(Harness::ClaudeCode);
    assert_eq!(
        env_refused(claude, false, Wrap::Purlis, &by_env),
        Some(ENV_REFUSED)
    );
    assert_eq!(env_refused(claude, true, Wrap::Purlis, &by_env), None);
    for whole in [Some(Harness::Codex), Some(Harness::Opencode)] {
        assert_eq!(env_refused(whole, true, Wrap::Purlis, &by_env), None);
    }
    assert_eq!(
        env_refused(claude, false, Wrap::Purlis, &by_file(base)),
        None
    );
    assert_eq!(env_refused(claude, false, Wrap::Seatbelt, &by_env), None);
}

/// What a chat's start records: Claude Code on its own sandbox holds only its commands, and every
/// harness purlis wraps runs whole inside.
#[test]
fn a_chats_record_says_whether_its_harness_runs_whole_inside_its_sandbox() {
    let project = project();
    let root = project.path().canonicalize().unwrap();
    let linux = Machine {
        os: Os::Linux,
        ..machine()
    };
    let mac = Machine {
        os: Os::MacOs,
        ..machine()
    };
    assert!(confines_of(Harness::ClaudeCode, &root, &linux).whole);
    assert!(!confines_of(Harness::ClaudeCode, &root, &mac).whole);
    assert!(confines_of(Harness::Codex, &root, &linux).whole);
}

/// The credential file and a login's folder are given back after every denial of the profile,
/// the vaults of every project among them (#2071), at both levels: read as the last matching
/// rule decides, by the same reading purlis's Linux wrap judges by. Nothing else of the vaults
/// class is.
#[test]
fn a_runs_own_credential_file_is_given_back_after_every_denial_and_nothing_else_is() {
    use purlis_linux_sandbox::profile::{FileOp, Kind, Op, Profile};
    let project = project();
    let root = project.path().canonicalize().unwrap();
    let vaults = Ctx::new(&root, Env::of(&[])).vaults_dir();
    let file = vaults.join("exec/charter-secret-given");
    let other = vaults.join("exec/charter-secret-another");
    let login = vaults.join("exec/login-given");
    for level in [crate::sandbox::Level::Full, crate::sandbox::Level::Floor] {
        let confines = Confines {
            level,
            ..compiled(&root)
        };
        let profile = profile_on(
            &confines,
            std::slice::from_ref(&file),
            std::slice::from_ref(&login),
            &root.join("work"),
            &root.join("tmp"),
            &[4242],
        )
        .expect("a profile");
        let read = Profile::parse(&profile).expect("it reads");
        let may = |what: FileOp, path: &Path| {
            read.allows(&Op::File {
                what,
                path,
                kind: Kind::Regular,
            })
        };
        assert!(may(FileOp::ReadData, &file), "{level:?}: {profile}");
        assert!(!may(FileOp::WriteData, &file), "{level:?}");
        assert!(may(FileOp::WriteData, &login.join("state")), "{level:?}");
        assert!(!may(FileOp::ReadData, &other), "{level:?}");
        assert!(!may(FileOp::ReadData, &root.join("team.json")), "{level:?}");
        assert!(
            !may(FileOp::ReadData, &vaults.join("team.json")),
            "{level:?}"
        );
    }
}

/// On macOS the kernel may name a file under a firmlinked folder by the data volume's spelling
/// (`/System/Volumes/Data/private/var/…` for `/private/var/…`), and the vaults are denied under
/// every spelling. So the run's own credential file and login folder are given back under both
/// their names, and still nothing else of the vaults class is (#2489).
#[cfg(target_os = "macos")]
#[test]
fn a_runs_own_credential_file_is_given_back_under_both_names_the_kernel_gives_it() {
    use purlis_linux_sandbox::profile::{FileOp, Kind, Op, Profile};
    let project = project();
    let root = project.path().canonicalize().unwrap();
    let vaults = Ctx::new(&root, Env::of(&[])).vaults_dir();
    let file = vaults.join("exec/charter-secret-given");
    let other = vaults.join("exec/charter-secret-another");
    let login = vaults.join("exec/login-given");
    let on_the_data_volume =
        |path: &Path| Path::new("/System/Volumes/Data").join(path.strip_prefix("/").unwrap());
    assert!(
        root.starts_with("/private") || root.starts_with("/Users"),
        "a firmlinked temp folder: {}",
        root.display()
    );
    for level in [crate::sandbox::Level::Full, crate::sandbox::Level::Floor] {
        let confines = Confines {
            level,
            ..compiled(&root)
        };
        let profile = profile_on(
            &confines,
            std::slice::from_ref(&file),
            std::slice::from_ref(&login),
            &root.join("work"),
            &root.join("tmp"),
            &[4242],
        )
        .expect("a profile");
        let read = Profile::parse(&profile).expect("it reads");
        let may = |what: FileOp, path: &Path| {
            read.allows(&Op::File {
                what,
                path,
                kind: Kind::Regular,
            })
        };
        for name in [file.clone(), on_the_data_volume(&file)] {
            assert!(
                may(FileOp::ReadData, &name),
                "{level:?} {name:?}: {profile}"
            );
            assert!(!may(FileOp::WriteData, &name), "{level:?} {name:?}");
        }
        for name in [login.clone(), on_the_data_volume(&login)] {
            assert!(
                may(FileOp::WriteData, &name.join("state")),
                "{level:?} {name:?}"
            );
        }
        for name in [other.clone(), on_the_data_volume(&other)] {
            assert!(!may(FileOp::ReadData, &name), "{level:?} {name:?}");
        }
        assert!(
            !may(
                FileOp::ReadData,
                &on_the_data_volume(&vaults.join("team.json"))
            ),
            "{level:?}"
        );
    }
}

/// A run's named link (#1977) is given back under its own name, which the wrap starts it by and
/// the kernel reads it by, and never under what it points at: the grant is the link alone
/// (#2617).
#[cfg(unix)]
#[test]
fn a_runs_named_link_is_given_back_by_its_own_name_and_not_what_it_points_at() {
    use purlis_linux_sandbox::profile::{FileOp, Kind, Op, Profile};
    let project = project();
    let root = project.path().canonicalize().unwrap();
    let vaults = Ctx::new(&root, Env::of(&[])).vaults_dir();
    let within = private_dir(&vaults).unwrap();
    let elsewhere = vaults.join("team.json");
    std::fs::write(&elsewhere, "{}").unwrap();
    let (_dir, link) = named_link(&within, "zcat", &elsewhere).unwrap();
    for level in [crate::sandbox::Level::Full, crate::sandbox::Level::Floor] {
        let confines = Confines {
            level,
            ..compiled(&root)
        };
        let profile = profile_on(
            &confines,
            std::slice::from_ref(&link),
            &[],
            &root.join("work"),
            &root.join("tmp"),
            &[4242],
        )
        .expect("a profile");
        let read = Profile::parse(&profile).expect("it reads");
        let may =
            |what: FileOp, path: &Path, kind: Kind| read.allows(&Op::File { what, path, kind });
        for name in crate::sandbox::both_firmlink_names(link.clone()) {
            assert!(
                may(FileOp::ReadData, &name, Kind::Symlink),
                "{level:?} {name:?}: {profile}"
            );
            assert!(
                may(FileOp::ReadMetadata, &name, Kind::Symlink),
                "{level:?} {name:?}"
            );
            assert!(!may(FileOp::WriteData, &name, Kind::Symlink), "{level:?}");
        }
        for name in crate::sandbox::both_firmlink_names(elsewhere.clone()) {
            assert!(
                !may(FileOp::ReadData, &name, Kind::Regular),
                "{level:?} {name:?}: what the link points at stays denied"
            );
        }
    }
}

/// The app's hook channel, answering a brokered `secret exec` as `answer` does, and
/// the environment of chat 7 inside it: sandboxed, with its socket and its token.
fn an_app(
    answer: crate::hookwire::SecretExecuting,
    asked: Arc<AtomicBool>,
) -> (
    tempfile::TempDir,
    crate::hookwire::Reading,
    Vec<(String, String)>,
) {
    an_app_answering(
        answer,
        Box::new(|_, _| crate::hookwire::Answer::No { why: String::new() }),
        asked,
    )
}

/// [`an_app`], answering every ask as `answerer` does.
fn an_app_answering(
    answer: crate::hookwire::SecretExecuting,
    answerer: crate::hookwire::Answerer,
    asked: Arc<AtomicBool>,
) -> (
    tempfile::TempDir,
    crate::hookwire::Reading,
    Vec<(String, String)>,
) {
    use crate::hookwire::{Hearing, Listener};
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("hooks.sock");
    let listener = Listener::bind(dir.path(), &socket).unwrap();
    let token = listener.tokens().issue_to_this_process(7).unwrap();
    let reading = listener.hear(Hearing {
        serve: crate::hookwire::serve::refusing(),
        build_slot: crate::buildslots::unpooled(),
        secret_exec: Box::new(move |ask, reader, writer| {
            asked.store(true, Ordering::SeqCst);
            answer(ask, reader, writer);
        }),
        blocked: Box::new(|_| {}),
        doing: Box::new(|_| {}),
        output: Box::new(|_| {}),
        touching: Box::new(|_| {}),
        each: Box::new(|_| Ok(())),
        answer: answerer,
        noticed: Box::new(|_| {}),
        saved: Box::new(|_| {}),
        refused: Box::new(|_| Ok(())),
        tool: Box::new(|_| Ok(())),
        permission: Box::new(|_| None),
        reason: Box::new(|_| {}),
    });
    let env = vec![
        ("PATH".to_owned(), "/usr/bin:/bin".to_owned()),
        (crate::hookwire::SANDBOXED_ENV.to_owned(), "1".to_owned()),
        (
            crate::hookwire::SOCKET_ENV.to_owned(),
            socket.display().to_string(),
        ),
        (crate::hookwire::CHAT_ENV.to_owned(), "7".to_owned()),
        (
            crate::hookwire::TOKEN_ENV.to_owned(),
            token.expose().to_owned(),
        ),
    ];
    (dir, reading, env)
}

fn chat_ctx(root: &Path, env: &[(String, String)]) -> Ctx {
    let pairs: Vec<(&str, &str)> = env.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    Ctx::new(root, Env::of(&pairs))
}

/// The app that runs it: the project's chat 7, as persona `devops`, unwrapped.
fn the_app_runs_it(root: &Path) -> crate::hookwire::SecretExecuting {
    let asker = asker(root, Some("devops"));
    Box::new(move |ask, reader, writer| {
        let (asker, want) = as_tool(asker.clone(), ask.secret_exec);
        serve_wrapped(&asker, want, reader, writer, Wrap::Unwrapped);
    })
}

#[test]
fn inside_a_sandboxed_chat_secret_exec_is_run_by_the_app() {
    let project = project();
    let asked = Arc::new(AtomicBool::new(false));
    let (_dir, _reading, env) = an_app(the_app_runs_it(project.path()), Arc::clone(&asked));
    // The chat cannot read the vault: its file is gone from where the chat looks, and only
    // the app's own process reads it.
    let ctx = chat_ctx(project.path(), &env);
    let req = Request {
        vault: "team".into(),
        env: vec!["X=TOKEN".into()],
        command: sh(r#"test -n "$X" && echo ok"#),
        ..Request::default()
    };
    let mut rec = Rec::default();
    let code = exec::exec(&ctx, &req, &mut rec);
    assert!(asked.load(Ordering::SeqCst), "the app was asked");
    assert_eq!(code, 0, "{:?}", rec.said);
    assert_eq!(String::from_utf8_lossy(&rec.out), "ok\n");
}

#[test]
fn a_refusal_from_the_app_is_the_chats_error_and_nothing_runs_here() {
    let project = project();
    let asked = Arc::new(AtomicBool::new(false));
    let (_dir, _reading, env) = an_app(the_app_runs_it(project.path()), Arc::clone(&asked));
    let ctx = chat_ctx(project.path(), &env);
    let marker = project.path().join("ran-here");
    let req = Request {
        vault: "other".into(),
        env: vec!["X=TOKEN".into()],
        command: sh(&format!("touch {}", marker.display())),
        ..Request::default()
    };
    let mut rec = Rec::default();
    let code = exec::exec(&ctx, &req, &mut rec);
    assert_eq!(code, 1);
    assert!(
        matches!(rec.said.as_slice(), [Say::Err(why)] if why.contains("is not one persona 'devops' may use")),
        "{:?}",
        rec.said
    );
    assert!(!marker.exists());
}

#[test]
fn an_app_with_nothing_that_answers_leaves_the_command_to_run_here() {
    let project = project();
    let asked = Arc::new(AtomicBool::new(false));
    let (_dir, _reading, env) = an_app(
        Box::new(|_, _, writer| not_answered(writer)),
        Arc::clone(&asked),
    );
    let ctx = chat_ctx(project.path(), &env);
    let req = Request {
        vault: "team".into(),
        env: vec!["X=TOKEN".into()],
        command: sh(r#"test -n "$X" && echo local"#),
        ..Request::default()
    };
    let mut rec = Rec::default();
    let code = exec::exec(&ctx, &req, &mut rec);
    assert!(asked.load(Ordering::SeqCst));
    assert_eq!(code, 0, "{:?}", rec.said);
    assert_eq!(String::from_utf8_lossy(&rec.out), "local\n");
}

#[test]
fn a_chat_that_is_not_sandboxed_reads_its_vault_itself() {
    let project = project();
    let asked = Arc::new(AtomicBool::new(false));
    let (_dir, _reading, mut env) = an_app(the_app_runs_it(project.path()), Arc::clone(&asked));
    env.retain(|(k, _)| k != crate::hookwire::SANDBOXED_ENV);
    let ctx = chat_ctx(project.path(), &env);
    let req = Request {
        vault: "team".into(),
        env: vec!["X=TOKEN".into()],
        command: sh(r#"echo "$X""#),
        ..Request::default()
    };
    let mut rec = Rec::default();
    assert_eq!(exec::exec(&ctx, &req, &mut rec), 0);
    assert!(!asked.load(Ordering::SeqCst), "the app was not asked");
    assert_eq!(String::from_utf8_lossy(&rec.out), "***\n");
}

/// What a sandboxed chat's `purlis secret exec` prints when it was asked with `mode`'s flag,
/// `--stream` or `--exec`, to run `script` with `TOKEN` as `$X`: run by the app, which masks
/// what the child writes as it comes (#1407).
fn printed_in_a_chat_by(mode: &str, script: &str) -> (i32, String, String) {
    let project = project();
    let asked = Arc::new(AtomicBool::new(false));
    let (_dir, _reading, env) = an_app(the_app_runs_it(project.path()), Arc::clone(&asked));
    let ctx = chat_ctx(project.path(), &env);
    let req = Request {
        vault: "team".into(),
        env: vec!["X=TOKEN".into()],
        stream: mode == "--stream",
        exec: mode == "--exec",
        command: sh(script),
        ..Request::default()
    };
    let mut rec = Rec::default();
    let code = exec::exec(&ctx, &req, &mut rec);
    assert!(asked.load(Ordering::SeqCst), "{mode}: the app was asked");
    (
        code,
        String::from_utf8_lossy(&rec.out).into_owned(),
        String::from_utf8_lossy(&rec.err).into_owned(),
    )
}

/// A value the child prints whole, on stdout, comes back masked under `--stream` and `--exec`
/// alike.
#[test]
fn a_value_printed_whole_is_masked_under_stream_and_exec() {
    for mode in ["--stream", "--exec"] {
        let (code, out, err) = printed_in_a_chat_by(mode, r#"echo "leak: $X"; echo done"#);
        assert_eq!(code, 0, "{mode}: {err}");
        assert_eq!(out, "leak: ***\ndone\n", "{mode}");
        assert!(!out.contains(TOKEN) && !err.contains(TOKEN), "{mode}");
    }
}

/// A value the child writes in two halves, a pause between them, reaches the app in two
/// reads of its pipe: neither half is shown, under `--stream` and `--exec` alike.
#[test]
fn a_value_split_across_two_reads_is_masked_under_stream_and_exec() {
    // `s3cret-value`, as `s3cret` and then `-value`.
    let script =
        r#"printf 'before %s' "${X%??????}"; sleep 0.3; printf '%s after\n' "${X#??????}""#;
    for mode in ["--stream", "--exec"] {
        let (code, out, err) = printed_in_a_chat_by(mode, script);
        assert_eq!(code, 0, "{mode}: {err}");
        assert_eq!(out, "before *** after\n", "{mode}");
        assert!(!out.contains("s3cret") && !out.contains("-value"), "{mode}");
    }
}

/// A value on stderr is masked as one on stdout is, split or whole, and stays on stderr,
/// under `--stream` and `--exec` alike.
#[test]
fn a_value_printed_on_stderr_is_masked_under_stream_and_exec() {
    let script = r#"echo "$X" >&2; printf '%s' "${X%??????}" >&2; sleep 0.3; printf '%s\n' "${X#??????}" >&2; echo ok; exit 3"#;
    for mode in ["--stream", "--exec"] {
        let (code, out, err) = printed_in_a_chat_by(mode, script);
        assert_eq!(code, 3, "{mode}: the child's own status");
        assert_eq!(out, "ok\n", "{mode}");
        assert_eq!(err, "***\n***\n", "{mode}");
        assert!(!err.contains("s3cret") && !err.contains("-value"), "{mode}");
    }
}

/// The asker's half against the app's, on a connection pair: the line the chat writes is the
/// one the app reads, token and all, and what the app writes back is what the chat prints.
#[test]
fn what_the_chat_writes_the_app_reads_and_what_the_app_writes_the_chat_prints() {
    let project = project();
    let (chat_end, app_end) = std::os::unix::net::UnixStream::pair().unwrap();
    let asker = asker(project.path(), Some("devops"));
    let app = std::thread::spawn(move || {
        let mut reader = std::io::BufReader::new(app_end.try_clone().unwrap());
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let mut value: Value = serde_json::from_str(&line).unwrap();
        let token = value.as_object_mut().unwrap().remove("token");
        let ask: Ask = serde_json::from_value(value).unwrap();
        let (asker, want) = as_tool(asker, ask.secret_exec);
        serve_wrapped(
            &asker,
            want,
            Box::new(reader),
            Box::new(app_end),
            Wrap::Unwrapped,
        );
        (ask.chat, token)
    });
    let env = [("PATH", "/usr/bin:/bin")];
    let ctx = Ctx::new(project.path(), Env::of(&env));
    let req = Request {
        vault: "team".into(),
        env: vec!["X=TOKEN".into()],
        ..Request::default()
    };
    let mut rec = Rec::default();
    let code = converse(
        &ctx,
        &req,
        &sh(r#"test -n "$X" && echo ok; echo "$X" >&2; exit 4"#),
        7,
        Some(crate::hookwire::ChatToken::from("tok")),
        chat_end,
        &mut rec,
    );
    assert_eq!(code, Some(4), "{:?}", rec.said);
    assert_eq!(String::from_utf8_lossy(&rec.out), "ok\n");
    assert_eq!(String::from_utf8_lossy(&rec.err), "***\n");
    let (chat, token) = app.join().unwrap();
    assert_eq!(chat, 7);
    assert_eq!(token, Some(Value::String("tok".into())));
}

/// The app's half of a connection pair, serving whatever the chat's half asks for chat 7 as
/// persona `devops`, unwrapped.
fn the_app_serves(
    root: &Path,
    app_end: std::os::unix::net::UnixStream,
) -> std::thread::JoinHandle<()> {
    let asker = asker(root, Some("devops"));
    std::thread::spawn(move || {
        let mut reader = std::io::BufReader::new(app_end.try_clone().unwrap());
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let mut value: Value = serde_json::from_str(&line).unwrap();
        value.as_object_mut().unwrap().remove("token");
        let ask: Ask = serde_json::from_value(value).unwrap();
        let (asker, want) = as_tool(asker, ask.secret_exec);
        serve_wrapped(
            &asker,
            want,
            Box::new(reader),
            Box::new(app_end),
            Wrap::Unwrapped,
        );
    })
}

/// #1407: a value longer than one frame holds, base64 and all, never cuts the run short. The
/// output the mask holds back while a value could still be completing (as long as the value,
/// all of it sent once the output ends) is sent in frames under the cap, so the chat prints
/// all of it, masked, and the child's own status.
#[test]
fn output_past_what_one_frame_holds_comes_back_whole_and_masked() {
    let project = project();
    let long = "k8s-s3cret-".repeat(20 * 1024);
    assert!(long.len() > 190 * 1024);
    std::fs::write(
        project.path().join("team.json"),
        serde_json::json!({ "LONG": long }).to_string(),
    )
    .unwrap();
    let (chat_end, app_end) = std::os::unix::net::UnixStream::pair().unwrap();
    let app = the_app_serves(project.path(), app_end);
    let ctx = Ctx::new(project.path(), Env::of(&[("PATH", "/usr/bin:/bin")]));
    let req = Request {
        vault: "team".into(),
        file: vec!["F=LONG".into()],
        ..Request::default()
    };
    let mut rec = Rec::default();
    let code = converse(
        &ctx,
        &req,
        &sh(r#"cat "$F"; echo; head -c 300000 /dev/zero | tr '\0' a; echo done >&2; exit 5"#),
        7,
        None,
        chat_end,
        &mut rec,
    );
    app.join().unwrap();
    assert_eq!(code, Some(5), "{:?}", rec.said);
    let out = String::from_utf8(rec.out).unwrap();
    assert_eq!(out.len(), 300_000 + "***\n".len(), "{:?}", rec.said);
    assert_eq!(out, format!("***\n{}", "a".repeat(300_000)));
    assert_eq!(String::from_utf8_lossy(&rec.err), "done\n");
}

/// #1407, train 79 review: a value whose bytes straddle the point a frame is split at is masked
/// whole. The split is made after the mask, so no frame ever carries a piece of it. A declared
/// tool is handed one value (D-PE-ruling-2), so that value is the long one, printed across the
/// split.
#[test]
fn a_value_across_the_split_between_two_frames_is_masked_whole() {
    let project = project();
    // A long value makes the mask hold the output back until the end, so it is sent at once,
    // in frames split at 128 KiB; the value sits across that split.
    let long = format!("zq7-straddle-9vx{}", "k8s-s3cret-".repeat(20 * 1024));
    std::fs::write(
        project.path().join("team.json"),
        serde_json::json!({ "LONG": long }).to_string(),
    )
    .unwrap();
    let (chat_end, app_end) = std::os::unix::net::UnixStream::pair().unwrap();
    let app = the_app_serves(project.path(), app_end);
    let ctx = Ctx::new(project.path(), Env::of(&[("PATH", "/usr/bin:/bin")]));
    let req = Request {
        vault: "team".into(),
        file: vec!["L=LONG".into()],
        ..Request::default()
    };
    let before = 128 * 1024 - 5;
    let mut rec = Rec::default();
    let code = converse(
        &ctx,
        &req,
        &sh(&format!(
            r#"head -c {before} /dev/zero | tr '\0' a; cat "$L"; head -c 70000 /dev/zero | tr '\0' b"#
        )),
        7,
        None,
        chat_end,
        &mut rec,
    );
    app.join().unwrap();
    assert_eq!(code, Some(0), "{:?}", rec.said);
    let out = String::from_utf8(rec.out).unwrap();
    assert!(!out.contains("zq7") && !out.contains("s3cret") && !out.contains("straddle"));
    assert_eq!(
        out,
        format!("{}***{}", "a".repeat(before), "b".repeat(70_000))
    );
}

/// #1407: a frame longer than the cap is refused as the app having stopped answering, and the
/// chat's half reads no more of it than the cap: what the app wrote past that, it never took.
#[test]
fn a_frame_past_the_cap_is_refused_without_being_read_whole() {
    use std::io::Write as _;
    let project = project();
    let (chat_end, app_end) = std::os::unix::net::UnixStream::pair().unwrap();
    let app = std::thread::spawn(move || {
        let mut reader = std::io::BufReader::new(app_end.try_clone().unwrap());
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let mut app_end = app_end;
        let mut started = serde_json::to_vec(&Frame::Started).unwrap();
        started.push(b'\n');
        app_end.write_all(&started).unwrap();
        // One frame of up to 16 MiB, whose line never ends.
        let piece = vec![b'A'; 64 * 1024];
        let mut taken = 0usize;
        for _ in 0..256 {
            match app_end.write_all(&piece) {
                Ok(()) => taken += piece.len(),
                Err(_) => break,
            }
        }
        taken
    });
    let ctx = Ctx::new(project.path(), Env::of(&[("PATH", "/usr/bin:/bin")]));
    let req = Request {
        vault: "team".into(),
        ..Request::default()
    };
    let mut rec = Rec::default();
    let code = converse(&ctx, &req, &sh("true"), 7, None, chat_end, &mut rec);
    let taken = app.join().unwrap();
    assert_eq!(code, Some(1), "{:?}", rec.said);
    assert!(
        matches!(rec.said.as_slice(), [Say::Err(why)] if why.contains("stopped answering")),
        "{:?}",
        rec.said
    );
    assert!(
        taken < 4 * 1024 * 1024,
        "the chat's half took {taken} bytes of a frame it could not use"
    );
}

#[test]
fn a_vault_the_persona_names_only_in_its_own_file_is_not_opened_for_a_chat() {
    let project = project();
    let dir = project.path().join("personas/ops");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("persona.md"),
        "---\nname: ops\nvault: other\n---\n# ops\n",
    )
    .unwrap();
    let ctx = Ctx::new(project.path(), Env::of(&[]));
    assert_eq!(
        cmd::persona_vault(&ctx, "ops").as_deref(),
        Ok("other"),
        "the file names it"
    );
    let why = authorise(&ctx, Some("ops"), "other").unwrap_err();
    assert!(why.contains("a chat can edit that file"), "{why}");
    assert_eq!(authorise(&ctx, Some("devops"), "team"), Ok(()));
}

/// D-1407-9: a `secret exec` carrying the chat's token from a process outside the chat is told
/// why, and never falls back to a run here that would only meet the vault's denial.
#[test]
fn from_outside_the_chat_secret_exec_says_why_and_runs_nothing() {
    use crate::hookwire::{Hearing, Listener, Program};
    let project = project();
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("hooks.sock");
    let listener = Listener::bind(dir.path(), &socket).unwrap();
    // The chat's program is a process this test is not inside.
    let mut program = crate::forklock::spawn(
        std::process::Command::new("/bin/sleep")
            .arg("30")
            .stdin(std::process::Stdio::null()),
    )
    .unwrap();
    let token = listener.tokens().issue(7).unwrap();
    listener
        .tokens()
        .bind(7, Program::of(program.id()).expect("the program, read"));
    let _reading = listener.hear(Hearing {
        serve: crate::hookwire::serve::refusing(),
        build_slot: crate::buildslots::unpooled(),
        secret_exec: Box::new(|_, _, _| panic!("nothing outside the chat is run")),
        blocked: Box::new(|_| {}),
        doing: Box::new(|_| {}),
        output: Box::new(|_| {}),
        touching: Box::new(|_| {}),
        each: Box::new(|_| Ok(())),
        answer: Box::new(|_, _| crate::hookwire::Answer::No { why: String::new() }),
        noticed: Box::new(|_| {}),
        saved: Box::new(|_| {}),
        refused: Box::new(|_| Ok(())),
        tool: Box::new(|_| Ok(())),
        permission: Box::new(|_| None),
        reason: Box::new(|_| {}),
    });
    let env = vec![
        ("PATH".to_owned(), "/usr/bin:/bin".to_owned()),
        (crate::hookwire::SANDBOXED_ENV.to_owned(), "1".to_owned()),
        (
            crate::hookwire::SOCKET_ENV.to_owned(),
            socket.display().to_string(),
        ),
        (crate::hookwire::CHAT_ENV.to_owned(), "7".to_owned()),
        (
            crate::hookwire::TOKEN_ENV.to_owned(),
            token.expose().to_owned(),
        ),
    ];
    let marker = project.path().join("ran-here");
    let req = Request {
        vault: "team".into(),
        env: vec!["X=TOKEN".into()],
        command: sh(&format!("touch {}", marker.display())),
        ..Request::default()
    };
    let mut rec = Rec::default();
    let code = exec::exec(&chat_ctx(project.path(), &env), &req, &mut rec);
    assert_eq!(code, 1);
    assert!(
        matches!(rec.said.as_slice(), [Say::Err(why)] if why == crate::hookwire::OUTSIDE_THE_CHAT),
        "{:?}",
        rec.said
    );
    assert!(!marker.exists(), "no run here, nor in the app");
    let _ = program.kill();
    let _ = program.wait();
}

// ---- a refused vault offers a way forward, and `vault list` from a chat (#1430) ------------

/// A project as [`project`]'s, with a third vault, `ops`, tagged for persona `ops`, which the
/// project defines.
fn project_with_ops() -> tempfile::TempDir {
    let tmp = project();
    let root = tmp.path();
    std::fs::create_dir_all(root.join("personas/ops")).unwrap();
    std::fs::write(
        root.join("personas/ops/persona.md"),
        "---\nname: ops\n---\n\nOps.\n",
    )
    .unwrap();
    std::fs::write(
        root.join("vaults.json"),
        serde_json::json!({ "vaults": {
            "team": {"provider": "plain-file", "config": {"file": "team.json"}, "persona": "devops"},
            "other": {"provider": "plain-file", "config": {"file": "other.json"}},
            "ops": {"provider": "plain-file", "config": {"file": "team.json"}, "persona": "ops"},
        }})
        .to_string(),
    )
    .unwrap();
    tmp
}

/// The one refusal `frames` is.
fn refusal(frames: &[Frame]) -> &str {
    let [Frame::Refused { why, code: 1 }] = frames else {
        panic!("one refusal: {frames:?}");
    };
    why
}

/// `echo ok` with the vault's `TOKEN`, asked of `vault`.
fn wants_token(root: &Path, vault: &str) -> Wanted {
    let mut want = wanted(root, vault, sh(r#"test -n "$X" && echo ok"#));
    want.env = vec!["X=TOKEN".into()];
    want
}

/// An administrator's policy for this test's thread, put back to none when dropped.
struct Policed;

impl Policed {
    fn by(json: &str) -> Self {
        crate::sandbox::policy::set_for_this_test(crate::sandbox::policy::Locks::parse(
            json,
            Path::new("/etc/purlis/policy.json"),
        ));
        Self
    }
}

impl Drop for Policed {
    fn drop(&mut self) {
        crate::sandbox::policy::set_for_this_test(crate::sandbox::policy::Locks::none());
    }
}

#[test]
fn a_vault_tagged_for_another_persona_is_refused_naming_both_ways_forward() {
    let project = project_with_ops();
    let root = project.path();
    let frames = served(&asker(root, Some("devops")), wants_token(root, "ops"));
    assert_eq!(
        refusal(&frames),
        "vault 'ops' is not one persona 'devops' may use, so purlis did not open it (it may use \
         'team'). Two ways forward: ask the operator to press Allow on this chat's vault notice, \
         then run the command again (no restart is needed); or, to have 'ops', the persona the \
         vault is tagged for, do the work, dispatch to it: `purlis dispatch --to ops`. A chat's \
         persona is fixed for its life, so nothing run in this chat changes which vaults it may \
         use. This run is devops's tool sh, declared at \
         sandbox.personas.devops.tools.sh in charter.toml."
    );
}

#[test]
fn a_refusal_never_suggests_changing_the_chats_own_persona() {
    let project = project_with_ops();
    let root = project.path();
    for vault in ["ops", "other"] {
        let frames = served(&asker(root, Some("devops")), wants_token(root, vault));
        let why = refusal(&frames);
        assert!(!why.contains("persona use"), "{why}");
        assert!(!why.contains("vault add"), "{why}");
        assert!(why.contains("fixed for its life"), "{why}");
    }
}

#[test]
fn a_vault_tagged_for_nobody_names_the_one_way_forward() {
    let project = project_with_ops();
    let root = project.path();
    let frames = served(&asker(root, Some("devops")), wants_token(root, "other"));
    let why = refusal(&frames);
    assert!(why.contains("The way forward: ask the operator"), "{why}");
    assert!(!why.contains("--persona"), "nobody to hand off to: {why}");
}

#[test]
fn a_tag_that_names_no_persona_the_project_defines_offers_no_dispatch() {
    // The registry's tag is any text its committed half holds (#1057 allows a label), so a
    // dispatch is named only for a persona the project defines.
    let project = project_with_ops();
    let root = project.path();
    std::fs::write(
        root.join("vaults.json"),
        serde_json::json!({ "vaults": {
            "team": {"provider": "plain-file", "config": {"file": "team.json"}, "persona": "devops"},
            "label": {"provider": "plain-file", "config": {"file": "team.json"},
                      "persona": "the platform team"},
            "unknown": {"provider": "plain-file", "config": {"file": "team.json"},
                        "persona": "ghost"},
        }})
        .to_string(),
    )
    .unwrap();
    let ctx = Ctx::new(root, Env::of(&[]));
    for vault in ["label", "unknown"] {
        let not = not_tagged(&ctx, Some("devops"), vault).expect("still one to allow");
        assert_eq!(dispatchable(&ctx, &not), None, "{vault}");
        let frames = served(&asker(root, Some("devops")), wants_token(root, vault));
        let why = refusal(&frames);
        assert!(why.contains("The way forward: ask the operator"), "{why}");
        assert!(!why.contains("dispatch"), "{why}");
        assert!(!why.contains("--persona"), "{why}");
    }
    let ops = NotTagged {
        vault: "ops".into(),
        persona: "devops".into(),
        tagged_for: Some("ops".into()),
    };
    assert_eq!(dispatchable(&ctx, &ops).as_deref(), Some("ops"));
}

#[test]
fn a_vault_you_allowed_for_the_persona_runs_the_same_command_with_no_restart() {
    let project = project_with_ops();
    let root = project.path();
    // One chat, as the app recorded it when it started: never rebuilt below.
    let chat = asker(root, Some("devops"));
    assert!(matches!(
        served(&chat, wants_token(root, "ops")).as_slice(),
        [Frame::Refused { .. }]
    ));
    assert_eq!(
        not_tagged(&Ctx::new(root, chat.env.clone()), Some("devops"), "ops"),
        Some(NotTagged {
            vault: "ops".into(),
            persona: "devops".into(),
            tagged_for: Some("ops".into()),
        })
    );

    crate::sandbox::local::grant_vault(root, "ops", "devops").unwrap();

    let frames = served(&chat, wants_token(root, "ops"));
    assert_eq!(frames.last(), Some(&Frame::Exit(0)), "{frames:?}");
    assert_eq!(stdout(&frames), "ok\n");
    assert_eq!(
        not_tagged(&Ctx::new(root, chat.env.clone()), Some("devops"), "ops"),
        None,
        "nothing left to allow"
    );
    // The registry is as it was: the grant is this machine's, beside it.
    let registry: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(root.join("vaults.json")).unwrap()).unwrap();
    assert_eq!(registry["vaults"]["ops"]["persona"], "ops");
    // And it is for that persona alone.
    assert!(matches!(
        served(&asker(root, Some("steward")), wants_token(root, "ops")).as_slice(),
        [Frame::Refused { .. }]
    ));

    crate::sandbox::local::revoke_vault(root, "ops", "devops").unwrap();
    assert!(
        matches!(
            served(&chat, wants_token(root, "ops")).as_slice(),
            [Frame::Refused { .. }]
        ),
        "a revoke reaches the next run too"
    );
}

#[test]
fn a_grant_for_a_vault_the_registry_no_longer_holds_opens_nothing() {
    let project = project_with_ops();
    let root = project.path();
    crate::sandbox::local::grant_vault(root, "gone", "devops").unwrap();
    let frames = served(&asker(root, Some("devops")), wants_token(root, "gone"));
    // In the registry's own words, with no way forward named: there is no Notice to press
    // Allow on, and nobody to dispatch to. A mistyped name reads the same.
    assert_eq!(
        refusal(&frames),
        "no vault named 'gone'. Register one with `purlis vault add gone`. This run is devops's tool sh, declared at \
         sandbox.personas.devops.tools.sh in charter.toml."
    );
    let typo = served(&asker(root, Some("devops")), wants_token(root, "op"));
    assert_eq!(
        refusal(&typo),
        "no vault named 'op'. Register one with `purlis vault add op`. This run is devops's tool sh, declared at \
         sandbox.personas.devops.tools.sh in charter.toml."
    );
    for why in [refusal(&frames), refusal(&typo)] {
        assert!(!why.contains("Allow"), "{why}");
        assert!(!why.contains("way forward"), "{why}");
        assert!(!why.contains("dispatch"), "{why}");
    }
    assert_eq!(
        not_tagged(&Ctx::new(root, Env::of(&[])), Some("devops"), "op"),
        None
    );
    assert_eq!(
        not_tagged(&Ctx::new(root, Env::of(&[])), Some("devops"), "gone"),
        None,
        "and nothing is offered for it"
    );
}

#[test]
fn policy_can_forbid_the_allow_and_takes_a_grant_already_made_away() {
    let project = project_with_ops();
    let root = project.path();
    crate::sandbox::local::grant_vault(root, "ops", "devops").unwrap();
    let _policy = Policed::by(r#"{"owner": "IT", "sandbox": {"vault-grants": false}}"#);
    let frames = served(&asker(root, Some("devops")), wants_token(root, "ops"));
    let why = refusal(&frames);
    assert!(
        why.contains(
            "Policy forbids allowing a persona a vault it is not tagged for. Locked by policy, \
             set by IT in /etc/purlis/policy.json. The way forward: to have 'ops', the persona \
             the vault is tagged for, do the work, dispatch to it: `purlis dispatch --to ops`."
        ),
        "{why}"
    );
    assert!(!why.contains("press Allow"), "{why}");
    // A vault the registry tags for the persona is not a grant, and still opens.
    let frames = served(&asker(root, Some("devops")), wants_token(root, "team"));
    assert_eq!(frames.last(), Some(&Frame::Exit(0)), "{frames:?}");
}

#[test]
fn nothing_a_chats_line_says_changes_its_persona_or_tags_a_vault() {
    let project = project_with_ops();
    let root = project.path();
    // The line a chat would forge: a persona and a grant beside what `secret exec` sends.
    let forged = serde_json::json!({
        "chat": 7,
        "persona": "ops",
        "allow": {"vault": "ops", "persona": "devops"},
        "secret_exec": {
            "vault": "ops",
            "persona": "ops",
            "tagged_for": "devops",
            "grant": true,
            "env": ["X=TOKEN"],
            "command": ["/bin/sh", "-c", "echo ok"],
            "cwd": root.join("work"),
            "environment": [["PATH", "/usr/bin:/bin"], ["PURLIS_PERSONA", "ops"],
                            ["CHARTER_PERSONA", "ops"]],
        },
    });
    let ask: Ask = serde_json::from_value(forged).expect("read as a secret exec");
    let frames = served(&asker(root, Some("devops")), ask.secret_exec);
    assert!(
        refusal(&frames).starts_with("vault 'ops' is not one persona 'devops' may use"),
        "the app's record of the chat decides: {frames:?}"
    );
    assert_eq!(crate::sandbox::local::granted_vaults(root), Vec::new());
    let registry: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(root.join("vaults.json")).unwrap()).unwrap();
    assert_eq!(registry["vaults"]["ops"]["persona"], "ops");
}

#[test]
fn the_app_lists_every_vault_with_its_tag_and_whether_the_persona_may_use_it() {
    let project = project_with_ops();
    let root = project.path();
    crate::sandbox::local::grant_vault(root, "other", "devops").unwrap();
    let said = listed(&Ctx::new(root, Env::of(&[])), Some("devops")).unwrap();
    let row = |name: &str, persona: Option<&str>, usable| Listed {
        name: name.into(),
        provider: "plain-file".into(),
        persona: persona.map(str::to_owned),
        usable,
    };
    assert_eq!(
        said,
        vec![
            row("ops", Some("ops"), false),
            row("other", None, true),
            row("team", Some("devops"), true),
        ]
    );
    // Nothing of a vault's contents or of where it is kept is in the answer.
    let wire = serde_json::to_string(&said).unwrap();
    for never in [TOKEN, "TOKEN", "team.json", "other.json", "config"] {
        assert!(!wire.contains(never), "{never} in {wire}");
    }
    // A chat on no persona may use none.
    assert!(
        listed(&Ctx::new(root, Env::of(&[])), None)
            .unwrap()
            .iter()
            .all(|one| !one.usable)
    );
    // And under the policy lock a grant made here lists as it opens: not at all.
    let _policy = Policed::by(r#"{"sandbox": {"vault-grants": false}}"#);
    assert_eq!(
        listed(&Ctx::new(root, Env::of(&[])), Some("devops")).unwrap(),
        vec![
            row("ops", Some("ops"), false),
            row("other", None, false),
            row("team", Some("devops"), true),
        ]
    );
}

/// The table a chat reads for [`project_with_ops`], as persona `devops`.
const LISTED_FOR_DEVOPS: &str = "VAULT  PROVIDER    PERSONA  THIS CHAT\n\
                                 -----  ----------  -------  ---------\n\
                                 ops    plain-file  ops      not allowed\n\
                                 other  plain-file  —        not allowed\n\
                                 team   plain-file  devops   may use\n";

#[test]
fn a_chat_reads_each_vault_its_tag_and_whether_it_may_use_it_and_the_ways_forward() {
    let project = project_with_ops();
    let vaults = listed(&Ctx::new(project.path(), Env::of(&[])), Some("devops")).unwrap();
    let said = |listing: Listing| {
        let mut rec = Rec::default();
        super::super::vaultcmd::list_for_a_chat(&listing, &mut rec);
        (String::from_utf8_lossy(&rec.out).into_owned(), rec.said)
    };
    let devops = |vaults: &[Listed], allow_locked| Listing {
        persona: Some("devops".into()),
        vaults: vaults.to_vec(),
        allow_locked,
    };
    let (out, lines) = said(devops(&vaults, false));
    assert_eq!(out, LISTED_FOR_DEVOPS);
    assert_eq!(
        lines,
        vec![
            Say::Info("This chat runs as 'devops'.".into()),
            Say::Info(super::super::vaultcmd::NOT_ALLOWED_ROUTES.into()),
        ]
    );
    // Where policy forbids the Allow, it is not named: only the dispatch is.
    let (out, lines) = said(devops(&vaults, true));
    assert_eq!(out, LISTED_FOR_DEVOPS);
    assert_eq!(
        lines[1],
        Say::Info(super::super::vaultcmd::NOT_ALLOWED_ROUTES_LOCKED.into())
    );
    assert!(!super::super::vaultcmd::NOT_ALLOWED_ROUTES_LOCKED.contains("Allow"));
    assert!(super::super::vaultcmd::NOT_ALLOWED_ROUTES.contains("press Allow"));
    // With nothing refused there is no way forward to name, and a chat on no persona says so.
    let (_, lines) = said(devops(&vaults[2..], false));
    assert_eq!(lines, vec![Say::Info("This chat runs as 'devops'.".into())]);
    let (_, lines) = said(Listing {
        persona: None,
        vaults: Vec::new(),
        allow_locked: false,
    });
    assert_eq!(lines, vec![Say::Info("No vaults configured.".into())]);
}

/// The app's answer to every ask: the vaults of the project at `root`, for a chat it started
/// as `devops`, whatever the line says.
fn the_app_lists(root: &Path) -> crate::hookwire::Answerer {
    let root = root.to_path_buf();
    Box::new(move |_, ask| match ask {
        crate::hookwire::Ask::Vaults { chat: 7 } => {
            match listed(&Ctx::new(&root, Env::of(&[])), Some("devops")) {
                Ok(vaults) => crate::hookwire::Answer::Vaults {
                    persona: Some("devops".into()),
                    vaults,
                    allow_locked: false,
                },
                Err(why) => crate::hookwire::Answer::No { why },
            }
        }
        _ => crate::hookwire::Answer::No {
            why: "not a listing".into(),
        },
    })
}

#[test]
fn what_a_sandboxed_chat_is_compiled_to_denies_it_every_place_a_listing_would_read() {
    // Why `vault list` in a chat is the app's answer: the chat's own sandbox denies it the
    // provider's session and the project's vaults, reads included, on every harness purlis
    // sandboxes on this system. Where it has no wrap for one yet (Codex and opencode off
    // macOS and Linux), no sandboxed chat of it starts, so there is no chat to deny anything.
    let project = project_with_ops();
    let root = project.path().canonicalize().unwrap();
    let home = tempfile::tempdir().unwrap();
    let home = home.path().canonicalize().unwrap();
    for harness in [Harness::ClaudeCode, Harness::Codex, Harness::Opencode] {
        let machine = Machine {
            env: Env::of(&[]),
            home: Some(home.clone()),
            os: Os::this(),
        };
        // Off macOS and Linux, the wrap of Codex and of opencode is refused, by name, and
        // there is no chat to deny anything.
        if harness != Harness::ClaudeCode && !matches!(machine.os, Os::MacOs | Os::Linux) {
            assert_eq!(
                held_to(harness, &root, &machine).err(),
                Some(crate::sandbox::NotStarted::Uncompilable(
                    crate::sandbox::Uncompilable {
                        harness,
                        unheld: crate::sandbox::Unheld::Wrap(machine.os),
                    }
                ))
            );
            continue;
        }
        let confined = confines_of(harness, &root, &machine);
        let denied_to_read = |path: &Path| {
            confined.denied.iter().any(|denial| {
                denial.class == crate::sandbox::Class::Vaults
                    && denial.access == crate::sandbox::Access::ReadWrite
                    && path.starts_with(&denial.path)
            })
        };
        for place in [
            home.join(".config/op/config"),
            home.join(".op/config"),
            Ctx::new(&root, Env::of(&[])).vaults_dir().join("team.json"),
        ] {
            assert!(denied_to_read(&place), "{harness:?}: {}", place.display());
        }
    }
}

#[test]
fn vault_list_in_a_sandboxed_chat_is_the_apps_answer_and_asks_no_provider() {
    let project = project_with_ops();
    let root = project.path();
    let (_dir, _reading, env) = an_app_answering(
        Box::new(|_, _, writer| not_answered(writer)),
        the_app_lists(root),
        Arc::new(AtomicBool::new(false)),
    );
    // The chat's own view of the project has no registry to read at all.
    let elsewhere = tempfile::tempdir().unwrap();
    let mut rec = Rec::default();
    let code = super::super::vaultcmd::list(&chat_ctx(elsewhere.path(), &env), &mut rec);
    assert_eq!(code, 0, "{:?}", rec.said);
    assert_eq!(String::from_utf8_lossy(&rec.out), LISTED_FOR_DEVOPS);
    assert_eq!(
        rec.said,
        vec![
            Say::Info("This chat runs as 'devops'.".into()),
            Say::Info(super::super::vaultcmd::NOT_ALLOWED_ROUTES.into()),
        ]
    );
}

#[test]
fn vault_list_outside_a_sandboxed_chat_asks_no_app() {
    let project = project_with_ops();
    let asked = Arc::new(AtomicBool::new(false));
    let seen = Arc::clone(&asked);
    let (_dir, _reading, mut env) = an_app_answering(
        Box::new(|_, _, writer| not_answered(writer)),
        Box::new(move |_, _| {
            seen.store(true, Ordering::SeqCst);
            crate::hookwire::Answer::No {
                why: "asked".into(),
            }
        }),
        Arc::new(AtomicBool::new(false)),
    );
    env.retain(|(k, _)| k != crate::hookwire::SANDBOXED_ENV);
    assert_eq!(listing_from_the_app(&chat_ctx(project.path(), &env)), None);
    assert!(!asked.load(Ordering::SeqCst));
}

// ----------------------------------------------------------------------------------------
// `secret list <vault>` from a sandboxed chat, answered by the app (qw385)

#[test]
fn the_app_lists_a_vaults_key_names_for_a_persona_that_may_use_it_and_never_a_value() {
    let project = project();
    let root = project.path();
    let ctx = Ctx::new(root, Env::of(&[]));
    let keys = keys_for(&ctx, Some("devops"), "team").expect("its own vault");
    assert_eq!(keys, ["KUBECONFIG", "TOKEN"]);
    let wire = serde_json::to_string(&crate::hookwire::Answer::Keys { keys }).unwrap();
    assert!(
        !wire.contains(TOKEN) && !wire.contains("k8s-s3cret"),
        "{wire}"
    );

    // A vault the persona may not use is refused as a brokered run is, naming the Allow.
    let refused = keys_for(&ctx, Some("devops"), "other").expect_err("not its vault");
    assert!(
        refused.starts_with("vault 'other' is not one persona 'devops' may use"),
        "{refused}"
    );
    assert!(refused.contains("press Allow"), "{refused}");
    // A chat on no persona lists none.
    assert!(keys_for(&ctx, None, "team").is_err());

    // Once the person allows it, the same command lists it, with nothing restarted.
    crate::sandbox::local::grant_vault(root, "other", "devops").unwrap();
    assert_eq!(
        keys_for(&ctx, Some("devops"), "other").expect("allowed"),
        ["TOKEN"]
    );
}

/// The app's answer to a vault's key names: chat 7, as persona `devops`, whatever the line
/// says of anything but the vault.
fn the_app_lists_keys(root: &Path) -> crate::hookwire::Answerer {
    let root = root.to_path_buf();
    Box::new(move |_, ask| match ask {
        crate::hookwire::Ask::Keys { chat: 7, vault } => {
            match keys_for(&Ctx::new(&root, Env::of(&[])), Some("devops"), &vault) {
                Ok(keys) => crate::hookwire::Answer::Keys { keys },
                Err(why) => crate::hookwire::Answer::No { why },
            }
        }
        _ => crate::hookwire::Answer::No {
            why: "not a key listing".into(),
        },
    })
}

#[test]
fn secret_list_in_a_sandboxed_chat_is_the_apps_answer_after_an_allow_and_refused_before() {
    // Screenshot 42: the vault was allowed, and `secret list` still read the vault file
    // itself, which the chat's sandbox denies. Now the app answers it.
    let project = project();
    let root = project.path();
    let (_dir, _reading, env) = an_app_answering(
        Box::new(|_, _, writer| not_answered(writer)),
        the_app_lists_keys(root),
        Arc::new(AtomicBool::new(false)),
    );
    // The chat's own view has no vault to read at all.
    let elsewhere = tempfile::tempdir().unwrap();
    let chat = chat_ctx(elsewhere.path(), &env);

    let mut rec = Rec::default();
    let code = super::super::cmd::list(&chat, "other", &mut rec);
    assert_eq!(code, 1);
    assert!(rec.out.is_empty());
    let said = format!("{:?}", rec.said);
    assert!(said.contains("press Allow"), "{said}");

    crate::sandbox::local::grant_vault(root, "other", "devops").unwrap();
    let mut rec = Rec::default();
    let code = super::super::cmd::list(&chat, "other", &mut rec);
    assert_eq!(code, 0, "{:?}", rec.said);
    assert_eq!(String::from_utf8_lossy(&rec.out), "TOKEN\n");
}

#[test]
fn secret_list_outside_a_sandboxed_chat_asks_no_app() {
    let project = project();
    let asked = Arc::new(AtomicBool::new(false));
    let seen = Arc::clone(&asked);
    let (_dir, _reading, mut env) = an_app_answering(
        Box::new(|_, _, writer| not_answered(writer)),
        Box::new(move |_, _| {
            seen.store(true, Ordering::SeqCst);
            crate::hookwire::Answer::No {
                why: "asked".into(),
            }
        }),
        Arc::new(AtomicBool::new(false)),
    );
    env.retain(|(k, _)| k != crate::hookwire::SANDBOXED_ENV);
    assert_eq!(
        keys_from_the_app(&chat_ctx(project.path(), &env), "team"),
        None
    );
    assert!(!asked.load(Ordering::SeqCst));
}

/// An app that takes every ask and answers it only after the chat has stopped waiting.
fn an_app_too_slow_to_answer() -> crate::hookwire::Answerer {
    Box::new(|_, _| {
        std::thread::sleep(A_KEY_LISTING_TAKES_AT_MOST + Duration::from_secs(1));
        crate::hookwire::Answer::No { why: "late".into() }
    })
}

#[test]
fn an_app_that_does_not_answer_in_time_is_said_and_the_vault_is_never_read_here() {
    // The vault is readable where the chat runs, so a read here would list it: once the ask
    // was sent from a sandboxed chat, only the app's answer counts (review of #1967).
    let project = project();
    let (_dir, _reading, env) = an_app_answering(
        Box::new(|_, _, writer| not_answered(writer)),
        an_app_too_slow_to_answer(),
        Arc::new(AtomicBool::new(false)),
    );
    let chat = chat_ctx(project.path(), &env);

    let mut rec = Rec::default();
    let code = super::super::cmd::list(&chat, "team", &mut rec);
    assert_eq!(code, 1);
    assert!(rec.out.is_empty(), "nothing listed here: {:?}", rec.out);
    let said = format!("{:?}", rec.said);
    assert!(said.contains(NOT_IN_TIME), "{said}");

    let mut rec = Rec::default();
    let code = super::super::vaultcmd::list(&chat, &mut rec);
    assert_eq!(code, 1);
    assert!(rec.out.is_empty(), "nothing listed here: {:?}", rec.out);
    let said = format!("{:?}", rec.said);
    assert!(said.contains(NOT_IN_TIME), "{said}");
}

#[test]
fn an_app_that_closes_without_answering_is_an_older_app_and_the_vault_is_never_read_here() {
    // An app older than the ask cannot read the line, and closes the connection unanswered.
    let project = project();
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("hooks.sock");
    let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
    let older = std::thread::spawn(move || {
        for _ in 0..2 {
            let (stream, _) = listener.accept().unwrap();
            let mut line = String::new();
            let _ = std::io::BufReader::new(&stream).read_line(&mut line);
        }
    });
    let env = vec![
        (crate::hookwire::SANDBOXED_ENV.to_owned(), "1".to_owned()),
        (
            crate::hookwire::SOCKET_ENV.to_owned(),
            socket.display().to_string(),
        ),
        (crate::hookwire::CHAT_ENV.to_owned(), "7".to_owned()),
    ];
    let chat = chat_ctx(project.path(), &env);

    let mut rec = Rec::default();
    assert_eq!(super::super::cmd::list(&chat, "team", &mut rec), 1);
    assert!(rec.out.is_empty());
    let said = format!("{:?}", rec.said);
    assert!(said.contains(OLDER_APP), "{said}");

    let mut rec = Rec::default();
    assert_eq!(super::super::vaultcmd::list(&chat, &mut rec), 1);
    assert!(rec.out.is_empty());
    let said = format!("{:?}", rec.said);
    assert!(said.contains(OLDER_APP), "{said}");
    older.join().unwrap();

    // An app that reads lines it does not know says so (#1333): that is an older app too.
    let (_dir, _reading, env) = an_app_answering(
        Box::new(|_, _, writer| not_answered(writer)),
        Box::new(|_, _| crate::hookwire::Answer::No {
            why: crate::hookwire::UNKNOWN_LINE.into(),
        }),
        Arc::new(AtomicBool::new(false)),
    );
    let mut rec = Rec::default();
    assert_eq!(
        super::super::cmd::list(&chat_ctx(project.path(), &env), "team", &mut rec),
        1
    );
    assert!(rec.out.is_empty());
    let said = format!("{:?}", rec.said);
    assert!(said.contains(OLDER_APP), "{said}");
}

#[test]
fn a_sandboxed_chat_is_refused_reading_a_value_with_the_route_that_works() {
    let project = project();
    let root = project.path();
    let chat = Ctx::new(root, Env::of(&[(crate::hookwire::SANDBOXED_ENV, "1")]));
    let route = if runs_a_chats_command_here() {
        "purlis secret exec team --env NAME=key -- <tool>"
    } else {
        "terminal outside the chat"
    };
    let mut rec = Rec::default();
    let code = super::super::cmd::get(&chat, "team", "TOKEN", true, true, &mut rec);
    assert_eq!(code, 1);
    assert!(rec.out.is_empty(), "nothing of the value");
    let said = format!("{:?}", rec.said);
    assert!(said.contains("does not read a vault's values"), "{said}");
    assert!(said.contains("no Allow changes that"), "{said}");
    assert!(said.contains("purlis secret list team"), "{said}");
    assert!(said.contains(route), "{said}");
    assert!(!said.contains("again"), "never 'run it again': {said}");
    assert!(!said.contains(TOKEN), "{said}");

    // Outside a sandboxed chat the person's own read goes on.
    let person = Ctx::new(root, Env::of(&[]));
    let mut rec = Rec::default();
    assert_eq!(
        super::super::cmd::get(&person, "team", "TOKEN", false, false, &mut rec),
        0,
        "{:?}",
        rec.said
    );
}

// ----------------------------------------------------------------------------------------
// a host the run's sandbox refused (the brokered half of the block flow, #1338/#1342)

/// What a brokered command's own output gives the chat when the run's proxy refused its host:
/// a client's word for the `403` (kubectl's "Forbidden"), which names no host and is no
/// refusal the chat's block hook knows. So the chat alone can raise no Notice for it.
#[test]
fn a_clients_word_for_the_runs_refusal_names_no_block_the_chat_could_raise() {
    let payload = serde_json::json!({
        "tool_name": "Bash",
        "tool_input": {"command": "purlis secret exec devops -- kubectl get nodes"},
        "tool_response": {
            "stdout": "",
            "stderr": "Unable to connect to the server: Forbidden\n",
        },
    });
    let place = crate::sandboxblock::Place {
        root: Path::new("/plane"),
        chat: Path::new("/plane/workspaces/runners"),
        cwd: Path::new("/plane/workspaces/runners"),
        home: None,
    };
    assert_eq!(crate::sandboxblock::detect(&payload, &place), Vec::new());
}

/// Every frame, and every block told for the chat's Notice, of `wanted` served unwrapped with
/// the run's proxy refusing `refused` (`host:port`) while it runs.
fn served_refusing(
    asker: &Asker,
    wanted: Wanted,
    refused: &'static str,
) -> (Vec<Frame>, Vec<RunBlocked>) {
    let (reader, _keep) = held_open();
    let wire = Wire::default();
    let told: Arc<Mutex<Vec<RunBlocked>>> = Arc::default();
    let (asker, wanted) = as_tool(asker.clone(), wanted);
    serve_in(
        &asker,
        wanted,
        reader,
        Box::new(wire.clone()),
        Wrap::Refusing(refused),
        {
            let told = Arc::clone(&told);
            Arc::new(move |block| told.lock().unwrap().push(block))
        },
    );
    let frames = String::from_utf8(wire.0.lock().unwrap().clone())
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).expect("every line is a frame"))
        .collect();
    let told = told.lock().unwrap().clone();
    (frames, told)
}

fn notes(frames: &[Frame]) -> Vec<String> {
    frames
        .iter()
        .filter_map(|frame| match frame {
            Frame::Note(note) => Some(note.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_host_the_runs_sandbox_refused_raises_the_asking_chats_block_naming_it_whole() {
    let project = project();
    let host = "api.cluster.example-k8s.com:6443";
    let (frames, told) = served_refusing(
        &asker(project.path(), Some("devops")),
        wanted(
            project.path(),
            "team",
            sh("echo 'Unable to connect to the server: Forbidden' >&2; exit 1"),
        ),
        "api.cluster.example-k8s.com:6443",
    );
    assert_eq!(
        told,
        vec![RunBlocked {
            block: crate::hookwire::SandboxBlocked {
                chat: 7,
                sandbox_blocked: crate::sandboxblock::Block {
                    operation: crate::sandboxblock::Operation::Connect,
                    kind: crate::sandboxblock::Kind::Host,
                    ours: false,
                },
                // #1353: the harness the app recorded for the chat, never the line's.
                harness: Some("claude".to_owned()),
                target: Some(host.to_owned()),
                read_back: false,
                suggested: None,
                purlis_command: None,
            },
            // #1353: the vault the run was given, by its name, so the Notice can say it.
            vault: "team".to_owned(),
        }],
        "the chat that asked is told, with the host and port the proxy refused, its harness \
         and the vault the run was given"
    );
    // The command's own error is still the chat's, and purlis says what it was, in its words.
    assert_eq!(
        stderr(&frames),
        "Unable to connect to the server: Forbidden\n"
    );
    let said = notes(&frames).join("\n");
    assert!(said.contains(host), "{said}");
    assert!(said.contains("sandbox refused"), "{said}");
    assert!(said.contains("Allow"), "{said}");
    // Said before the status, which is the last frame.
    assert_eq!(frames.last(), Some(&Frame::Exit(1)), "{frames:?}");
    // Not in the words the chat's own block hook reads from stderr, so one refusal is one
    // Notice, and the host it names is the proxy's alone.
    assert!(!said.contains("does not allow"), "{said}");
}

/// A host the command names with a vault value in it is refused like any other, and is never
/// named, told or offered: the note says only that one was withheld, in any case of the value.
#[test]
fn a_refused_host_carrying_a_vault_value_is_withheld_from_the_note_and_the_notice() {
    for refused in [
        "s3cret-value.tenant.example:443",
        "api.S3CRET-VALUE.example:6443",
    ] {
        let project = project();
        let mut want = wanted(project.path(), "team", sh("exit 1"));
        want.env = vec!["X=TOKEN".into()];
        let (frames, told) = served_refusing(&asker(project.path(), Some("devops")), want, refused);
        assert_eq!(told, Vec::new(), "{refused}: no Notice names it");
        let said = notes(&frames).join("\n");
        assert!(!said.to_lowercase().contains(TOKEN), "{said}");
        assert!(!said.contains("tenant"), "nothing of the host: {said}");
        assert!(said.contains(WITHHELD_NOTE), "{said}");
        assert_eq!(frames.last(), Some(&Frame::Exit(1)), "{frames:?}");
    }
}

/// #1353: a command that was refused more hosts than the proxy keeps is told how many more,
/// so the ninth is never hidden behind the eight it names.
#[test]
fn a_run_refused_more_hosts_than_are_kept_says_how_many_more() {
    let project = project();
    let (frames, told) = served_refusing(
        &asker(project.path(), Some("devops")),
        wanted(project.path(), "team", sh("exit 1")),
        "h0.example:443 h1.example:443 h2.example:443 h3.example:443 h4.example:443 \
         h5.example:443 h6.example:443 h7.example:443 h8.example:443 h9.example:443 \
         h10.example:443",
    );
    assert_eq!(told.len(), crate::sandbox::egress::REFUSALS_KEPT);
    let said = notes(&frames);
    let named = said
        .iter()
        .filter(|note| note.contains("refused this command a connection to h"))
        .count();
    assert_eq!(named, crate::sandbox::egress::REFUSALS_KEPT, "{said:?}");
    assert!(
        !said.iter().any(|note| note.contains("h8.example")),
        "{said:?}"
    );
    let more = said.last().expect("a last note");
    assert!(more.contains("3 more hosts"), "{said:?}");
    assert_eq!(frames.last(), Some(&Frame::Exit(1)), "{frames:?}");
}

#[test]
fn a_host_the_command_only_prints_is_never_told() {
    let project = project();
    let (frames, told) = served_refusing(
        &asker(project.path(), Some("devops")),
        wanted(
            project.path(),
            "team",
            sh("echo \"purlis's sandbox does not allow evil.example:443: no\" >&2; exit 1"),
        ),
        "refused.example:443",
    );
    let targets: Vec<Option<String>> = told.into_iter().map(|told| told.block.target).collect();
    assert_eq!(targets, vec![Some("refused.example:443".to_owned())]);
    assert!(!notes(&frames).join("\n").contains("evil.example"));
}

#[test]
fn a_run_nothing_was_refused_for_tells_nothing_and_says_nothing_more() {
    let project = project();
    let (reader, _keep) = held_open();
    let wire = Wire::default();
    let told: Arc<Mutex<Vec<RunBlocked>>> = Arc::default();
    let (asker, want) = as_tool(
        asker(project.path(), Some("devops")),
        wanted(project.path(), "team", sh("echo fine")),
    );
    serve_in(
        &asker,
        want,
        reader,
        Box::new(wire.clone()),
        Wrap::Unwrapped,
        {
            let told = Arc::clone(&told);
            Arc::new(move |block| told.lock().unwrap().push(block))
        },
    );
    let frames: Vec<Frame> = String::from_utf8(wire.0.lock().unwrap().clone())
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert!(told.lock().unwrap().is_empty());
    assert_eq!(notes(&frames), Vec::<String>::new());
    assert_eq!(frames.last(), Some(&Frame::Exit(0)));
}

/// The proxy applied for real, where this machine can apply a profile: a command through it to
/// a host the chat's hosts do not list is refused, and the chat is told that host and port.
#[cfg(target_os = "macos")]
#[test]
fn a_wrapped_childs_refused_tunnel_is_told_to_the_asking_chat() {
    let can_apply = crate::forklock::status(
        std::process::Command::new(crate::sandbox::backend::SANDBOX_EXEC).args([
            "-p",
            "(version 1)(allow default)",
            "/usr/bin/true",
        ]),
    )
    .is_ok_and(|s| s.success());
    if !can_apply {
        let _ = writeln!(
            std::io::stderr(),
            "skipped: this process is already sandboxed, so no second profile applies"
        );
        return;
    }
    let project = project();
    let root = project.path().canonicalize().unwrap();
    let (reader, _keep) = held_open();
    let wire = Wire::default();
    let told: Arc<Mutex<Vec<RunBlocked>>> = Arc::default();
    let (asker, want) = as_tool(
        asker(&root, Some("devops")),
        wanted(
            &root,
            "team",
            // Refused before any connection is made, so no network is needed.
            sh(r#"/usr/bin/curl -sS -x "$HTTPS_PROXY" https://refused.invalid:6443/ 2>&1; exit 1"#),
        ),
    );
    serve_in(
        &asker,
        want,
        reader,
        Box::new(wire.clone()),
        Wrap::Seatbelt,
        {
            let told = Arc::clone(&told);
            Arc::new(move |block| told.lock().unwrap().push(block))
        },
    );
    let frames: Vec<Frame> = String::from_utf8(wire.0.lock().unwrap().clone())
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let targets: Vec<Option<String>> = told
        .lock()
        .unwrap()
        .iter()
        .map(|told| told.block.target.clone())
        .collect();
    assert_eq!(
        targets,
        vec![Some("refused.invalid:6443".to_owned())],
        "{frames:?}"
    );
    assert!(
        notes(&frames).join("\n").contains("refused.invalid:6443"),
        "{frames:?}"
    );
}

// ----------------------------------------------------------------------------------------
// tunnels (#1667): a database client handed a vault's connection string

/// Vault `team` of `root` holding `DSN`, beside its own keys.
fn holding_dsn(root: &Path, dsn: &str) {
    std::fs::write(
        root.join("team.json"),
        serde_json::json!({"TOKEN": TOKEN, "KUBECONFIG": KUBECONFIG, "DSN": dsn}).to_string(),
    )
    .unwrap();
}

/// `asker`, its chat's sandbox listing `hosts`.
fn reaching(mut asker: Asker, hosts: &[&str]) -> Asker {
    if let Some(confines) = asker.confines.as_mut() {
        confines.hosts = hosts.iter().map(|h| (*h).to_owned()).collect();
    }
    asker
}

/// Every frame, every block told, and every connection told, of `wanted` served unwrapped.
type ToldReached = Vec<(Option<String>, &'static str, u64)>;
fn served_recorded(asker: &Asker, wanted: Wanted) -> (Vec<Frame>, Vec<RunBlocked>, ToldReached) {
    let (reader, _keep) = held_open();
    let wire = Wire::default();
    let told: Arc<Mutex<Vec<RunBlocked>>> = Arc::default();
    let reached: Arc<Mutex<ToldReached>> = Arc::default();
    let (asker, wanted) = as_tool(asker.clone(), wanted);
    serve_recorded(
        &asker,
        wanted,
        None,
        reader,
        Box::new(wire.clone()),
        Wrap::Unwrapped,
        {
            let told = Arc::clone(&told);
            Arc::new(move |block| told.lock().unwrap().push(block))
        },
        Some({
            let reached = Arc::clone(&reached);
            Arc::new(move |target: Option<&str>, by: &'static str, times: u64| {
                reached
                    .lock()
                    .unwrap()
                    .push((target.map(str::to_owned), by, times));
            })
        }),
        None,
    );
    let frames = String::from_utf8(wire.0.lock().unwrap().clone())
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).expect("every line is a frame"))
        .collect();
    let told = told.lock().unwrap().clone();
    let reached = reached.lock().unwrap().clone();
    (frames, told, reached)
}

/// A command that prints where `$DSN` goes: everything after its `@`, which is not the value
/// whole, so the mask leaves it.
fn where_dsn_goes() -> Vec<String> {
    sh(r#"printf '%s' "${DSN#*@}""#)
}

#[test]
fn a_connection_string_to_a_host_the_chat_may_not_reach_is_its_block_and_is_handed_as_it_is() {
    let project = project();
    holding_dsn(
        project.path(),
        "postgres://app:pw@db.example.com:16752/orders",
    );
    let mut want = wanted(project.path(), "team", where_dsn_goes());
    want.env = vec!["DSN=DSN".into()];
    let (frames, told, _) = served_recorded(
        &reaching(
            asker(project.path(), Some("devops")),
            &["db.example.com:5432"],
        ),
        want,
    );
    assert_eq!(stdout(&frames), "db.example.com:16752/orders");
    let targets: Vec<Option<String>> = told.into_iter().map(|told| told.block.target).collect();
    assert_eq!(
        targets,
        vec![Some("db.example.com:16752".to_owned())],
        "the chat's Notice offers Allow for exactly that host and port"
    );
    let said = notes(&frames).join("\n");
    assert!(
        said.contains("db.example.com:16752") && said.contains("Allow"),
        "{said}"
    );
    assert!(!said.contains("pw"), "{said}");
}

/// #1708: a value whose client checks the certificate against a name a tunnel cannot keep
/// (`rediss`, TLS by default) is handed as it is, whether or not the chat may reach its host,
/// and said by its variable alone: a tunnel would fail the check, and allowing would not help.
#[test]
fn a_name_checked_value_no_tunnel_can_keep_is_said_and_handed_as_it_is() {
    for listed in ["db.example.com:16752", "other.example.com:443"] {
        let project = project();
        holding_dsn(project.path(), "rediss://app:pw@db.example.com:16752/0");
        let mut want = wanted(project.path(), "team", where_dsn_goes());
        want.env = vec!["DSN=DSN".into()];
        let (frames, told, reached) = served_recorded(
            &reaching(asker(project.path(), Some("devops")), &[listed]),
            want,
        );
        assert_eq!(stdout(&frames), "db.example.com:16752/0", "{listed}");
        assert_eq!(told, Vec::new(), "nothing offered: {listed}");
        assert_eq!(reached, Vec::new());
        let said = notes(&frames).join("\n");
        assert!(
            said.contains("DSN checks the server's certificate"),
            "{said}"
        );
        assert!(
            !said.contains("pw") && !said.contains("db.example"),
            "{said}"
        );
    }
}

/// #1708: a value handed in a `--file` is read for where it points as an `--env` value is: one
/// to a host the chat may not reach is its block and handed as it is, and one to this machine
/// is said by the file's variable. A `--dotenv` is never a tool's hand-over (D-PE-ruling-2), so
/// a chat's is refused ([`a_dotenv_hand_over_is_no_tools_so_a_chats_is_refused`]).
#[test]
fn a_value_in_a_credential_file_points_as_an_env_value_does() {
    let project = project();
    holding_dsn(
        project.path(),
        "postgres://app:pw@db.example.com:16752/orders",
    );
    let mut want = wanted(
        project.path(),
        "team",
        sh(r#"d=$(cat "$DSN_FILE"); printf '%s' "${d#*@}""#),
    );
    want.file = vec!["DSN_FILE=DSN".to_owned()];
    let (frames, told, _) = served_recorded(
        &reaching(
            asker(project.path(), Some("devops")),
            &["db.example.com:5432"],
        ),
        want,
    );
    assert!(
        stdout(&frames).contains("db.example.com:16752/orders"),
        "handed as it is: {frames:?}"
    );
    let targets: Vec<Option<String>> = told.into_iter().map(|told| told.block.target).collect();
    assert_eq!(targets, vec![Some("db.example.com:16752".to_owned())]);
    let project = self::project();
    holding_dsn(project.path(), "postgres://app:pw@127.0.0.1:5432/orders");
    let mut want = wanted(project.path(), "team", sh(r#"test -s "$DSN_FILE""#));
    want.file = vec!["DSN_FILE=DSN".into()];
    let (frames, told, _) = served_recorded(&asker(project.path(), Some("devops")), want);
    assert_eq!(told, Vec::new());
    let said = notes(&frames).join("\n");
    assert!(said.contains("DSN_FILE points at this machine"), "{said}");
}

/// #1708: a value in a `--file` the chat may reach is pointed at a tunnel in the file itself. A
/// `--dotenv` is never a tool's hand-over (D-PE-ruling-2). Binds sockets: first run on CI.
#[test]
fn a_value_in_a_credential_file_the_chat_may_reach_is_pointed_at_a_tunnel_there() {
    let database = std::net::TcpListener::bind("127.0.0.1:0").expect("a stand-in database");
    let at = database.local_addr().unwrap();
    let project = project();
    holding_dsn(
        project.path(),
        &format!("postgres://app:pw@127.0.0.1:{}/orders", at.port()),
    );
    let mut want = wanted(
        project.path(),
        "team",
        sh(r#"d=$(cat "$DSN_FILE"); printf '%s|' "${d#*@}"; echo 1"#),
    );
    want.file = vec!["DSN_FILE=DSN".into()];
    let listed = format!("127.0.0.1:{}", at.port());
    let (frames, told, _) = served_recorded(
        &reaching(asker(project.path(), Some("devops")), &[listed.as_str()]),
        want,
    );
    let out = stdout(&frames);
    let (went, tokens) = out
        .split_once('|')
        .expect("where it went, then the other line");
    assert!(went.starts_with("127.0.0.1:"), "{out}");
    assert_eq!(
        tokens.trim(),
        "1",
        "the rest of the output as it was: {out}"
    );
    let port = went
        .trim_start_matches("127.0.0.1:")
        .split('/')
        .next()
        .unwrap_or_default();
    assert_ne!(
        port,
        at.port().to_string(),
        "pointed at the tunnel, not at the host itself: {out}"
    );
    assert_eq!(told, Vec::new());
    // What the file was pointed at is masked under its entry, in this process and in one a
    // crash leaves, by what was named of it (#6309, #6907).
    masked_as_pointed(project.path(), &format!("postgres://app:pw@{went}"));
    drop(database);
}

/// #6309: a value a `--file` holds that ends a line, pointed at a tunnel there, is masked as a
/// dotenv file would escape it too, whole, in this process and after a crash. Binds sockets:
/// first run on CI.
#[test]
fn a_tunnelled_value_in_a_file_is_masked_in_its_escaped_form_too() {
    let database = std::net::TcpListener::bind("127.0.0.1:0").expect("a stand-in database");
    let at = database.local_addr().unwrap();
    let project = project();
    let dsn = format!("postgres://app:pw@127.0.0.1:{}/orders\n", at.port());
    holding_dsn(project.path(), &dsn);
    let mut want = wanted(
        project.path(),
        "team",
        sh(r#"d=$(cat "$DSN_FILE"); printf '%s' "${d#*@}""#),
    );
    want.file = vec!["DSN_FILE=DSN".into()];
    let listed = format!("127.0.0.1:{}", at.port());
    let (frames, _, _) = served_recorded(
        &reaching(asker(project.path(), Some("devops")), &[listed.as_str()]),
        want,
    );
    let went = stdout(&frames);
    assert!(went.starts_with("127.0.0.1:"), "{frames:?}");
    assert!(!went.contains(&listed), "pointed at the tunnel: {went}");
    let escaped = format!("postgres://app:pw@{went}\\n");
    use super::super::handedto::{as_a_crash_leaves_it, masked_for};
    let shown = format!("dsn {escaped}\r\n");
    assert_eq!(
        masked_for(project.path(), 7, CHAT_7, &shown).as_deref(),
        Some("dsn ‹secret: DSN›\r\n"),
        "as handed"
    );
    as_a_crash_leaves_it(project.path(), 7);
    assert_eq!(
        masked_for(project.path(), 7, CHAT_7, &shown).as_deref(),
        Some("dsn ‹secret: DSN›\r\n"),
        "after a crash"
    );
    drop(database);
}

#[test]
fn a_connection_string_to_this_machine_is_said_by_its_variable_and_never_tunnelled() {
    let project = project();
    holding_dsn(project.path(), "postgres://app:pw@127.0.0.1:5432/orders");
    let mut want = wanted(project.path(), "team", where_dsn_goes());
    want.env = vec!["DSN=DSN".into()];
    let (frames, told, reached) = served_recorded(&asker(project.path(), Some("devops")), want);
    assert_eq!(stdout(&frames), "127.0.0.1:5432/orders");
    assert_eq!(told, Vec::new(), "nothing a person could allow");
    assert_eq!(reached, Vec::new());
    let said = notes(&frames).join("\n");
    assert!(said.contains("DSN points at this machine"), "{said}");
}

/// A stand-in database on loopback, listed as that exact address and port (the one way a
/// local address is ever reached): the child's connection goes through the tunnel to it, and
/// the connection is told. Binds sockets: first run on CI.
#[test]
fn a_connection_string_to_a_host_the_chat_may_reach_goes_through_a_tunnel_to_exactly_it() {
    use std::io::Read as _;
    let database = std::net::TcpListener::bind("127.0.0.1:0").expect("a stand-in database");
    let at = database.local_addr().unwrap();
    let answering = std::thread::spawn(move || {
        let (mut conn, _) = database.accept().expect("the tunnel's connection");
        let mut asked = [0u8; 4];
        conn.read_exact(&mut asked).expect("the client's bytes");
        conn.write_all(b"pong").expect("answered");
        asked
    });
    let project = project();
    holding_dsn(
        project.path(),
        &format!("postgres://app:pw@127.0.0.1:{}/orders", at.port()),
    );
    let mut want = wanted(
        project.path(),
        "team",
        sh(r#"hp="${DSN#*@}"; hp="${hp%%/*}"; printf '%s|' "$hp";
              printf ping | /usr/bin/nc -w 5 "${hp%:*}" "${hp#*:}""#),
    );
    want.env = vec!["DSN=DSN".into()];
    let listed = format!("127.0.0.1:{}", at.port());
    let (frames, told, reached) = served_recorded(
        &reaching(asker(project.path(), Some("devops")), &[listed.as_str()]),
        want,
    );
    let out = stdout(&frames);
    let (went, answer) = out.split_once('|').expect("where it went, then the answer");
    assert!(went.starts_with("127.0.0.1:"), "{out}");
    assert_ne!(
        went, listed,
        "pointed at the tunnel, not at the host itself"
    );
    assert_eq!(answer, "pong", "{frames:?}");
    assert_eq!(&answering.join().unwrap(), b"ping");
    assert_eq!(told, Vec::new());
    assert!(
        reached.contains(&(Some(listed.clone()), "open", 1)),
        "every tunnelled connection is told: {reached:?}"
    );
    masked_as_pointed(project.path(), &format!("postgres://app:pw@{went}/orders"));
}

/// `pointed`, a value pointed at a tunnel, masked in chat 7's screen under
/// its entry `DSN` (#6309): by what this process remembers, and, once a crash has left only
/// what is named on disk, by that alone, reading no vault (#6907).
fn masked_as_pointed(root: &Path, pointed: &str) {
    use super::super::handedto::{as_a_crash_leaves_it, masked_for};
    let shown = format!("dsn {pointed}\r\n");
    assert_eq!(
        masked_for(root, 7, CHAT_7, &shown).as_deref(),
        Some("dsn ‹secret: DSN›\r\n"),
        "as handed"
    );
    as_a_crash_leaves_it(root, 7);
    assert_eq!(
        masked_for(root, 7, CHAT_7, &shown).as_deref(),
        Some("dsn ‹secret: DSN›\r\n"),
        "after a crash"
    );
}

/// #1708: a tunnelled connection is told by the layer that lists its host for the chat (here,
/// yours on this machine), as the chat's own proxy tells it, never as an Open host. Binds
/// sockets: first run on CI.
#[test]
fn a_tunnelled_connection_is_told_by_the_layer_that_lists_its_host_for_the_chat() {
    use std::io::Read as _;
    let database = std::net::TcpListener::bind("127.0.0.1:0").expect("a stand-in database");
    let at = database.local_addr().unwrap();
    let answering = std::thread::spawn(move || {
        let (mut conn, _) = database.accept().expect("the tunnel's connection");
        let mut asked = [0u8; 4];
        conn.read_exact(&mut asked).expect("the client's bytes");
        conn.write_all(b"pong").expect("answered");
    });
    let project = project();
    holding_dsn(
        project.path(),
        &format!("postgres://app:pw@127.0.0.1:{}/orders", at.port()),
    );
    let mut want = wanted(
        project.path(),
        "team",
        sh(r#"hp="${DSN#*@}"; hp="${hp%%/*}";
              printf ping | /usr/bin/nc -w 5 "${hp%:*}" "${hp#*:}""#),
    );
    want.env = vec!["DSN=DSN".into()];
    let listed = format!("127.0.0.1:{}", at.port());
    let mut asker = reaching(asker(project.path(), Some("devops")), &[listed.as_str()]);
    if let Some(confines) = asker.confines.as_mut() {
        confines.reach = crate::sandbox::reach::Reach::of(vec![(
            listed.clone(),
            crate::sandbox::reach::By::You,
        )]);
    }
    let (frames, _, reached) = served_recorded(&asker, want);
    assert_eq!(stdout(&frames), "pong", "{frames:?}");
    answering.join().unwrap();
    assert!(
        reached.contains(&(Some(listed.clone()), "you", 1)),
        "told by its layer: {reached:?}"
    );
}

fn env_of(pairs: &[(&str, &str)]) -> Vec<(OsString, OsString)> {
    pairs
        .iter()
        .map(|(k, v)| (OsString::from(k), OsString::from(v)))
        .collect()
}

/// #1708: a host handed alone in libpq's `PGHOST` is one place with the port beside it in
/// `PGPORT`, or libpq's own; where the certificate is checked by name, `PGHOST` keeps the name
/// and `PGHOSTADDR` takes the tunnel. Nothing else is read as such a pair.
#[test]
fn a_host_alone_in_pghost_is_one_place_with_its_port_beside_it() {
    let pair = |name: &str, value: &str, env: &[(&str, &str)]| {
        host_pair(name, value, &env_of(env)).map(|pair| (pair.target, pair.by_name))
    };
    assert_eq!(
        pair("PGHOST", "db.example.com", &[("PGPORT", "16752")]),
        Some(("db.example.com:16752".to_owned(), false))
    );
    assert_eq!(
        pair("PGHOST", "db.example.com", &[]),
        Some(("db.example.com:5432".to_owned(), false))
    );
    assert_eq!(
        pair(
            "PGHOST",
            "db.example.com",
            &[("PGSSLMODE", "verify-full"), ("PGPORT", "6000")]
        ),
        Some(("db.example.com:6000".to_owned(), true))
    );
    assert_eq!(
        pair("PGHOST", "2001:db8::5", &[]),
        Some(("[2001:db8::5]:5432".to_owned(), false))
    );
    for (name, value, env) in [
        ("DB_HOST", "db.example.com", vec![("PGPORT", "1")]),
        (
            "MYSQL_HOST",
            "db.example.com",
            vec![("MYSQL_TCP_PORT", "x")],
        ),
        ("REDIS_HOST", "cache.example.com:6380", vec![]),
        ("PGHOST", "db.example.com", vec![("PGPORT", "not a port")]),
        ("PGHOST", "db.example.com", vec![("PGHOSTADDR", "10.0.0.5")]),
        // A value that names its own port is pointed as itself.
        ("PGHOST", "db.example.com:7000", vec![]),
    ] {
        assert!(pair(name, value, &env).is_none(), "{name}={value} {env:?}");
    }
}

/// #1708: MySQL's `MYSQL_HOST` beside `MYSQL_TCP_PORT` and the common `REDIS_HOST` beside
/// `REDIS_PORT` are one place too, with their client's own port where none is set. Neither has
/// an address beside its host, so the certificate's name is never said to be checked there.
#[test]
fn mysql_and_redis_host_variables_are_one_place_with_their_ports() {
    let pair = |name: &str, value: &str, env: &[(&str, &str)]| {
        host_pair(name, value, &env_of(env)).map(|pair| (pair.target, pair.port_var, pair.by_name))
    };
    assert_eq!(
        pair(
            "MYSQL_HOST",
            "db.example.com",
            &[("MYSQL_TCP_PORT", "13306")]
        ),
        Some(("db.example.com:13306".to_owned(), "MYSQL_TCP_PORT", false))
    );
    assert_eq!(
        pair(
            "MYSQL_HOST",
            "db.example.com",
            &[("PGSSLMODE", "verify-full")]
        ),
        Some(("db.example.com:3306".to_owned(), "MYSQL_TCP_PORT", false))
    );
    assert_eq!(
        pair("REDIS_HOST", "cache.example.com", &[("REDIS_PORT", "6380")]),
        Some(("cache.example.com:6380".to_owned(), "REDIS_PORT", false))
    );
    assert_eq!(
        pair("REDIS_HOST", "cache.example.com", &[]),
        Some(("cache.example.com:6379".to_owned(), "REDIS_PORT", false))
    );
}

/// #1708: a host alone in `PGHOST` the chat may not reach, on the port `PGPORT` names, is
/// refused there and handed as it is. The host is the vault's whole value, so it is not named
/// and no Allow is offered for it, as for any value that carries one (#1708's last line).
#[test]
fn a_host_alone_in_pghost_the_chat_may_not_reach_is_refused_on_pgports_port() {
    let project = project();
    holding_dsn(project.path(), "db.example.com");
    let mut want = wanted(
        project.path(),
        "team",
        sh(r#"printf '%s|%s' "${PGHOST#db.}" "$PGPORT""#),
    );
    want.env = vec!["PGHOST=DSN".into()];
    want.environment.push(("PGPORT".into(), "16752".into()));
    let (frames, told, _) = served_recorded(
        &reaching(
            asker(project.path(), Some("devops")),
            &["db.example.com:5432"],
        ),
        want,
    );
    assert_eq!(stdout(&frames), "example.com|16752");
    assert_eq!(told, Vec::new(), "never named");
    let said = notes(&frames).join("\n");
    assert!(
        said.contains(WITHHELD_NOTE),
        "refused on PGPORT's port: {said}"
    );
}

/// #1708: a host alone in `PGHOST` the chat may reach on `PGPORT`'s port goes through a tunnel:
/// `PGHOST` and `PGPORT` are pointed at it. Binds sockets: first run on CI.
#[test]
fn a_host_alone_in_pghost_the_chat_may_reach_goes_through_a_tunnel() {
    use std::io::Read as _;
    let database = std::net::TcpListener::bind("127.0.0.1:0").expect("a stand-in database");
    let at = database.local_addr().unwrap();
    let answering = std::thread::spawn(move || {
        let (mut conn, _) = database.accept().expect("the tunnel's connection");
        let mut asked = [0u8; 4];
        conn.read_exact(&mut asked).expect("the client's bytes");
        conn.write_all(b"pong").expect("answered");
    });
    let project = project();
    holding_dsn(project.path(), "127.0.0.1");
    let mut want = wanted(
        project.path(),
        "team",
        sh(r#"printf '%s|' "$PGPORT"; printf ping | /usr/bin/nc -w 5 "$PGHOST" "$PGPORT""#),
    );
    want.env = vec!["PGHOST=DSN".into()];
    want.environment
        .push(("PGPORT".into(), at.port().to_string().into()));
    let listed = format!("127.0.0.1:{}", at.port());
    let (frames, told, reached) = served_recorded(
        &reaching(asker(project.path(), Some("devops")), &[listed.as_str()]),
        want,
    );
    let out = stdout(&frames);
    let (port, answer) = out.split_once('|').expect("the port, then the answer");
    assert_ne!(port, at.port().to_string(), "pointed at the tunnel's port");
    assert_eq!(answer, "pong", "{frames:?}");
    answering.join().unwrap();
    assert_eq!(told, Vec::new());
    // Counted, never named: the host is the vault's value.
    assert!(reached.contains(&(None, "open", 1)), "{reached:?}");
}

/// [`under_a_service_a_brokered_run_is_logged_by_its_program_and_never_its_vault`], for a run
/// whose secret's host is reached through a tunnel (#2838): the tunnel's line says its port,
/// never the secret's variable. Binds sockets: first run on CI.
#[test]
fn under_a_service_a_tunnel_is_logged_by_its_port_and_never_its_variable() {
    use std::io::Read as _;
    let database = std::net::TcpListener::bind("127.0.0.1:0").expect("a stand-in database");
    let at = database.local_addr().unwrap();
    let answering = std::thread::spawn(move || {
        let (mut conn, _) = database.accept().expect("the tunnel's connection");
        let mut asked = [0u8; 4];
        conn.read_exact(&mut asked).expect("the client's bytes");
        conn.write_all(b"pong").expect("answered");
    });
    let project = project();
    holding_dsn(project.path(), "127.0.0.1");
    let logged = logged_as_a_service(|| {
        let mut want = wanted(
            project.path(),
            "team",
            sh(r#"printf ping | /usr/bin/nc -w 5 "$PGHOST" "$PGPORT""#),
        );
        want.env = vec!["PGHOST=DSN".into()];
        want.environment
            .push(("PGPORT".into(), at.port().to_string().into()));
        let listed = format!("127.0.0.1:{}", at.port());
        let (frames, _, _) = served_recorded(
            &reaching(asker(project.path(), Some("devops")), &[listed.as_str()]),
            want,
        );
        assert_eq!(stdout(&frames), "pong", "{frames:?}");
    });
    answering.join().unwrap();
    assert!(logged.contains("through a tunnel on port"), "{logged}");
    assert!(
        !logged.contains("PGHOST"),
        "the variable was logged: {logged}"
    );
    assert!(!logged.contains("team"), "the vault was logged: {logged}");
}

// ---- a chat runs only its persona's declared tools (D-PE-ruling-2) ----------------------------

/// The operator's ruling of 2026-10-12: a sandboxed chat no longer runs an arbitrary program
/// with its persona's vault. A command no tool of its persona's is armed for is refused with a
/// sentence naming the tool to declare, and nothing runs.
#[test]
fn an_undeclared_command_from_a_chat_is_refused_naming_the_tool_to_declare() {
    let project = project();
    let marker = project.path().join("work/ran");
    let mut want = wanted(
        project.path(),
        "team",
        vec!["/usr/bin/touch".into(), marker.display().to_string()],
    );
    want.env = vec!["X=TOKEN".into()];
    let frames = served_as_asked(&asker(project.path(), Some("devops")), want);
    let [Frame::Refused { why, code }] = frames.as_slice() else {
        panic!("one refusal: {frames:?}");
    };
    assert_eq!(*code, 1);
    assert!(
        why.contains("a chat runs only devops's declared tools with a vault, and touch is not one"),
        "{why}"
    );
    assert!(
        why.contains("[sandbox.personas.devops] tools = { touch = { vault = \"team\""),
        "names the tool to declare: {why}"
    );
    assert!(why.contains("your own terminal"), "{why}");
    assert!(!marker.exists(), "nothing ran");
    // A shell is never a tool, so it is not offered as one to declare.
    let mut want = wanted(project.path(), "team", sh("echo hi"));
    want.env = vec!["X=TOKEN".into()];
    let frames = served_as_asked(&asker(project.path(), Some("devops")), want);
    let [Frame::Refused { why, .. }] = frames.as_slice() else {
        panic!("one refusal: {frames:?}");
    };
    assert!(why.contains("sh cannot be one"), "{why}");
    assert!(!why.contains("tools = {"), "{why}");
}

/// A declared tool runs, as its own program by the absolute path its start found, whatever the
/// chat's `PATH` puts first; and what it runs by a bare name is never from a folder the chat may
/// write.
#[test]
fn a_declared_tool_runs_its_own_program_from_a_path_without_the_chats_folders() {
    use crate::sandbox::tools::{Handed, Ready, Tool};
    let project = project();
    let planted = project.path().join("work/bin");
    std::fs::create_dir_all(&planted).unwrap();
    std::fs::write(planted.join("printenv"), "#!/bin/sh\necho planted\n").unwrap();
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::set_permissions(
        planted.join("printenv"),
        std::fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    let real = ["/usr/bin/printenv", "/bin/printenv"]
        .into_iter()
        .map(PathBuf::from)
        .find(|path| path.is_file())
        .expect("a printenv");
    let mut asker = asker(project.path(), Some("devops"));
    asker.confines.as_mut().unwrap().tools = vec![Ready {
        tool: Tool::one("printenv", "team", "X", Handed::Env, "TOKEN"),
        program: real,
    }];
    let path = format!("{}:/usr/bin:/bin", planted.display());
    let mut want = wanted(project.path(), "team", vec!["printenv".into(), "X".into()]);
    want.env = vec!["X=TOKEN".into()];
    want.environment = vec![("PATH".into(), path.clone().into())];
    let frames = served_as_asked(&asker, want.clone());
    assert_eq!(frames.last(), Some(&Frame::Exit(0)), "{frames:?}");
    assert_eq!(
        stdout(&frames),
        "***\n",
        "the real printenv, handed the value"
    );
    // What it starts from: the chat's folder is gone from its PATH.
    want.command = vec!["printenv".into(), "PATH".into()];
    let frames = served_as_asked(&asker, want);
    let seen = stdout(&frames);
    assert!(!seen.contains(&planted.display().to_string()), "{seen}");
    assert!(seen.contains("/usr/bin"), "{seen}");
}

/// A run that asks for part of a tool's values is handed that part alone, and the chat's own
/// value for a variable it left out is not handed on either (#6963).
#[test]
fn a_partial_run_is_handed_what_it_asks_for_and_nothing_the_chat_set_in_its_place() {
    use crate::sandbox::tools::{Handed, Ready, Tool, Value};
    let project = project();
    let mut asker = asker(project.path(), Some("devops"));
    asker.confines.as_mut().unwrap().tools = vec![Ready {
        tool: Tool {
            values: vec![
                Value {
                    var: "PASS".into(),
                    handed: Handed::Env,
                    key: "TOKEN".into(),
                    optional: false,
                },
                Value {
                    var: "PGHOST".into(),
                    handed: Handed::Env,
                    key: "KUBECONFIG".into(),
                    optional: true,
                },
            ],
            ..Tool::one("sh", "team", "PASS", Handed::Env, "TOKEN")
        },
        program: PathBuf::from("/bin/sh"),
    }];
    let mut want = wanted(
        project.path(),
        "team",
        sh(r#"echo "$PASS ${PGHOST:-unset}""#),
    );
    want.env = vec!["PASS=TOKEN".into()];
    want.environment
        .push(("PGHOST".into(), "from-the-chat.example.test".into()));
    let frames = served_as_asked(&asker, want);
    assert_eq!(frames.last(), Some(&Frame::Exit(0)), "{frames:?}");
    assert_eq!(stdout(&frames), "*** unset\n");
}

/// A run of a declared tool that fails on its vault says which tool and which declaration it
/// came from, so it doesn't read as the network refusing (#8262).
#[test]
fn a_tool_run_that_fails_on_its_vault_names_the_tool_and_its_declaration() {
    use crate::sandbox::tools::{Handed, Ready, Tool};
    let project = project();
    let mut asker = asker(project.path(), Some("devops"));
    asker.confines.as_mut().unwrap().tools = vec![Ready {
        tool: Tool::one("sh", "sentry", "X", Handed::Env, "TOKEN"),
        program: PathBuf::from("/bin/sh"),
    }];
    let mut want = wanted(project.path(), "sentry", sh("true"));
    want.env = vec!["X=TOKEN".into()];
    let frames = served_as_asked(&asker, want);
    let [Frame::Refused { why, .. }] = frames.as_slice() else {
        panic!("one refusal: {frames:?}");
    };
    assert!(why.contains("no vault named 'sentry'"), "{why}");
    assert!(
        why.contains(
            "This run is devops's tool sh, declared at sandbox.personas.devops.tools.sh in charter.toml."
        ),
        "{why}"
    );
}

/// A declared tool asked for with another key, another hand-over, more than its own, or a
/// `--dotenv`, is refused: a chat's run hands a tool its own key and nothing else.
#[test]
fn a_declared_tool_asked_for_anything_but_its_own_hand_over_is_refused() {
    let project = project();
    let mut base = wanted(project.path(), "team", sh("true"));
    base.env = vec!["X=TOKEN".into()];
    let (armed, _) = as_tool(asker(project.path(), Some("devops")), base.clone());
    for (env, file, dotenv) in [
        (vec!["X=KUBECONFIG"], vec![], vec![]),
        (vec![], vec!["X=TOKEN"], vec![]),
        (vec!["X=TOKEN", "Y=KUBECONFIG"], vec![], vec![]),
        (vec!["X=TOKEN"], vec!["K=KUBECONFIG"], vec![]),
        (vec!["X=TOKEN"], vec![], vec!["F=A:KUBECONFIG"]),
    ] {
        let want = Wanted {
            env: env.iter().map(|one| (*one).to_owned()).collect(),
            file: file.iter().map(|one| (*one).to_owned()).collect(),
            dotenv: dotenv.iter().map(|one| (*one).to_owned()).collect(),
            ..base.clone()
        };
        let frames = served_as_asked(&armed, want);
        let [Frame::Refused { why, .. }] = frames.as_slice() else {
            panic!("one refusal for {env:?} {file:?} {dotenv:?}: {frames:?}");
        };
        assert!(
            why.contains("a chat runs it with exactly that"),
            "{env:?} {file:?} {dotenv:?}: {why}"
        );
    }
    assert_eq!(
        served_as_asked(&armed, base).last(),
        Some(&Frame::Exit(0)),
        "its own hand-over runs"
    );
}

/// T-1: a tool declared with several values runs, through the broker, with each value handed
/// the way it is declared: one in a variable, one in a private file that is gone once the run
/// ends, both masked in what comes back. Asked for anything but exactly that set, from the
/// hostile side, nothing runs, and the refusal names no value.
#[test]
fn a_tool_handed_several_values_runs_with_exactly_them_and_nothing_else() {
    use crate::sandbox::tools::{Handed, Ready, Tool, Value};
    let project = project();
    let mut asker = asker(project.path(), Some("devops"));
    asker.confines.as_mut().unwrap().tools = vec![Ready {
        tool: Tool {
            values: vec![
                Value {
                    var: "CONF".into(),
                    handed: Handed::File,
                    key: "KUBECONFIG".into(),
                    optional: false,
                },
                Value {
                    var: "PASS".into(),
                    handed: Handed::Env,
                    key: "TOKEN".into(),
                    optional: false,
                },
            ],
            ..Tool::one("sh", "team", "PASS", Handed::Env, "TOKEN")
        },
        program: PathBuf::from("/bin/sh"),
    }];
    // The value in its variable, the other in a file only its owner reads; both printed, so
    // the mask is seen to hold for each.
    let script = sh(
        r#"test "$PASS" = 's3cret-value' && test "$(ls -l "$CONF" | cut -c1-10)" = '-rw-------' && cat "$CONF" && echo "$PASS" && echo "$CONF" > kept-path"#,
    );
    let mut base = wanted(project.path(), "team", script);
    base.file = vec!["CONF=KUBECONFIG".into()];
    base.env = vec!["PASS=TOKEN".into()];
    let frames = served_as_asked(&asker, base.clone());
    assert_eq!(frames.last(), Some(&Frame::Exit(0)), "{frames:?}");
    let out = stdout(&frames);
    assert!(!out.contains(TOKEN), "{out}");
    assert!(!out.contains("k8s-s3cret"), "{out}");
    assert!(out.contains("***"), "{out}");
    let kept = std::fs::read_to_string(project.path().join("work/kept-path")).unwrap();
    assert!(
        !Path::new(kept.trim()).exists(),
        "the value's file is removed once the run ends: {kept}"
    );
    /// The `--file`, `--env` and `--dotenv` hand-overs asked for, then the vault.
    type Asking<'a> = (&'a [&'a str], &'a [&'a str], &'a [&'a str], &'a str);
    let hostile: [Asking<'_>; 8] = [
        (&["CONF=KUBECONFIG"], &[], &[], "team"),
        (&[], &["PASS=TOKEN"], &[], "team"),
        (
            &["CONF=KUBECONFIG", "MORE=TOKEN"],
            &["PASS=TOKEN"],
            &[],
            "team",
        ),
        (&["CONF=TOKEN"], &["PASS=KUBECONFIG"], &[], "team"),
        (&["CONF=KUBECONFIG", "PASS=TOKEN"], &[], &[], "team"),
        (&[], &["CONF=KUBECONFIG", "PASS=TOKEN"], &[], "team"),
        (
            &["CONF=KUBECONFIG"],
            &["PASS=TOKEN"],
            &["F=A:TOKEN"],
            "team",
        ),
        (&["CONF=KUBECONFIG"], &["PASS=TOKEN"], &[], "other"),
    ];
    for (file, env, dotenv, vault) in hostile {
        let want = Wanted {
            vault: vault.into(),
            file: file.iter().map(|one| (*one).to_owned()).collect(),
            env: env.iter().map(|one| (*one).to_owned()).collect(),
            dotenv: dotenv.iter().map(|one| (*one).to_owned()).collect(),
            ..base.clone()
        };
        let frames = served_as_asked(&asker, want);
        let [Frame::Refused { why, .. }] = frames.as_slice() else {
            panic!("one refusal for {vault} {file:?} {env:?} {dotenv:?}: {frames:?}");
        };
        assert!(!why.contains(TOKEN) && !why.contains("k8s-s3cret"), "{why}");
        if vault == "team" {
            assert!(
                why.contains(
                    "`purlis secret exec team --file CONF=KUBECONFIG --env PASS=TOKEN -- sh`"
                ),
                "{file:?} {env:?} {dotenv:?}: {why}"
            );
        }
    }
}

/// A `--dotenv` is never a tool's hand-over, so a chat's is refused.
#[test]
fn a_dotenv_hand_over_is_no_tools_so_a_chats_is_refused() {
    let project = project();
    let mut want = wanted(project.path(), "team", sh(r#"cat "$APP_ENV""#));
    want.dotenv = vec!["APP_ENV=DATABASE_URL:TOKEN".into()];
    let frames = served(&asker(project.path(), Some("devops")), want);
    let [Frame::Refused { why, .. }] = frames.as_slice() else {
        panic!("one refusal: {frames:?}");
    };
    assert!(why.contains("sh cannot be one"), "{why}");
}

/// The person's own terminal is not limited: with no app to ask, `secret exec` runs any
/// command, as it always has.
#[test]
fn the_persons_own_terminal_runs_any_command_with_the_vault() {
    let project = project();
    let ctx = Ctx::new(project.path(), Env::of(&[("PATH", "/usr/bin:/bin")]));
    let req = Request {
        vault: "team".into(),
        env: vec!["X=TOKEN".into()],
        dotenv: vec!["F=A:KUBECONFIG".into()],
        command: sh(r#"test -n "$X" && test -s "$F" && echo ran"#),
        ..Request::default()
    };
    let mut rec = Rec::default();
    assert_eq!(exec::exec(&ctx, &req, &mut rec), 0, "{:?}", rec.said);
    assert_eq!(String::from_utf8_lossy(&rec.out), "ran\n");
}

/// An approved credentialed MCP server's line is run as it was approved, and only exactly so.
#[test]
fn an_approved_servers_line_is_matched_exactly() {
    let words: Vec<String> = [
        "secret",
        "exec",
        "ops",
        "--env",
        "GRAFANA_TOKEN=grafana-token",
        "--exec",
        "--",
        "npx",
        "-y",
        "grafana-mcp@1.2.0",
    ]
    .map(String::from)
    .to_vec();
    let command: Vec<String> = ["npx", "-y", "grafana-mcp@1.2.0"]
        .map(String::from)
        .to_vec();
    let want = Wanted {
        vault: "ops".into(),
        env: vec!["GRAFANA_TOKEN=grafana-token".into()],
        command: command.clone(),
        ..Wanted::default()
    };
    assert!(approved_line_is(&words, &want, &command));
    let mut other = command.clone();
    other.push("--evil".into());
    assert!(!approved_line_is(&words, &want, &other), "another command");
    let more = Wanted {
        env: vec!["GRAFANA_TOKEN=grafana-token".into(), "X=other".into()],
        ..want.clone()
    };
    assert!(
        !approved_line_is(&words, &more, &command),
        "another hand-over"
    );
    let elsewhere = Wanted {
        vault: "team".into(),
        ..want.clone()
    };
    assert!(
        !approved_line_is(&words, &elsewhere, &command),
        "another vault"
    );
    let dotenv = Wanted {
        dotenv: vec!["F=A:grafana-token".into()],
        ..want
    };
    assert!(
        !approved_line_is(&words, &dotenv, &command),
        "a dotenv besides"
    );
}

/// An armed browser-login tool, as `shop-login` with its password from `key` (and its user
/// name from `user`, where given) in vault `vault`.
fn shop_login_armed(vault: &str, key: &str, user: Option<&str>) -> crate::sandbox::tools::Ready {
    use crate::sandbox::tools::login::{Login, PASS_VAR, USER_VAR};
    use crate::sandbox::tools::{Handed, Ready, Tool};
    let mut tool = Tool::one("shop-login", vault, PASS_VAR, Handed::File, key);
    if let Some(user) = user {
        tool.values.push(crate::sandbox::tools::Value {
            var: USER_VAR.into(),
            handed: Handed::File,
            key: user.into(),
            optional: false,
        });
    }
    Ready {
        tool: Tool {
            login: Some(Login {
                url: "https://shop.example.test/login".into(),
                origin: "https://shop.example.test".into(),
                form: None,
            }),
            ..tool
        },
        program: PathBuf::new(),
    }
}

/// A browser login run as a command (#2016): purlis performs it in the chat's own browser, so
/// the command runs nothing, writes no session file, and names the browser tool.
#[test]
fn a_browser_login_run_as_a_command_runs_nothing_and_names_the_browser_tool() {
    let project = project();
    let mut asker = asker(project.path(), Some("devops"));
    asker.confines.as_mut().unwrap().tools = vec![shop_login_armed("team", "TOKEN", None)];
    let mut want = wanted(project.path(), "team", vec!["shop-login".into()]);
    want.file = vec!["BROWSER_LOGIN_PASS=TOKEN".into()];
    let frames = served_as_asked(&asker, want);
    let [Frame::Refused { why, code }] = frames.as_slice() else {
        panic!("one refusal: {frames:?}");
    };
    assert_eq!(*code, 2);
    assert!(
        why.contains("call the browser_login tool with login = \"shop-login\""),
        "{why}"
    );
    assert!(!why.contains(TOKEN), "{why}");
    assert!(!project.path().join("work/.playwright-cli").exists());
}

/// The login a chat's browser login fills (#2016): the declared page and the vault's values,
/// read by the app for exactly the tool the chat's start armed.
#[test]
fn a_browser_logins_values_are_read_for_the_tool_the_chats_start_armed() {
    let project = project();
    std::fs::write(
        project.path().join("team.json"),
        serde_json::json!({"TOKEN": TOKEN, "NAME": "qa-person"}).to_string(),
    )
    .unwrap();
    let mut asker = asker(project.path(), Some("devops"));
    asker.confines.as_mut().unwrap().tools = vec![shop_login_armed("team", "TOKEN", Some("NAME"))];
    let login = login_for(&asker, "shop-login", false).expect("the login");
    assert_eq!(login.address, "https://shop.example.test/login");
    assert_eq!(login.password.expose(), TOKEN);
    assert_eq!(
        login.user.as_ref().map(|user| user.expose()),
        Some("qa-person")
    );
    assert!(!format!("{login:?}").contains(TOKEN));
    // #6309: and, filled into the chat's page, they mask its kept screen.
    assert_eq!(
        super::super::handedto::masked_for(
            project.path(),
            7,
            CHAT_7,
            &format!("qa-person {TOKEN}")
        )
        .as_deref(),
        Some("‹secret: NAME› ‹secret: TOKEN›")
    );
}

/// A private key is filled on no page, however its login came to be declared (#4595).
#[test]
fn a_private_key_is_filled_as_no_login() {
    let project = project();
    // Spelled in parts, so this fixture reads as no key to a scan.
    let key = format!(
        "-----BEGIN {0} KEY-----\nabc\n-----END {0} KEY-----\n",
        "PRIVATE"
    );
    std::fs::write(
        project.path().join("team.json"),
        serde_json::json!({"TOKEN": key, "NAME": "qa-person"}).to_string(),
    )
    .unwrap();
    let mut asker = asker(project.path(), Some("devops"));
    asker.confines.as_mut().unwrap().tools = vec![shop_login_armed("team", "TOKEN", Some("NAME"))];
    let why = login_for(&asker, "shop-login", false).unwrap_err();
    assert!(why.contains("private key"), "{why}");
    assert!(!why.contains("BEGIN"), "{why}");
}

/// A login's values follow a fill's rules (#5272), its password's and its user name's alike.
#[test]
fn a_login_follows_the_same_value_rules_as_a_fill() {
    let seeds = [
        "JBSWY3DPEHPK3PXP".to_owned(),
        "JBSW Y3DP EHPK 3PXP".to_owned(),
        format!("{}://totp/shop?secret=JBSWY3DPEHPK3PXP", "otpauth"),
        format!("{}://offline?data=abc", "otpauth-migration"),
    ];
    for seed in &seeds {
        for (token, name) in [(seed.as_str(), "qa-person"), (TOKEN, seed.as_str())] {
            let project = project();
            std::fs::write(
                project.path().join("team.json"),
                serde_json::json!({"TOKEN": token, "NAME": name}).to_string(),
            )
            .unwrap();
            let mut asker = asker(project.path(), Some("devops"));
            asker.confines.as_mut().unwrap().tools =
                vec![shop_login_armed("team", "TOKEN", Some("NAME"))];
            let why = login_for(&asker, "shop-login", false).unwrap_err();
            assert!(why.contains("2FA seed"), "{why}");
            assert!(!why.contains(seed.as_str()), "{why}");
            // And what the person allowed from a notice reads under the same rules.
            let tool = shop_login_armed("team", "TOKEN", Some("NAME")).tool;
            let why = granted_login(&asker, &tool, None).unwrap_err();
            assert!(why.contains("2FA seed"), "{why}");
        }
    }
}

/// What no sandboxed chat is handed a login for (#2016): a login its start did not arm, a tool
/// that is no login, and a vault its persona may not use. Each refusal names no value.
#[test]
fn a_browser_login_is_refused_for_anything_but_its_armed_tool() {
    let project = project();
    let mut asker = asker(project.path(), Some("devops"));
    let why = login_for(&asker, "shop-login", false).unwrap_err();
    assert!(
        why.contains("devops declares no browser login shop-login"),
        "{why}"
    );
    asker.confines.as_mut().unwrap().tools = vec![crate::sandbox::tools::Ready {
        tool: crate::sandbox::tools::Tool::one(
            "shop-login",
            "team",
            "X",
            crate::sandbox::tools::Handed::File,
            "TOKEN",
        ),
        program: PathBuf::from("/usr/bin/true"),
    }];
    let why = login_for(&asker, "shop-login", false).unwrap_err();
    assert!(why.contains("not a browser login"), "{why}");
    asker.confines.as_mut().unwrap().tools = vec![shop_login_armed("other", "TOKEN", None)];
    let why = login_for(&asker, "shop-login", false).unwrap_err();
    assert!(why.contains("vault 'other'"), "{why}");
    assert!(!why.contains("n0t-yours") && !why.contains(TOKEN), "{why}");
}

/// #8583: a login refused for its vault alone names that vault, for the app to raise its Allow
/// Notice; a login refused for anything else, or not refused, names none.
#[test]
fn a_login_refused_for_its_vault_alone_names_the_vault_to_allow() {
    let project = project();
    let mut asker = asker(project.path(), Some("devops"));
    assert_eq!(
        login_vault_refused(&asker, "shop-login", false),
        None,
        "a login the chat has none of"
    );
    asker.confines.as_mut().unwrap().tools = vec![shop_login_armed("team", "TOKEN", None)];
    assert_eq!(
        login_vault_refused(&asker, "shop-login", false),
        None,
        "a vault its persona may use"
    );
    asker.confines.as_mut().unwrap().tools = vec![shop_login_armed("other", "TOKEN", None)];
    assert_eq!(
        login_vault_refused(&asker, "shop-login", false).as_deref(),
        Some("other")
    );
    // Allowed for the persona on this machine, as the Notice's Allow keeps it: nothing to raise.
    crate::sandbox::local::grant_vault(project.path(), "other", "devops").unwrap();
    assert_eq!(login_vault_refused(&asker, "shop-login", false), None);
}

/// A login's own folder is given back to its run, read and write, after the vaults directory's
/// denial: the run reaches it, and every chat stays denied it.
#[test]
fn a_login_s_private_folder_is_given_back_to_its_run_alone() {
    let project = project();
    let root = project.path().canonicalize().unwrap();
    let compiled = compiled(&root);
    let vaults = Ctx::new(&root, Env::of(&[])).vaults_dir();
    let dir = vaults.join(EXEC_DIR).join("login-x");
    let profile = profile_on(
        &compiled,
        &[],
        std::slice::from_ref(&dir),
        &root.join("work"),
        &root,
        &[4242],
    )
    .expect("a profile");
    let denied = denied_at(&profile, &vaults).expect("the vaults directory is denied");
    let given = profile
        .find(&format!(
            "(allow file-read* file-write* (subpath \"{}\"))",
            crate::sandbox::real(&dir).display()
        ))
        .expect("the folder is given back");
    assert!(denied < given, "given back after the denial");
}

/// The folders a brokered run takes no program from include the cache homes a chat's sandbox
/// widens to: a chat writes those, so a `node` or any other program it drops there is never
/// what a tool runs by a bare name (D-PE-ruling-2, for every tool).
#[test]
fn a_run_takes_no_program_from_a_cache_home_the_chat_writes() {
    let project = project();
    let mut asker = asker(project.path(), Some("devops"));
    // Judged as a person's cache home is, outside the temporary folders.
    crate::sandbox::tools::TEMPS_HERE.with(|temps| *temps.borrow_mut() = Some(Vec::new()));
    let home = project.path().join("cache-home");
    let tree = home.join("npm");
    let bare = home.join("git");
    asker.confines.as_mut().unwrap().widened.caches = Some(crate::sandbox::caches::CacheHome {
        root: home.clone(),
        trees: vec![tree.clone()],
        bare: vec![bare.clone()],
        ..Default::default()
    });
    let confines = asker.confines.clone().unwrap();
    let writes = chat_writes(&asker, &confines);
    assert!(
        writes.contains(&tree) && writes.contains(&bare),
        "{writes:?}"
    );
    let elsewhere = tempfile::tempdir().unwrap();
    let path = crate::sandbox::tools::path_outside(
        &format!("{}/bin:/usr/bin", tree.display()),
        elsewhere.path(),
        &writes,
    );
    crate::sandbox::tools::TEMPS_HERE.with(|temps| *temps.borrow_mut() = None);
    assert_eq!(path, "/usr/bin");
}

/// Nor from the stand-ins for its project's declared tools (#10270): no chat writes those, but
/// they run what a `mise.toml` says, which a chat does write.
#[test]
fn a_run_takes_no_program_through_the_projects_own_tools() {
    let project = project();
    let asker = asker(project.path(), Some("devops"));
    let confines = asker.confines.clone().unwrap();
    let data = tempfile::tempdir().unwrap();
    let machine = crate::sandbox::Machine {
        env: crate::secrets::Env::of(&[(
            crate::datahome::HOME_VAR,
            &data.path().display().to_string(),
        )]),
        home: None,
        os: crate::sandbox::Os::Linux,
    };
    let stand_ins = crate::sandbox::project_tools::folder_of(&machine, &asker.root)
        .expect("a data home")
        .join("0123");
    assert!(
        !chat_writes(&asker, &confines)
            .iter()
            .any(|dir| stand_ins.starts_with(dir)),
        "the chat does not write it"
    );
    crate::sandbox::tools::TEMPS_HERE.with(|temps| *temps.borrow_mut() = Some(Vec::new()));
    let path = crate::sandbox::tools::path_outside(
        &format!("{}:/usr/bin", stand_ins.display()),
        &asker.root,
        &takes_no_program_from(&machine, &asker, &confines),
    );
    crate::sandbox::tools::TEMPS_HERE.with(|temps| *temps.borrow_mut() = None);
    assert_eq!(path, "/usr/bin");
}

// ----------------------------------------------------------------------------------------
// qw381: a persona's MCP server's start, tried once more

use crate::secrets::mcpstart;

/// A [`Rec`] whose stdin is `stdin`, handed on as a stream, as a harness's pipe is.
struct Piped {
    rec: Rec,
    stdin: Option<Vec<u8>>,
}

impl Io for Piped {
    fn say(&mut self, line: Say) {
        Io::say(&mut self.rec, line);
    }
    fn out(&mut self, bytes: &[u8]) {
        Io::out(&mut self.rec, bytes);
    }
    fn err(&mut self, bytes: &[u8]) {
        Io::err(&mut self.rec, bytes);
    }
    fn stdout_is_terminal(&self) -> bool {
        false
    }
    fn stdin_is_terminal(&self) -> bool {
        false
    }
    fn read_stdin(&mut self) -> crate::secrets::Zeroizing<String> {
        crate::secrets::Zeroizing::default()
    }
    fn read_hidden(&mut self, _prompt: &str) -> String {
        String::new()
    }
    fn stdin_stream(&mut self) -> Option<Box<dyn Read + Send>> {
        self.stdin
            .take()
            .map(|bytes| Box::new(std::io::Cursor::new(bytes)) as Box<dyn Read + Send>)
    }
}

/// How a stand-in app answers one ask.
#[derive(Clone, Copy)]
enum Answers {
    /// Refuses it before anything runs, for now: the chat is not open yet.
    RefusesForNow,
    /// Refuses it before anything runs, as it will every time: the vault is not the persona's.
    RefusesForGood,
    /// Takes nothing: no app runs it.
    TakesNothing,
    /// Starts it, reads its stdin to the end, and ends with status 1 having said nothing on
    /// stdout: a server that took `initialize` and died.
    DiesSilently,
    /// Starts it, reads its stdin to the end, and echoes it on stdout.
    Echoes,
    /// Starts it, says something on stdout, and ends with status 1.
    SpeaksThenDies,
}

/// A stand-in app that answers the asks made of it in turn as `answers` says, and keeps each
/// ask it read, through the connections `connect` makes.
#[allow(clippy::type_complexity)]
fn a_stand_in_app(
    answers: Vec<Answers>,
) -> (
    impl Fn() -> Option<std::os::unix::net::UnixStream>,
    Arc<Mutex<Vec<Wanted>>>,
) {
    let asked: Arc<Mutex<Vec<Wanted>>> = Arc::default();
    let turn = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let kept = Arc::clone(&asked);
    let connect = move || {
        let n = turn.fetch_add(1, Ordering::SeqCst);
        let answer = *answers.get(n).expect("asked no more than the test answers");
        let (chat_end, app_end) = std::os::unix::net::UnixStream::pair().ok()?;
        let asked = Arc::clone(&kept);
        std::thread::spawn(move || {
            let mut reader = std::io::BufReader::new(app_end.try_clone().unwrap());
            let mut writer = app_end;
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let mut value: Value = serde_json::from_str(&line).unwrap();
            value.as_object_mut().unwrap().remove("token");
            let ask: Ask = serde_json::from_value(value).unwrap();
            asked.lock().unwrap().push(ask.secret_exec);
            let frame = |writer: &mut std::os::unix::net::UnixStream, frame: Frame| {
                let mut line = serde_json::to_vec(&frame).unwrap();
                line.push(b'\n');
                let _ = writer.write_all(&line);
            };
            let read_stdin = |reader: &mut std::io::BufReader<std::os::unix::net::UnixStream>| {
                let mut got = Vec::new();
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 {
                        return got;
                    }
                    match serde_json::from_str::<Input>(&line) {
                        Ok(Input::Stdin(bytes)) => got.extend(unb64(&bytes)),
                        _ => return got,
                    }
                }
            };
            match answer {
                Answers::RefusesForNow => frame(
                    &mut writer,
                    Frame::Refused {
                        why: "chat 7 is not one this app has open".into(),
                        code: NOT_YET,
                    },
                ),
                Answers::RefusesForGood => frame(
                    &mut writer,
                    Frame::Refused {
                        why: "vault 'team' is not one persona 'x' may use".into(),
                        code: 1,
                    },
                ),
                Answers::TakesNothing => frame(
                    &mut writer,
                    Frame::Refused {
                        why: crate::hookwire::NOTHING_ANSWERS.into(),
                        code: 1,
                    },
                ),
                Answers::DiesSilently => {
                    frame(&mut writer, Frame::Started);
                    read_stdin(&mut reader);
                    frame(
                        &mut writer,
                        Frame::Stderr(b64(b"cannot reach the cluster\n")),
                    );
                    frame(&mut writer, Frame::Exit(1));
                }
                Answers::Echoes => {
                    frame(&mut writer, Frame::Started);
                    let got = read_stdin(&mut reader);
                    frame(&mut writer, Frame::Stdout(b64(&got)));
                    frame(&mut writer, Frame::Exit(0));
                }
                Answers::SpeaksThenDies => {
                    frame(&mut writer, Frame::Started);
                    frame(&mut writer, Frame::Stdout(b64(b"{}\n")));
                    frame(&mut writer, Frame::Exit(1));
                }
            }
        });
        Some(chat_end)
    };
    (connect, asked)
}

/// The harness's first message to a server, as it writes it on the server's stdin.
const INITIALIZE: &[u8] = b"{\"jsonrpc\":\"2.0\",\"id\":0,\"method\":\"initialize\"}\n";

fn start_server(
    connect: &dyn Fn() -> Option<std::os::unix::net::UnixStream>,
    io: &mut Piped,
) -> Option<i32> {
    let project = project();
    let ctx = Ctx::new(project.path(), Env::of(&[("PATH", "/usr/bin:/bin")]));
    let req = Request {
        vault: "team".into(),
        env: vec!["X=TOKEN".into()],
        ..Request::default()
    };
    started_server(
        &ctx,
        &req,
        &["elastic-mcp".to_owned()],
        7,
        None,
        "elasticsearch",
        connect,
        io,
    )
}

fn piped() -> Piped {
    Piped {
        rec: Rec::default(),
        stdin: Some(INITIALIZE.to_vec()),
    }
}

/// T-3: a server whose first run ends before it speaks is started once more, and the second run
/// reads the `initialize` the first one took. The second ask says it is the last.
#[test]
fn a_server_that_fails_once_then_works_is_tried_once_more_with_what_it_was_sent() {
    let (connect, asked) = a_stand_in_app(vec![Answers::DiesSilently, Answers::Echoes]);
    let mut io = piped();
    let code = start_server(&connect, &mut io);
    assert_eq!(code, Some(0), "{:?}", io.rec.said);
    assert_eq!(
        io.rec.out, INITIALIZE,
        "the second run read the first message"
    );
    let asked = asked.lock().unwrap();
    let tries: Vec<_> = asked.iter().map(|w| w.mcp.clone()).collect();
    assert_eq!(
        tries,
        [
            Some(mcpstart::McpStart {
                server: "elasticsearch".into(),
                last: false
            }),
            Some(mcpstart::McpStart {
                server: "elasticsearch".into(),
                last: true
            }),
        ]
    );
    assert!(
        io.rec
            .said
            .iter()
            .any(|said| matches!(said, Say::Info(t) if t == mcpstart::AGAIN)),
        "the harness's log says it was tried again: {:?}",
        io.rec.said
    );
}

/// A run refused because the chat was not open yet is tried again: it may still be starting.
#[test]
fn a_server_refused_once_then_run_is_tried_once_more() {
    let (connect, asked) = a_stand_in_app(vec![Answers::RefusesForNow, Answers::Echoes]);
    let mut io = piped();
    assert_eq!(start_server(&connect, &mut io), Some(0));
    assert_eq!(io.rec.out, INITIALIZE);
    assert_eq!(asked.lock().unwrap().len(), 2);
}

/// T-3: a second failure is given up, with the app's own words, and only twice was it asked.
#[test]
fn a_server_that_fails_twice_is_given_up_after_the_last_try() {
    let (connect, asked) = a_stand_in_app(vec![Answers::DiesSilently, Answers::RefusesForNow]);
    let mut io = piped();
    assert_eq!(start_server(&connect, &mut io), Some(NOT_YET));
    assert!(io.rec.out.is_empty());
    assert_eq!(asked.lock().unwrap().len(), 2);
    assert!(
        matches!(io.rec.said.last(), Some(Say::Err(why)) if why.contains("not one this app has open")),
        "{:?}",
        io.rec.said
    );
}

/// A refusal that is the same every time (the vault, the command) is not asked again: one
/// cause, one failure.
#[test]
fn a_server_refused_for_good_is_not_tried_again() {
    let (connect, asked) = a_stand_in_app(vec![Answers::RefusesForGood]);
    let mut io = piped();
    assert_eq!(start_server(&connect, &mut io), Some(1));
    assert_eq!(asked.lock().unwrap().len(), 1);
}

/// Where the second ask finds no app to run it after the first run took the stdin, nothing runs
/// here: the stdin is that run's, and a run here would read none of it.
#[test]
fn a_second_ask_no_app_takes_never_runs_here_once_a_run_took_the_stdin() {
    let (connect, asked) = a_stand_in_app(vec![Answers::DiesSilently, Answers::TakesNothing]);
    let mut io = piped();
    assert_eq!(start_server(&connect, &mut io), Some(1));
    assert_eq!(asked.lock().unwrap().len(), 2);
    assert!(
        matches!(io.rec.said.last(), Some(Say::Err(why)) if why == GIVEN_OVER),
        "{:?}",
        io.rec.said
    );
    // And a first ask no app takes runs here, as any `secret exec` does: no run has its stdin.
    let (connect, _) = a_stand_in_app(vec![Answers::TakesNothing]);
    assert_eq!(start_server(&connect, &mut piped()), None);
}

/// A server that spoke is the harness's: it is never started a second time behind its back.
#[test]
fn a_server_that_spoke_is_never_tried_again() {
    let (connect, asked) = a_stand_in_app(vec![Answers::SpeaksThenDies]);
    let mut io = piped();
    assert_eq!(start_server(&connect, &mut io), Some(1));
    assert_eq!(asked.lock().unwrap().len(), 1);
}

/// What tells a server's start from any other `secret exec`: purlis's mark, naming a server.
#[test]
fn only_a_marked_start_names_a_server() {
    let none = |_: &str| None;
    assert_eq!(mcpstart::server_in(&none), None);
    let marked = |name: &str| (name == mcpstart::SERVER_ENV).then(|| "elasticsearch".to_owned());
    assert_eq!(mcpstart::server_in(&marked), Some("elasticsearch".into()));
    let odd = |name: &str| (name == mcpstart::SERVER_ENV).then(|| "bad name".to_owned());
    assert_eq!(mcpstart::server_in(&odd), None);
}

/// T-3: the error the person and the chat are shown is the server's own, and a vault value it
/// printed is masked: the run's mask, then purlis's on the text.
#[test]
fn a_failed_starts_error_carries_no_value_from_the_vault() {
    let project = project();
    let mut want = wanted(
        project.path(),
        "team",
        sh(r#"echo "cannot log in with $X" >&2; exit 2"#),
    );
    want.env = vec!["X=TOKEN".into()];
    let (asker, want) = as_tool(asker(project.path(), Some("devops")), want);
    let (reader, _keep) = held_open();
    let wire = Wire::default();
    let (watch, seen) = mcpstart::Watch::new(Box::new(wire.clone()));
    serve_wrapped(&asker, want, reader, Box::new(watch), Wrap::Unwrapped);
    let failure = seen.lock().unwrap().failure().expect("it failed");
    assert_eq!(failure, "cannot log in with ***");
    assert!(!failure.contains(TOKEN));
    // What passed through is what the chat would have been sent, frame for frame.
    let passed = String::from_utf8(wire.0.lock().unwrap().clone()).unwrap();
    assert!(
        passed
            .lines()
            .all(|l| serde_json::from_str::<Frame>(l).is_ok())
    );
}

/// qw381, the root cause: a chat's MCP server asks for its run before the app has recorded the
/// chat as open. The record is waited for, so the run is not refused for a start still under
/// way; one that never comes is refused once the wait is over.
#[test]
fn a_chat_still_starting_is_waited_for_and_one_never_recorded_is_not() {
    let looked = std::cell::Cell::new(0);
    let found = once_recorded(
        || {
            looked.set(looked.get() + 1);
            (looked.get() >= 3).then_some("chat 7")
        },
        Duration::from_secs(5),
    );
    assert_eq!(found, Some("chat 7"));
    assert_eq!(looked.get(), 3);
    let began = std::time::Instant::now();
    assert_eq!(
        once_recorded(|| None::<u32>, Duration::from_millis(120)),
        None
    );
    assert!(began.elapsed() >= Duration::from_millis(120));
}

/// `forwarded` itself: a `secret exec` whose environment carries purlis's mark is a server's
/// start and is tried once more after a first run that ended before it spoke; the same command
/// without the mark is any other command and is asked for once. Through the app's hook channel.
#[test]
fn only_a_marked_secret_exec_is_tried_again_through_the_app() {
    for (marked, asks) in [(true, 2), (false, 1)] {
        let project = project();
        let asked = Arc::new(AtomicBool::new(false));
        let count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counting = Arc::clone(&count);
        let (_dir, _reading, mut env) = an_app(
            Box::new(move |_ask, mut reader, mut writer| {
                let n = counting.fetch_add(1, Ordering::SeqCst);
                let frame = |writer: &mut Box<dyn Write + Send>, frame: Frame| {
                    let mut line = serde_json::to_vec(&frame).unwrap();
                    line.push(b'\n');
                    let _ = writer.write_all(&line);
                };
                frame(&mut writer, Frame::Started);
                let mut got = Vec::new();
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 {
                        break;
                    }
                    match serde_json::from_str::<Input>(&line) {
                        Ok(Input::Stdin(bytes)) => got.extend(unb64(&bytes)),
                        _ => break,
                    }
                }
                if n > 0 {
                    frame(&mut writer, Frame::Stdout(b64(&got)));
                    frame(&mut writer, Frame::Exit(0));
                } else {
                    frame(&mut writer, Frame::Exit(1));
                }
            }),
            Arc::clone(&asked),
        );
        if marked {
            env.push((mcpstart::SERVER_ENV.to_owned(), "elasticsearch".to_owned()));
        }
        let ctx = chat_ctx(project.path(), &env);
        let req = Request {
            vault: "team".into(),
            env: vec!["X=TOKEN".into()],
            ..Request::default()
        };
        let mut io = piped();
        let code = forwarded(&ctx, &req, &["elastic-mcp".to_owned()], &mut io);
        assert_eq!(count.load(Ordering::SeqCst), asks, "marked: {marked}");
        if marked {
            assert_eq!(code, Some(0));
            assert_eq!(io.rec.out, INITIALIZE);
        } else {
            assert_eq!(code, Some(1));
        }
    }
}

/// `asker`, whose chat's start armed the tool `name` of `vault` handing `X=TOKEN`, found as
/// `program`: a tool declared under a name its program's file does not have (#1977).
fn armed_as(mut asker: Asker, name: &str, vault: &str, program: &Path) -> Asker {
    use crate::sandbox::tools::{Handed, Ready, Tool};
    asker
        .confines
        .as_mut()
        .expect("sandboxed")
        .tools
        .push(Ready {
            tool: Tool::one(name, vault, "X", Handed::Env, "TOKEN"),
            program: program.to_path_buf(),
        });
    asker
}

/// Every folder of a run's named link left in the project at `root`'s exec folder.
fn named_links_left(root: &Path) -> Vec<PathBuf> {
    let exec = Ctx::new(root, Env::of(&[])).vaults_dir().join(EXEC_DIR);
    std::fs::read_dir(exec)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with(NAMED_PREFIX)
        })
        .map(|entry| entry.path())
        .collect()
}

#[test]
fn a_tool_declared_under_another_name_runs_its_program_under_that_name() {
    let Some(xz) = crate::testmulticall::xz() else {
        let _ = writeln!(std::io::stderr(), "skipped: no xz on this machine");
        return;
    };
    let project = project();
    let root = project.path().canonicalize().unwrap();
    let file = crate::testmulticall::packed(&xz, &root.join("work"), "unpacked\n");
    // `unxz` is a link to xz: the chat runs the program the link resolves to, by its path.
    let asker = armed_as(asker(&root, Some("devops")), "unxz", "team", &xz);
    let mut want = wanted(
        &root,
        "team",
        vec![
            xz.display().to_string(),
            "-c".into(),
            file.display().to_string(),
        ],
    );
    want.env = vec!["X=TOKEN".into()];
    let frames = served_as_asked(&asker, want);
    // `xz -c` would pack it again: started as `unxz`, the same program unpacks.
    assert_eq!(stdout(&frames), "unpacked\n", "{frames:?}");
    assert!(frames.contains(&Frame::Exit(0)), "{frames:?}");
    assert_eq!(
        named_links_left(&root),
        Vec::<PathBuf>::new(),
        "the run's link went with it"
    );
}

/// [`a_tool_declared_under_another_name_runs_its_program_under_that_name`] in the run's
/// sandbox, applied for real where this machine can apply one: macOS's `gunzip` is also its
/// `gzcat`, which writes what it unpacks to standard output. Not its `zcat`: started as that it
/// reads only `<file>.Z`, as `compress`'s does.
#[cfg(target_os = "macos")]
#[test]
fn a_wrapped_tool_declared_under_another_name_runs_under_that_name() {
    let can_apply = crate::forklock::status(
        std::process::Command::new(crate::sandbox::backend::SANDBOX_EXEC).args([
            "-p",
            "(version 1)(allow default)",
            "/usr/bin/true",
        ]),
    )
    .is_ok_and(|s| s.success());
    if !can_apply {
        let _ = writeln!(
            std::io::stderr(),
            "skipped: this process is already sandboxed, so no second profile applies"
        );
        return;
    }
    let project = project();
    let root = project.path().canonicalize().unwrap();
    let packed = crate::forklock::spawn(
        std::process::Command::new("/usr/bin/gzip")
            .arg("-c")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped()),
    )
    .and_then(|mut child| {
        child.stdin.take().unwrap().write_all(b"unpacked\n")?;
        child.wait_with_output()
    })
    .unwrap();
    let file = root.join("work/packed.gz");
    std::fs::write(&file, packed.stdout).unwrap();
    let asker = armed_as(
        asker(&root, Some("devops")),
        "gzcat",
        "team",
        Path::new("/usr/bin/gunzip"),
    );
    let mut want = wanted(
        &root,
        "team",
        vec!["/usr/bin/gunzip".into(), file.display().to_string()],
    );
    want.env = vec!["X=TOKEN".into()];
    let (reader, _keep) = held_open();
    let wire = Wire::default();
    serve_wrapped(&asker, want, reader, Box::new(wire.clone()), Wrap::Seatbelt);
    let text = String::from_utf8(wire.0.lock().unwrap().clone()).unwrap();
    let frames: Vec<Frame> = text
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    // As `gunzip` it would unpack beside the file and say nothing.
    assert_eq!(stdout(&frames), "unpacked\n", "{frames:?}");
    assert!(file.exists(), "the packed file is left as it was");
    assert_eq!(
        named_links_left(&root),
        Vec::<PathBuf>::new(),
        "the run's link went with it"
    );
}

/// A chat started without the sandbox (#2560): its persona's browser login is read from the
/// project's settings and this machine's Allow at the login itself, as a sandboxed chat's start
/// arms it, with the same vault rules; a login this machine has not allowed fills nothing.
#[test]
fn a_chat_started_without_the_sandbox_gets_its_personas_allowed_login() {
    let project = project();
    std::fs::write(
        project.path().join("charter.toml"),
        "[sandbox]\nmode = \"on\"\n\n[sandbox.personas.devops]\ntools = { shop-login = { \
         vault = \"team\", browser = \"https://shop.example.test/login\", key = \"TOKEN\" } }\n",
    )
    .unwrap();
    let mut asker = asker(project.path(), Some("devops"));
    asker.confines = None;
    let why = login_for(&asker, "shop-login", true).unwrap_err();
    assert!(why.contains("not allowed on this machine"), "{why}");
    assert!(!why.contains(TOKEN), "{why}");
    let tool = shop_login_armed("team", "TOKEN", None).tool;
    crate::sandbox::local::allow_persona_hosts(
        project.path(),
        "devops",
        &crate::sandbox::persona::digest_of(&[], std::slice::from_ref(&tool), false),
    )
    .unwrap();
    let login = login_for(&asker, "shop-login", true).expect("the login");
    assert_eq!(login.address, "https://shop.example.test/login");
    assert_eq!(login.password.expose(), TOKEN);
    let why = login_for(&asker, "mail-login", true).unwrap_err();
    assert!(
        why.contains("devops declares no browser login mail-login"),
        "{why}"
    );
    // On no persona, nothing.
    let mut nobody = asker.clone();
    nobody.persona = None;
    assert!(login_for(&nobody, "shop-login", true).is_err());
}

/// A chat a sandbox still holds, reattached with no record of its start because its sandbox
/// changed while no window was there (D-2006-11, #2560): never taken for one started without
/// the sandbox. It is offered a restart, and nothing is read from the vault.
#[test]
fn a_held_chat_with_no_record_of_its_start_is_offered_a_restart_for_a_login() {
    let project = project();
    std::fs::write(
        project.path().join("charter.toml"),
        "[sandbox]\nmode = \"on\"\n\n[sandbox.personas.devops]\ntools = { shop-login = { \
         vault = \"team\", browser = \"https://shop.example.test/login\", key = \"TOKEN\" } }\n",
    )
    .unwrap();
    let tool = shop_login_armed("team", "TOKEN", None).tool;
    crate::sandbox::local::allow_persona_hosts(
        project.path(),
        "devops",
        &crate::sandbox::persona::digest_of(&[], std::slice::from_ref(&tool), false),
    )
    .unwrap();
    let mut held = asker(project.path(), Some("devops"));
    held.confines = None;
    let why = login_for(&held, "shop-login", false).unwrap_err();
    assert!(why.contains("restart the chat"), "{why}");
    assert!(!why.contains(TOKEN), "{why}");
    // The same chat started without the sandbox gets it.
    assert!(login_for(&held, "shop-login", true).is_ok());
}

/// A chat on no persona has no login, whatever persona the project gives new chats by default
/// (#2560): the vault rule is the one every brokered read of a vault holds to.
#[test]
fn a_chat_on_no_persona_is_refused_a_login_though_the_project_has_a_default() {
    let project = project();
    std::fs::write(
        project.path().join("charter.toml"),
        "[persona]\ndefault = \"devops\"\n\n[sandbox]\nmode = \"on\"\n\n\
         [sandbox.personas.devops]\ntools = { shop-login = { vault = \"team\", browser = \
         \"https://shop.example.test/login\", key = \"TOKEN\" } }\n",
    )
    .unwrap();
    let tool = shop_login_armed("team", "TOKEN", None).tool;
    crate::sandbox::local::allow_persona_hosts(
        project.path(),
        "devops",
        &crate::sandbox::persona::digest_of(&[], std::slice::from_ref(&tool), true),
    )
    .unwrap();
    let mut nobody = asker(project.path(), None);
    nobody.confines = None;
    let why = login_for(&nobody, "shop-login", true).unwrap_err();
    assert!(why.contains("runs as no persona"), "{why}");
    assert!(!why.contains(TOKEN), "{why}");
}

/// What a hand-over compares a signed-in browser by (#2699): the identity of the login as
/// declared and allowed now, the one its values are read and its store kept by, read with no
/// value; another declaration of the same name has another.
#[test]
fn a_login_allowed_now_answers_the_identity_its_values_are_read_by() {
    let project = project();
    std::fs::write(
        project.path().join("team.json"),
        serde_json::json!({"TOKEN": TOKEN, "OTHER": "x"}).to_string(),
    )
    .unwrap();
    let mut asker = asker(project.path(), Some("devops"));
    asker.confines.as_mut().unwrap().tools = vec![shop_login_armed("team", "TOKEN", None)];
    let (_, read_by) =
        login_and_identity_for(&asker, "shop-login", false, None).expect("the login");

    let allowed = login_allowed(&asker, "shop-login", false).expect("allowed");
    assert_eq!(allowed, read_by);

    asker.confines.as_mut().unwrap().tools = vec![shop_login_armed("team", "OTHER", None)];
    let declared_otherwise = login_allowed(&asker, "shop-login", false).expect("allowed");
    assert_ne!(declared_otherwise, read_by);
}

/// What is logged at `info` and up while `during` runs on this thread, as a host that is a
/// service (`purlis serve`) logs it.
fn logged_as_a_service(during: impl FnOnce()) -> String {
    #[derive(Clone, Default)]
    struct Kept(Arc<Mutex<Vec<u8>>>);
    impl std::io::Write for Kept {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let kept = Kept::default();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .with_writer({
            let kept = kept.clone();
            move || kept.clone()
        })
        .finish();
    crate::applog::as_a_service_on_this_thread(true);
    tracing::subscriber::with_default(subscriber, during);
    crate::applog::as_a_service_on_this_thread(false);
    String::from_utf8(kept.0.lock().unwrap().clone()).unwrap()
}

/// **A runner's journal never names a vault** (#2838): under `purlis serve`, a brokered
/// `secret exec` that is refused is logged by its program alone, though the refusal names the
/// vaults.
#[test]
fn under_a_service_a_refused_brokered_run_is_logged_by_its_program_and_never_a_vault() {
    let project = project();
    let logged = logged_as_a_service(|| {
        let mut refused = wanted(project.path(), "other", sh("echo no"));
        refused.env = vec!["X=TOKEN".into()];
        let frames = served(&asker(project.path(), Some("devops")), refused);
        assert!(
            matches!(frames.as_slice(), [Frame::Refused { .. }]),
            "{frames:?}"
        );
    });
    assert!(logged.contains("/bin/sh"), "the program is said: {logged}");
    for vault in ["team", "other"] {
        assert!(
            !logged.contains(vault),
            "vault {vault} was logged: {logged}"
        );
    }
}

/// [`under_a_service_a_refused_brokered_run_is_logged_by_its_program_and_never_a_vault`], for a
/// run that is answered: the line of what ran names its program, never its vault.
#[test]
fn under_a_service_a_brokered_run_is_logged_by_its_program_and_never_its_vault() {
    let project = project();
    let logged = logged_as_a_service(|| {
        let mut ran = wanted(project.path(), "team", sh("echo ok"));
        ran.env = vec!["X=TOKEN".into()];
        let frames = served(&asker(project.path(), Some("devops")), ran);
        assert_eq!(frames.first(), Some(&Frame::Started), "{frames:?}");
    });
    assert!(
        logged.contains("ran `/bin/sh`"),
        "the program is said: {logged}"
    );
    assert!(!logged.contains("team"), "the vault was logged: {logged}");
}

/// #6309: a value a brokered run was handed is known to mask the chat's kept screen with, under
/// its vault entry's name, and only that chat's.
#[test]
fn a_value_a_brokered_run_was_handed_masks_the_chat_s_kept_screen_under_its_entry_s_name() {
    let project = project();
    let mut ran = wanted(project.path(), "team", sh("echo ok"));
    ran.env = vec!["X=TOKEN".into()];
    let frames = served(&asker(project.path(), Some("devops")), ran);
    assert_eq!(frames.first(), Some(&Frame::Started), "{frames:?}");

    let shown = format!("printed {TOKEN}\r\n");
    assert_eq!(
        super::super::handedto::masked_for(project.path(), 7, CHAT_7, &shown).as_deref(),
        Some("printed ‹secret: TOKEN›\r\n")
    );
    assert_eq!(
        super::super::handedto::masked_for(project.path(), 8, CHAT_7, &shown).as_deref(),
        Some(shown.as_str())
    );
}

// ----------------------------------------------------------------------------------------
// A runner's host: a declared tool run on the values its desktop handed (#2047)

/// A runner's project: no vault and no registry, only the chat's folder `work`.
fn a_runners_project() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::create_dir(tmp.path().join("work")).unwrap();
    tmp
}

/// The values a runner's desktop sent for a run of `KUBECONFIG`.
fn kubeconfig_handed() -> Handed {
    Handed::of(
        7,
        "sh",
        "a-run",
        [("KUBECONFIG".to_owned(), KUBECONFIG.to_owned())],
    )
}

/// Every frame a runner's host wrote for `wanted`, run unwrapped on `handed`, the values its
/// desktop sent for that one run, as the tool `asker`'s start armed; the asker's connection held
/// open until the run is done, or gone from the start where `gone`.
fn served_handed_to(asker: &Asker, wanted: Wanted, handed: Handed, gone: bool) -> Vec<Frame> {
    let (asker, wanted) = as_tool(asker.clone(), wanted);
    let (reader, _keep) = held_open();
    let reader = if gone {
        Box::new(std::io::Cursor::new(Vec::new())) as Box<dyn BufRead + Send>
    } else {
        reader
    };
    let wire = Wire::default();
    serve_handed_wrapped(
        &asker,
        wanted,
        handed,
        reader,
        Box::new(wire.clone()),
        Wrap::Unwrapped,
    );
    let bytes = wire.0.lock().unwrap().clone();
    String::from_utf8(bytes)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).expect("every line is a frame"))
        .collect()
}

fn served_handed(asker: &Asker, wanted: Wanted, handed: Handed) -> Vec<Frame> {
    served_handed_to(asker, wanted, handed, false)
}

/// Every file under `dir`, read whole, that holds `value`.
fn files_holding(dir: &Path, value: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return found;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            found.extend(files_holding(&path, value));
        } else if std::fs::read(&path)
            .is_ok_and(|bytes| String::from_utf8_lossy(&bytes).contains(value))
        {
            found.push(path);
        }
    }
    found
}

/// Nothing of the value is left where the run was: in the project, in the run's temporary
/// folder `tmp`, in its credential file, or in any frame.
fn nothing_left(project: &Path, tmp: Option<&Path>, frames: &[Frame]) {
    assert_eq!(
        files_holding(project, "k8s-s3cret"),
        Vec::<PathBuf>::new(),
        "no value is left in the project"
    );
    if let Some(tmp) = tmp {
        assert!(
            !tmp.exists(),
            "its temporary folder {} went with it",
            tmp.display()
        );
    }
    let wire = serde_json::to_string(frames).unwrap();
    assert!(!wire.contains("k8s-s3cret"), "{wire}");
    assert!(!wire.contains(&b64(KUBECONFIG.as_bytes())), "{wire}");
}

#[test]
fn a_runners_host_runs_a_declared_tool_on_the_values_its_desktop_handed_and_keeps_none() {
    let project = a_runners_project();
    let mut want = wanted(
        project.path(),
        "team",
        sh(
            r#"echo "$KUBECONFIG"; echo "$TMPDIR"; cat "$KUBECONFIG" > "$TMPDIR/copy"; cat "$KUBECONFIG"; cat "$KUBECONFIG" >&2"#,
        ),
    );
    want.file = vec!["KUBECONFIG=KUBECONFIG".into()];

    let frames = served_handed(
        &asker(project.path(), Some("devops")),
        want,
        kubeconfig_handed(),
    );

    assert_eq!(frames.first(), Some(&Frame::Started), "{frames:?}");
    assert_eq!(frames.last(), Some(&Frame::Exit(0)), "{frames:?}");
    let out = stdout(&frames);
    let mut lines = out.lines();
    let file = PathBuf::from(lines.next().unwrap());
    let tmp = PathBuf::from(lines.next().unwrap());
    assert!(out.contains("***"), "the value is masked on stdout: {out}");
    assert!(stderr(&frames).contains("***"), "and on stderr");
    assert!(!file.exists(), "its file went with the run");
    nothing_left(project.path(), Some(&tmp), &frames);
}

#[test]
fn a_runners_run_that_fails_keeps_none_of_its_values() {
    let project = a_runners_project();
    let mut want = wanted(
        project.path(),
        "team",
        sh(r#"echo "$TMPDIR"; cat "$KUBECONFIG" > "$TMPDIR/copy"; exit 3"#),
    );
    want.file = vec!["KUBECONFIG=KUBECONFIG".into()];

    let frames = served_handed(
        &asker(project.path(), Some("devops")),
        want,
        kubeconfig_handed(),
    );

    assert_eq!(frames.last(), Some(&Frame::Exit(3)), "{frames:?}");
    let tmp = PathBuf::from(stdout(&frames).lines().next().unwrap().to_owned());
    nothing_left(project.path(), Some(&tmp), &frames);
}

#[test]
fn a_runners_run_stopped_as_its_asker_goes_keeps_none_of_its_values() {
    let project = a_runners_project();
    let mut want = wanted(
        project.path(),
        "team",
        sh(r#"cat "$KUBECONFIG" > "$TMPDIR/copy"; sleep 30"#),
    );
    want.file = vec!["KUBECONFIG=KUBECONFIG".into()];
    let began = std::time::Instant::now();

    let frames = served_handed_to(
        &asker(project.path(), Some("devops")),
        want,
        kubeconfig_handed(),
        true,
    );

    assert!(began.elapsed() < Duration::from_secs(10), "it was stopped");
    assert!(
        matches!(frames.last(), Some(Frame::Exit(code)) if *code != 0),
        "{frames:?}"
    );
    nothing_left(project.path(), None, &frames);
}

#[test]
fn a_runners_run_logs_none_of_its_values() {
    let project = a_runners_project();
    let mut want = wanted(project.path(), "team", sh("true"));
    want.file = vec!["KUBECONFIG=KUBECONFIG".into()];
    let asker = asker(project.path(), Some("devops"));

    let logged = logged_as_a_service(|| {
        served_handed(&asker, want.clone(), kubeconfig_handed());
    });

    assert!(logged.contains("ran"), "the run is logged: {logged}");
    assert!(!logged.contains("k8s-s3cret"), "{logged}");
    assert!(!logged.contains("team"), "nor the vault: {logged}");
}

/// Every line of chat `chat`'s trace in `project`.
fn traced(project: &Path, chat: &str) -> Vec<serde_json::Value> {
    std::fs::read_to_string(crate::trace::file(project, chat))
        .unwrap_or_default()
        .lines()
        .map(|line| serde_json::from_str(line).expect("a trace line"))
        .collect()
}

/// A token from the cluster's operator is no desktop's (#4332): the record says where it came from
/// and names no request, which no `secret.forwarded` would answer.
#[test]
fn a_runners_record_of_a_run_on_a_cluster_token_says_it_came_from_the_cluster() {
    let project = a_runners_project();
    let mut want = wanted(project.path(), "team", sh("true"));
    want.file = vec!["KUBECONFIG=KUBECONFIG".into()];
    let handed = Handed::from_the_cluster(
        7,
        "sh",
        "a-run",
        [("KUBECONFIG".to_owned(), KUBECONFIG.to_owned())],
    );

    served_handed(&asker(project.path(), Some("devops")), want, handed);

    let ran = traced(project.path(), "7");
    let ran = ran
        .iter()
        .find(|line| line["event"] == "secret-exec")
        .expect("the run is recorded");
    assert_eq!(ran["from"], "cluster", "{ran}");
    assert!(ran["request"].is_null(), "{ran}");
}

/// What crosses the link says nothing of the cluster, so a desktop's values cannot be recorded so.
#[test]
fn nothing_read_off_the_link_is_recorded_as_the_clusters() {
    let line = serde_json::to_value(Handed::from_the_cluster(
        7,
        "kubectl",
        "a-run",
        [("KUBECONFIG".to_owned(), "v".to_owned())],
    ))
    .unwrap();
    assert_eq!(line.as_object().unwrap().len(), 4, "{line}");
    let read: Handed = serde_json::from_value(line).unwrap();
    assert!(!read.from_the_cluster);
}

#[test]
fn a_runners_record_of_a_run_says_its_values_came_from_its_desktop() {
    let project = a_runners_project();
    let mut want = wanted(project.path(), "team", sh("true"));
    want.file = vec!["KUBECONFIG=KUBECONFIG".into()];

    served_handed(
        &asker(project.path(), Some("devops")),
        want,
        kubeconfig_handed(),
    );

    let ran = traced(project.path(), "7");
    let ran = ran
        .iter()
        .find(|line| line["event"] == "secret-exec")
        .expect("the run is recorded");
    assert_eq!(ran["mode"], "brokered");
    assert_eq!(ran["from"], "desktop", "{ran}");
    assert_eq!(
        ran["request"],
        request_of("a-run"),
        "the request the desktop's record answers"
    );
    assert!(!ran.to_string().contains("k8s-s3cret"), "{ran}");
}

#[test]
fn a_value_sent_to_a_runner_is_recorded_on_the_desktop_by_its_keys_and_never_its_value() {
    let desktop = tempfile::tempdir().unwrap();
    let handed = Handed::of(
        7,
        "kubectl",
        "a-run",
        [
            ("KUBECONFIG".to_owned(), KUBECONFIG.to_owned()),
            ("TOKEN".to_owned(), "t0ken-s3cret".to_owned()),
        ],
    );

    let forwarded = Forwarded::of(&handed);
    drop(handed);
    forwarded.record(
        desktop.path(),
        &Sent {
            persona: "devops",
            vault: "team",
            pool: "builds",
            runner: "01JB0RUNNER0000000000000000",
            standing: false,
        },
    );

    let lines = traced(desktop.path(), "7");
    assert_eq!(lines.len(), 1, "{lines:?}");
    let sent = &lines[0];
    assert_eq!(sent["event"], "secret.forwarded");
    assert_eq!(sent["vault"], "team");
    assert_eq!(
        sent["key_names"],
        serde_json::json!(["KUBECONFIG", "TOKEN"])
    );
    assert_eq!(sent["runner"], "01JB0RUNNER0000000000000000");
    assert_eq!(sent["pool"], "builds");
    assert_eq!(sent["chat"], 7);
    assert_eq!(sent["persona"], "devops");
    assert_eq!(sent["tool"], "kubectl");
    assert_eq!(sent["request"], request_of("a-run"));
    let said = sent.to_string();
    assert!(
        !said.contains("k8s-s3cret") && !said.contains("t0ken-s3cret"),
        "{said}"
    );
    assert!(
        !said.contains("a-run"),
        "the run's own number is never written: {said}"
    );
    assert!(
        crate::secrets::cmd::HANDED_OUT.contains(&FORWARDED),
        "kept by the sweep until it is audited"
    );
}

#[test]
fn a_request_is_named_by_a_digest_of_its_run_that_tells_runs_apart() {
    assert_eq!(request_of("a-run"), request_of("a-run"));
    assert_ne!(request_of("a-run"), request_of("another-run"));
    // The first 8 bytes of SHA-256 of "a-run", in hex.
    assert_eq!(request_of("a-run"), "484d9350f0337a01");
}

#[test]
fn the_values_sent_for_a_run_say_their_keys_alone() {
    let handed = kubeconfig_handed();
    let said = format!("{handed:?}");
    assert!(said.contains("KUBECONFIG"), "{said}");
    assert!(!said.contains("k8s-s3cret"), "{said}");
    let line = serde_json::to_string(&handed).unwrap();
    let back: Handed = serde_json::from_str(&line).unwrap();
    assert_eq!(back, handed, "crosses the link whole");
    assert!(back.is_for(7, "sh", "a-run"));
    assert!(
        !back.is_for(7, "sh", "another-run"),
        "never for another run"
    );
    assert!(!back.is_for(8, "sh", "a-run"), "nor another chat's");
    assert!(!back.is_for(7, "kubectl", "a-run"), "nor another tool's");
}

/// A GitHub App's tool (#2053, E2): its run is handed the token minted from the App's key in
/// `GH_TOKEN`, and the key itself reaches nothing of the run: not its environment, not its
/// output, not a frame.
#[test]
fn a_github_app_tool_is_handed_the_token_minted_for_it_and_never_its_key() {
    use crate::sandbox::tools::{Handed, Ready, Tool, mint::Mint};
    let project = project();
    // The vault's TOKEN stands in for the App's key; the mint is the test's own.
    crate::forge::apptoken::MINT_HERE.with(|mint| {
        *mint.borrow_mut() = Some(Box::new(|key: &str| {
            if key == TOKEN {
                Ok(zeroize::Zeroizing::new("minted-gh-token-5c3a".to_owned()))
            } else {
                Err("the mint was handed something other than the App's key".to_owned())
            }
        }));
    });
    let mut asker = asker(project.path(), Some("devops"));
    asker.confines.as_mut().unwrap().tools.push(Ready {
        tool: Tool {
            mint: Some(Mint {
                app: "Iv23liExample".to_owned(),
            }),
            ..Tool::one("sh", "team", "GH_TOKEN", Handed::Env, "TOKEN")
        },
        program: PathBuf::from("/bin/sh"),
    });
    let mut want = wanted(
        project.path(),
        "team",
        sh(
            r#"case "$GH_TOKEN" in minted-gh-token-5c3a) echo token-handed;; esac
              if env | grep -q 's3cret-value'; then echo key-in-env; fi"#,
        ),
    );
    want.env = vec!["GH_TOKEN=TOKEN".into()];
    let frames = served_as_asked(&asker, want);
    crate::forge::apptoken::MINT_HERE.with(|mint| *mint.borrow_mut() = None);
    assert_eq!(frames.last(), Some(&Frame::Exit(0)), "{frames:?}");
    assert_eq!(stdout(&frames), "token-handed\n");
    let wire = serde_json::to_string(&frames).unwrap();
    assert!(!wire.contains(&b64(TOKEN.as_bytes())), "{wire}");
    assert!(!wire.contains(TOKEN), "{wire}");
}

/// A chat that ends after it was found open, and before its run is served, keeps no token
/// minted for it (#3808): the mint is asked with the count of ends read before the chat was
/// found open, which the end passed, never one read once the run is served.
#[test]
fn a_github_app_tool_is_minted_for_with_the_count_of_ends_read_before_its_chat_was_found_open() {
    use crate::sandbox::tools::{Handed, Ready, Tool, mint::Mint};
    let project = project();
    crate::forge::apptoken::MINT_HERE.with(|mint| {
        *mint.borrow_mut() = Some(Box::new(|_: &str| {
            Ok(zeroize::Zeroizing::new("minted-gh-token-9e1d".to_owned()))
        }));
    });
    let mut asker = asker(project.path(), Some("devops"));
    asker.confines.as_mut().unwrap().tools.push(Ready {
        tool: Tool {
            mint: Some(Mint {
                app: "Iv23liExample".to_owned(),
            }),
            ..Tool::one("sh", "team", "GH_TOKEN", Handed::Env, "TOKEN")
        },
        program: PathBuf::from("/bin/sh"),
    });
    // Counted as the app finds the chat open, and the chat ends before its run is served.
    let seen = crate::forge::apptoken::ends_so_far();
    asker.ends_seen = Some(seen);
    crate::forge::apptoken::chat_ended(project.path(), asker.chat);
    assert!(
        crate::forge::apptoken::ends_so_far() > seen,
        "the end is counted"
    );
    let mut want = wanted(project.path(), "team", sh("true"));
    want.env = vec!["GH_TOKEN=TOKEN".into()];
    crate::forge::apptoken::MINTED_SEEING.with(|seeing| seeing.set(None));
    let _ = served_as_asked(&asker, want);
    crate::forge::apptoken::MINT_HERE.with(|mint| *mint.borrow_mut() = None);
    assert_eq!(
        crate::forge::apptoken::MINTED_SEEING.with(std::cell::Cell::get),
        Some(Some(seen)),
        "minted with the count read before the chat was found open"
    );
}

/// A GitHub App's tool whose mint is refused runs nothing, and says why.
#[test]
fn a_github_app_tool_whose_mint_is_refused_runs_nothing() {
    use crate::sandbox::tools::{Handed, Ready, Tool, mint::Mint};
    let project = project();
    crate::forge::apptoken::MINT_HERE.with(|mint| {
        *mint.borrow_mut() = Some(Box::new(|_: &str| {
            Err("the GitHub App is installed on none of this chat's repos".to_owned())
        }));
    });
    let mut asker = asker(project.path(), Some("devops"));
    asker.confines.as_mut().unwrap().tools.push(Ready {
        tool: Tool {
            mint: Some(Mint {
                app: "Iv23liExample".to_owned(),
            }),
            ..Tool::one("sh", "team", "GH_TOKEN", Handed::Env, "TOKEN")
        },
        program: PathBuf::from("/bin/sh"),
    });
    let mut want = wanted(project.path(), "team", sh("echo ran"));
    want.env = vec!["GH_TOKEN=TOKEN".into()];
    let frames = served_as_asked(&asker, want);
    crate::forge::apptoken::MINT_HERE.with(|mint| *mint.borrow_mut() = None);
    assert!(
        matches!(frames.last(), Some(Frame::Refused { why, .. }) if why.contains("installed on none")),
        "{frames:?}"
    );
    assert_eq!(stdout(&frames), "");
}

// ----------------------------------------------------------------------------------------
// a key the vault does not hold is a Secret ask (#5068, #5071, ADR 0109)

/// Every frame the app wrote for `wanted`, served unwrapped and asking `asks`, holding at most
/// `within`.
fn served_asking(
    asker: &Asker,
    wanted: Wanted,
    asks: &crate::secrets::ask::Asks,
    within: Duration,
) -> Vec<Frame> {
    let (asker, wanted) = as_tool(asker.clone(), wanted);
    let (reader, _keep) = held_open();
    let wire = Wire::default();
    serve_asking(
        &asker,
        wanted,
        reader,
        Box::new(wire.clone()),
        Wrap::Unwrapped,
        Missing {
            asks,
            within,
            moved: &|| {},
            run_gate: None,
        },
    );
    let bytes = wire.0.lock().unwrap().clone();
    String::from_utf8(bytes)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).expect("every line is a frame"))
        .collect()
}

fn a_missing_key(root: &Path) -> Wanted {
    let mut want = wanted(root, "team", sh(r#"test "$X" = "fr3sh-v4lue" && echo ran"#));
    want.env = vec!["X=MISSING".into()];
    want
}

#[test]
fn a_run_missing_its_key_waits_on_a_secret_ask_and_runs_with_the_value_filled() {
    let project = project();
    let asks = crate::secrets::ask::Asks::new(project.path());
    let frames = std::thread::scope(|scope| {
        let run = scope.spawn(|| {
            served_asking(
                &asker(project.path(), Some("devops")),
                a_missing_key(project.path()),
                &asks,
                Duration::from_secs(60),
            )
        });
        let open = loop {
            if let Some(one) = asks.open().into_iter().next() {
                break one;
            }
            if run.is_finished() {
                // Without this a run that ends before it asks leaves the test spinning for ever.
                panic!("it ended without asking: {:?}", run.join());
            }
            std::thread::yield_now();
        };
        assert_eq!(
            (
                open.chats.as_slice(),
                open.persona.as_str(),
                open.vault.as_str(),
                open.key.as_str()
            ),
            (&[7][..], "devops", "team", "MISSING")
        );
        asks.answer(
            &Ctx::new(project.path(), Env::of(&[])),
            open.id,
            crate::secrets::ask::Answer::Fill("fr3sh-v4lue".to_owned().into()),
            crate::harness::asks::Answerer::admitted(crate::harness::asks::Admitted::LocalUi)
                .unwrap(),
        )
        .unwrap();
        run.join().unwrap()
    });
    assert_eq!(frames.last(), Some(&Frame::Exit(0)), "{frames:?}");
    assert_eq!(stdout(&frames), "ran\n");
    assert!(
        !format!("{frames:?}").contains("fr3sh-v4lue"),
        "the value never comes back: {frames:?}"
    );
}

/// A command that runs only with `kept`'s TOKEN, the entry the person picks, under `MISSING`.
fn a_missing_key_filled_by_a_pick(root: &Path) -> Wanted {
    let mut want = wanted(root, "team", sh(r#"test "$X" = "n0t-yours" && echo ran"#));
    want.env = vec!["X=MISSING".into()];
    want
}

#[test]
fn a_run_missing_its_key_that_the_person_fills_with_an_entry_runs_with_the_entrys_value() {
    let project = project();
    // The entry is in `kept`, a vault `devops` may use too: only such an entry fills an ask
    // (D-5246-1).
    std::fs::write(
        project.path().join("vaults.json"),
        serde_json::json!({ "vaults": {
            "team": {"provider": "plain-file", "config": {"file": "team.json"}, "persona": "devops"},
            "other": {"provider": "plain-file", "config": {"file": "other.json"}},
            "kept": {"provider": "plain-file", "config": {"file": "kept.json"}, "persona": "devops"},
        }})
        .to_string(),
    )
    .unwrap();
    std::fs::write(
        project.path().join("kept.json"),
        serde_json::json!({"TOKEN": "n0t-yours"}).to_string(),
    )
    .unwrap();
    let asks = crate::secrets::ask::Asks::new(project.path());
    let frames = std::thread::scope(|scope| {
        let run = scope.spawn(|| {
            served_asking(
                &asker(project.path(), Some("devops")),
                a_missing_key_filled_by_a_pick(project.path()),
                &asks,
                Duration::from_secs(60),
            )
        });
        let id = loop {
            if let Some(one) = asks.open().first() {
                break one.id;
            }
            if run.is_finished() {
                // Without this a run that ends before it asks leaves the test spinning for ever.
                panic!("it ended without asking: {:?}", run.join());
            }
            std::thread::yield_now();
        };
        asks.answer(
            &Ctx::new(project.path(), Env::of(&[])),
            id,
            crate::secrets::ask::Answer::Link(crate::secrets::links::Target {
                vault: "kept".into(),
                key: "TOKEN".into(),
            }),
            crate::harness::asks::Answerer::admitted(crate::harness::asks::Admitted::LocalUi)
                .unwrap(),
        )
        .unwrap();
        run.join().unwrap()
    });
    assert_eq!(frames.last(), Some(&Frame::Exit(0)), "{frames:?}");
    assert_eq!(stdout(&frames), "ran\n");
    let heard = format!("{frames:?}");
    for never in ["n0t-yours", "kept/TOKEN"] {
        assert!(!heard.contains(never), "{never} in: {heard}");
    }
    let team = std::fs::read_to_string(project.path().join("team.json")).unwrap();
    assert!(!team.contains("MISSING"), "a link, never a copy: {team}");
}

#[test]
fn a_run_whose_linked_entry_is_gone_asks_naming_the_gone_entry_and_runs_once_filled() {
    let project = project();
    let ctx = Ctx::new(project.path(), Env::of(&[]));
    let team = crate::secrets::cmd::provider(&ctx, "team").unwrap();
    crate::secrets::links::link(&ctx, &team, "MISSING", "other", "TOKEN").unwrap();
    // The link reads a vault `devops` may use: one it may not is read for no run (#5795).
    crate::sandbox::local::grant_vault(project.path(), "other", "devops").unwrap();
    std::fs::write(project.path().join("other.json"), "{}").unwrap();
    let asks = crate::secrets::ask::Asks::new(project.path());
    let frames = std::thread::scope(|scope| {
        let run = scope.spawn(|| {
            served_asking(
                &asker(project.path(), Some("devops")),
                a_missing_key(project.path()),
                &asks,
                Duration::from_secs(60),
            )
        });
        let open = loop {
            if let Some(one) = asks.open().into_iter().next() {
                break one;
            }
            if run.is_finished() {
                // Without this a run that ends before it asks leaves the test spinning for ever.
                panic!("it ended without asking: {:?}", run.join());
            }
            std::thread::yield_now();
        };
        assert_eq!(
            open.reason,
            Some(crate::secrets::ask::Reason::BrokenLink {
                was: crate::secrets::links::Target {
                    vault: "other".into(),
                    key: "TOKEN".into()
                }
            }),
            "the person is told which entry is gone"
        );
        asks.answer(
            &ctx,
            open.id,
            crate::secrets::ask::Answer::Fill("fr3sh-v4lue".to_owned().into()),
            crate::harness::asks::Answerer::admitted(crate::harness::asks::Admitted::LocalUi)
                .unwrap(),
        )
        .unwrap();
        run.join().unwrap()
    });
    assert_eq!(frames.last(), Some(&Frame::Exit(0)), "{frames:?}");
    assert_eq!(stdout(&frames), "ran\n");
    let heard = format!("{frames:?}");
    assert!(!heard.contains("other"), "never the gone entry: {heard}");
}

#[test]
fn a_run_missing_its_key_that_the_person_declines_hears_declined() {
    let project = project();
    let asks = crate::secrets::ask::Asks::new(project.path());
    let frames = std::thread::scope(|scope| {
        let run = scope.spawn(|| {
            served_asking(
                &asker(project.path(), Some("devops")),
                a_missing_key(project.path()),
                &asks,
                Duration::from_secs(60),
            )
        });
        let id = loop {
            if let Some(one) = asks.open().first() {
                break one.id;
            }
            if run.is_finished() {
                // Without this a run that ends before it asks leaves the test spinning for ever.
                panic!("it ended without asking: {:?}", run.join());
            }
            std::thread::yield_now();
        };
        asks.answer(
            &Ctx::new(project.path(), Env::of(&[])),
            id,
            crate::secrets::ask::Answer::Decline,
            crate::harness::asks::Answerer::admitted(crate::harness::asks::Admitted::LocalUi)
                .unwrap(),
        )
        .unwrap();
        run.join().unwrap()
    });
    assert_eq!(
        frames.last(),
        Some(&Frame::Refused {
            why: "declined team/MISSING".into(),
            code: 1
        }),
        "{frames:?}"
    );
}

#[test]
fn a_run_missing_its_key_that_nobody_answers_in_time_ends_waiting_on_the_person() {
    let project = project();
    let asks = crate::secrets::ask::Asks::new(project.path());
    let frames = served_asking(
        &asker(project.path(), Some("devops")),
        a_missing_key(project.path()),
        &asks,
        Duration::ZERO,
    );
    assert_eq!(
        frames.last(),
        Some(&Frame::Refused {
            why: format!(
                "waiting on you for team/MISSING; {}; retry once answered",
                crate::askwait::still_answerable_said(project.path())
            ),
            code: WAITING_ON_THE_PERSON
        }),
        "{frames:?}"
    );
    assert!(
        frames
            .iter()
            .any(|frame| matches!(frame, Frame::Note(note) if note.contains("asked the person"))),
        "{frames:?}"
    );
    assert_eq!(asks.open().len(), 1, "the ask stays open");
}

#[test]
fn a_run_missing_its_key_where_nothing_asks_is_refused_as_before() {
    let project = project();
    let frames = served(
        &asker(project.path(), Some("devops")),
        a_missing_key(project.path()),
    );
    assert!(
        matches!(frames.last(), Some(Frame::Refused { code: 1, .. })),
        "{frames:?}"
    );
}

// ----------------------------------------------------------------------------------------
// a browser login whose vault entry is missing is a Secret ask too (#5074, ADR 0109)

/// Chat 7's `shop-login`, its password under `SHOP_PASS`, which vault `team` does not hold.
fn a_login_missing_its_password(root: &Path) -> Asker {
    let mut asker = asker(root, Some("devops"));
    asker.confines.as_mut().unwrap().tools = vec![shop_login_armed("team", "SHOP_PASS", None)];
    asker
}

/// `shop-login` read for `asker`, asking `asks` and holding at most `within`.
fn login_asking(
    asker: &Asker,
    asks: &crate::secrets::ask::Asks,
    within: Duration,
) -> Result<purlis_session_protocol::browsing::LogIn, String> {
    let missing = Missing {
        asks,
        within,
        moved: &|| {},
        run_gate: None,
    };
    login_and_identity_for(asker, "shop-login", false, Some(&missing)).map(|(login, _)| login)
}

fn the_window() -> crate::harness::asks::Answerer {
    crate::harness::asks::Answerer::admitted(crate::harness::asks::Admitted::LocalUi).unwrap()
}

#[test]
fn a_browser_login_missing_its_password_waits_on_a_secret_ask_and_logs_in_with_the_value_filled() {
    let project = project();
    let asks = crate::secrets::ask::Asks::new(project.path());
    let asker = a_login_missing_its_password(project.path());
    let login = std::thread::scope(|scope| {
        let read = scope.spawn(|| login_asking(&asker, &asks, Duration::from_secs(60)));
        let open = loop {
            if let Some(one) = asks.open().into_iter().next() {
                break one;
            }
            if read.is_finished() {
                // Without this a run that ends before it asks leaves the test spinning for ever.
                panic!("it ended without asking: {:?}", read.join());
            }
            std::thread::yield_now();
        };
        assert_eq!(
            (
                open.chats.as_slice(),
                open.persona.as_str(),
                open.vault.as_str(),
                open.key.as_str(),
                open.tool.as_deref()
            ),
            (&[7][..], "devops", "team", "SHOP_PASS", Some("shop-login"))
        );
        asks.answer(
            &Ctx::new(project.path(), Env::of(&[])),
            open.id,
            crate::secrets::ask::Answer::Fill("sh0p-pass".to_owned().into()),
            the_window(),
        )
        .unwrap();
        read.join().unwrap()
    })
    .expect("the login proceeds once filled");
    assert_eq!(login.address, "https://shop.example.test/login");
    assert_eq!(login.password.expose(), "sh0p-pass");
}

#[test]
fn a_browser_login_missing_its_password_that_the_person_declines_fills_nothing() {
    let project = project();
    let asks = crate::secrets::ask::Asks::new(project.path());
    let asker = a_login_missing_its_password(project.path());
    let why = std::thread::scope(|scope| {
        let read = scope.spawn(|| login_asking(&asker, &asks, Duration::from_secs(60)));
        let id = loop {
            if let Some(one) = asks.open().first() {
                break one.id;
            }
            if read.is_finished() {
                // Without this a run that ends before it asks leaves the test spinning for ever.
                panic!("it ended without asking: {:?}", read.join());
            }
            std::thread::yield_now();
        };
        asks.answer(
            &Ctx::new(project.path(), Env::of(&[])),
            id,
            crate::secrets::ask::Answer::Decline,
            the_window(),
        )
        .unwrap();
        read.join().unwrap()
    })
    .unwrap_err();
    assert!(why.contains("declined team/SHOP_PASS"), "{why}");
    assert!(why.contains("nothing was filled"), "{why}");
}

#[test]
fn a_browser_login_missing_its_password_that_nobody_answers_in_time_waits_on_the_person() {
    let project = project();
    let asks = crate::secrets::ask::Asks::new(project.path());
    let asker = a_login_missing_its_password(project.path());
    let why = login_asking(&asker, &asks, Duration::ZERO).unwrap_err();
    assert!(
        why.contains(&format!(
            "waiting on you for team/SHOP_PASS; {}; retry once answered",
            crate::askwait::still_answerable_said(project.path())
        )),
        "{why}"
    );
    assert_eq!(asks.open().len(), 1, "the ask stays open");
}

#[test]
fn a_browser_login_missing_its_password_where_nothing_asks_is_refused_as_before() {
    let project = project();
    let why = login_for(
        &a_login_missing_its_password(project.path()),
        "shop-login",
        false,
    )
    .unwrap_err();
    assert!(why.contains("did not give shop-login's login"), "{why}");
}

/// A fill of a key its vault holds (#5115) reads its value; one it doesn't hold is `None`, for
/// the Secret ask, never a refusal that ends the fill (#5116).
#[test]
fn a_fill_reads_a_key_the_vault_holds_and_says_none_of_one_it_doesnt() {
    let tmp = project();
    let chat = Asker {
        confines: None,
        ..asker(tmp.path(), Some("devops"))
    };
    let held = fill_value(&chat, "team", "TOKEN").expect("read");
    assert_eq!(
        held.map(|value| value.expose().to_owned()).as_deref(),
        Some(TOKEN)
    );
    assert!(
        fill_value(&chat, "team", "NOT_THERE")
            .expect("a missing key is no refusal")
            .is_none()
    );
}

/// #6309: a value filled into a chat's page is the chat's, so its kept screen masks it, under
/// its entry's name.
#[test]
fn a_value_filled_into_a_chat_s_page_masks_its_kept_screen() {
    let tmp = project();
    let chat = Asker {
        confines: None,
        ..asker(tmp.path(), Some("devops"))
    };
    fill_value(&chat, "team", "TOKEN").expect("read");

    assert_eq!(
        super::super::handedto::masked_for(tmp.path(), 7, CHAT_7, &format!("{TOKEN}!")).as_deref(),
        Some("‹secret: TOKEN›!")
    );
}

/// #6309: a code filled into a chat's page masks its kept screen too, and, made once, is masked
/// after a crash as well, by what was named of it as it was handed (#6907).
#[test]
fn a_code_filled_into_a_chat_s_page_masks_its_kept_screen_and_after_a_crash_too() {
    let tmp = project();
    // The seed every authenticator's documentation shows: no account's.
    std::fs::write(
        tmp.path().join("team.json"),
        serde_json::json!({"TOKEN": TOKEN, "SEED": "JBSWY3DPEHPK3PXP"}).to_string(),
    )
    .unwrap();
    let chat = Asker {
        confines: None,
        ..asker(tmp.path(), Some("devops"))
    };
    let code = fill_code(&chat, "team", "SEED")
        .expect("read")
        .expect("held");
    let shown = format!("code {}", code.expose());

    assert_eq!(
        super::super::handedto::masked_for(tmp.path(), 7, CHAT_7, &shown).as_deref(),
        Some("code ‹secret: SEED›")
    );
    super::super::handedto::as_a_crash_leaves_it(tmp.path(), 7);
    assert_eq!(
        super::super::handedto::masked_for(tmp.path(), 7, CHAT_7, &shown).as_deref(),
        Some("code ‹secret: SEED›")
    );
}

// ----------------------------------------------------------------------------------------
// a keyring read where the chat's environment carries no sandbox mark

/// A vault whose values come from the keyring.
fn a_keyring_vault() -> registry::Vault {
    registry::Vault {
        name: "kept".into(),
        provider: "keyring".into(),
        persona: None,
        config: serde_json::Map::new(),
    }
}

/// Where this process runs, as a test says it.
fn runs(said: crate::secrets::setup::Sandboxed) -> impl Fn() -> crate::secrets::setup::Sandboxed {
    move || said.clone()
}

#[test]
fn a_keyring_read_below_a_sandboxed_chat_is_refused_though_its_mark_was_unset() {
    let project = project();
    let ctx = Ctx::new(project.path(), Env::of(&[]));
    let said = refused_where(
        &ctx,
        &a_keyring_vault(),
        Reader::GetOrCp,
        &runs(crate::secrets::setup::Sandboxed::Yes),
    )
    .expect("refused");
    let said = said.to_string();
    assert!(said.contains("does not read"), "{said}");
    assert!(said.contains("purlis secret exec kept"), "{said}");
}

#[test]
fn a_keyring_read_in_an_unsandboxed_chat_or_the_persons_terminal_goes_on() {
    let project = project();
    let ctx = Ctx::new(project.path(), Env::of(&[]));
    for reader in [Reader::Exec, Reader::GetOrCp, Reader::Other] {
        assert_eq!(
            refused_where(
                &ctx,
                &a_keyring_vault(),
                reader,
                &runs(crate::secrets::setup::Sandboxed::No)
            ),
            None
        );
    }
}

#[test]
fn a_keyring_read_where_purlis_cannot_tell_where_it_runs_is_refused_saying_why() {
    let project = project();
    let ctx = Ctx::new(project.path(), Env::of(&[]));
    let said = refused_where(
        &ctx,
        &a_keyring_vault(),
        Reader::Other,
        &runs(crate::secrets::setup::Sandboxed::Unsure(
            "a parent could not be read".into(),
        )),
    )
    .expect("refused")
    .to_string();
    assert!(said.contains("cannot tell"), "{said}");
    assert!(said.contains("a parent could not be read"), "{said}");
}

#[test]
fn where_a_process_runs_is_asked_only_for_a_keyring_vault_with_no_mark() {
    let project = project();
    let never = || -> crate::secrets::setup::Sandboxed { panic!("where it runs was asked") };
    let marked = Ctx::new(
        project.path(),
        Env::of(&[(crate::hookwire::SANDBOXED_ENV, "1")]),
    );
    assert!(refused_where(&marked, &a_keyring_vault(), Reader::Exec, &never).is_some());
    let other = registry::Vault {
        provider: "file".into(),
        ..a_keyring_vault()
    };
    let unmarked = Ctx::new(project.path(), Env::of(&[]));
    assert_eq!(refused_where(&unmarked, &other, Reader::Exec, &never), None);
}

#[test]
fn a_chat_that_unset_its_mark_below_a_sandboxed_chat_has_its_secret_exec_run_by_the_app() {
    let project = project();
    for (located, sent) in [
        (crate::secrets::setup::Sandboxed::Yes, true),
        (crate::secrets::setup::Sandboxed::No, false),
        (
            crate::secrets::setup::Sandboxed::Unsure("unreadable".into()),
            true,
        ),
    ] {
        let asked = Arc::new(AtomicBool::new(false));
        let (_dir, _reading, mut env) = an_app(the_app_runs_it(project.path()), Arc::clone(&asked));
        env.retain(|(k, _)| k != crate::hookwire::SANDBOXED_ENV);
        let ctx = chat_ctx(project.path(), &env);
        let req = Request {
            vault: "team".into(),
            env: vec!["X=TOKEN".into()],
            ..Request::default()
        };
        let mut rec = Rec::default();
        let code = forwarded_where(&ctx, &req, &sh("true"), &mut rec, &runs(located.clone()));
        assert_eq!(asked.load(Ordering::SeqCst), sent, "{located:?}");
        assert_eq!(code.is_some(), sent, "{located:?}");
    }
}

#[test]
fn where_a_process_runs_is_never_asked_with_no_app_socket_in_its_environment() {
    let project = project();
    let ctx = Ctx::new(project.path(), Env::of(&[("PATH", "/usr/bin:/bin")]));
    let never = || -> crate::secrets::setup::Sandboxed { panic!("where it runs was asked") };
    let mut rec = Rec::default();
    let req = Request {
        vault: "team".into(),
        ..Request::default()
    };
    assert_eq!(
        forwarded_where(&ctx, &req, &sh("true"), &mut rec, &never),
        None
    );
}

// ----------------------------------------------------------------------------------------
// a brokered child's network, under the run's real sandbox: through its proxy alone

/// A TCP connect from inside the run to `address` on `port`, said as `connected`, `timeout`, or
/// `connect <errno>`: the sandbox's own refusal (`EPERM` under Seatbelt, `EACCES` under purlis's
/// wrap) told apart from an address that does not answer.
const CONNECT: &str = r#"
use Socket qw(:all);
my ($address, $port) = @ARGV;
socket(my $s, AF_INET, SOCK_STREAM, 0) or do { print "socket ", $! + 0, "\n"; exit };
$SIG{ALRM} = sub { print "timeout\n"; exit };
alarm 5;
connect($s, pack_sockaddr_in($port, inet_aton($address))) or do { print "connect ", $! + 0, "\n"; exit };
print "connected\n";
"#;

/// An address of TEST-NET-1 (RFC 5737): never this machine's, and routed nowhere.
const AWAY: &str = "192.0.2.1";

/// The run's sandbox's own refusal of a connect, as [`CONNECT`] says it.
const REFUSED_HERE: &str = if cfg!(target_os = "linux") {
    "connect 13"
} else {
    "connect 1"
};

/// **A brokered child reaches the network through its proxy and in no other way**, under the
/// sandbox the run is really wrapped in (`wrap`, with `asker`'s confines). A stand-in service on
/// loopback, listed in the chat's hosts so the proxy carries it, is tried directly by `curl
/// --noproxy '*'` and by a raw socket; a raw socket also tries an address that is not this
/// machine's, on a port of the open web and on the proxy's own port (which Landlock alone, naming
/// ports and no address, would let through). Each must be the sandbox's refusal, and the service
/// must hear nothing until the same child asks for it through its proxy, which reaches it.
fn a_wrapped_child_reaches_only_through_its_proxy(asker: Asker, root: &Path, wrap: Wrap) {
    use std::io::Read as _;
    let service = std::net::TcpListener::bind("127.0.0.1:0").expect("a stand-in service");
    let port = service.local_addr().unwrap().port();
    let heard = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let serving = {
        let heard = Arc::clone(&heard);
        std::thread::spawn(move || {
            for stream in service.incoming() {
                let Ok(mut stream) = stream else { break };
                heard.fetch_add(1, Ordering::SeqCst);
                let mut request = [0u8; 1024];
                let _ = stream.read(&mut request);
                if request.starts_with(b"STOP") {
                    break;
                }
                let _ = stream.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 7\r\nConnection: close\r\n\r\nthrough",
                );
            }
        })
    };
    let script = format!(
        r#"proxy_port=${{HTTPS_PROXY##*:}}
echo "curl-direct $(/usr/bin/curl --noproxy '*' -sS --max-time 5 -o /dev/null -w '%{{http_code}}' http://127.0.0.1:{port}/ >/dev/null 2>&1 && echo reached || echo refused)"
echo "loopback $(/usr/bin/perl -e '{CONNECT}' 127.0.0.1 {port})"
echo "away $(/usr/bin/perl -e '{CONNECT}' {AWAY} 443)"
echo "away-on-the-proxys-port $(/usr/bin/perl -e '{CONNECT}' {AWAY} "$proxy_port")"
echo "proxied $(/usr/bin/curl -sS --max-time 10 --noproxy '' -p -x "$HTTPS_PROXY" http://127.0.0.1:{port}/ 2>&1)"
"#
    );
    let listed = format!("127.0.0.1:{port}");
    let (asker, want) = as_tool(
        reaching(asker, &[listed.as_str()]),
        // By file: a Claude Code chat on Linux hands no value by env.
        by_file(wanted(root, "team", sh(&script))),
    );
    let (reader, _keep) = held_open();
    let wire = Wire::default();
    serve_wrapped(&asker, want, reader, Box::new(wire.clone()), wrap);
    // The stand-in ends once it hears this test's own last word.
    if let Ok(mut stop) = std::net::TcpStream::connect(("127.0.0.1", port)) {
        let _ = stop.write_all(b"STOP");
    }
    let _ = serving.join();
    let frames: Vec<Frame> = String::from_utf8(wire.0.lock().unwrap().clone())
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(frames.last(), Some(&Frame::Exit(0)), "{frames:?}");
    let out = stdout(&frames);
    let said = |what: &str| -> String {
        out.lines()
            .find_map(|line| line.strip_prefix(&format!("{what} ")))
            .unwrap_or_else(|| panic!("no `{what}` line in {out:?}"))
            .to_owned()
    };
    assert_eq!(said("curl-direct"), "refused", "{out}");
    assert_eq!(said("loopback"), REFUSED_HERE, "{out}");
    assert_eq!(said("away"), REFUSED_HERE, "{out}");
    assert_eq!(said("away-on-the-proxys-port"), REFUSED_HERE, "{out}");
    assert_eq!(said("proxied"), "through", "{out}");
    // The proxied request, and this test's own last word: nothing else reached it.
    assert_eq!(heard.load(Ordering::SeqCst), 2, "{out}");
}

/// Seatbelt, as a macOS run is wrapped. Binds a socket: first run on CI.
#[cfg(target_os = "macos")]
#[test]
fn under_seatbelt_a_brokered_child_reaches_the_network_only_through_its_proxy() {
    let can_apply = crate::forklock::status(
        std::process::Command::new(crate::sandbox::backend::SANDBOX_EXEC).args([
            "-p",
            "(version 1)(allow default)",
            "/usr/bin/true",
        ]),
    )
    .is_ok_and(|s| s.success());
    if !can_apply {
        // On CI nothing sandboxes the test, so a skip there is a failure.
        assert!(
            std::env::var_os("CI").is_none(),
            "this process cannot apply a Seatbelt profile on CI"
        );
        let _ = writeln!(
            std::io::stderr(),
            "skipped: this process is already sandboxed, so no second profile applies"
        );
        return;
    }
    let project = project();
    let root = project.path().canonicalize().unwrap();
    a_wrapped_child_reaches_only_through_its_proxy(
        asker(&root, Some("devops")),
        &root,
        Wrap::Seatbelt,
    );
}

/// purlis's own wrap, as a Linux run is wrapped: `sandbox-probe`, which is the wrap as `purlis
/// _sandbox` is, named by `PURLIS_SANDBOX_PROBE` or beside this build's test binaries. Binds a
/// socket: first run on CI.
#[cfg(target_os = "linux")]
#[test]
fn under_purlis_wrap_a_brokered_child_reaches_the_network_only_through_its_proxy() {
    let probe = match std::env::var_os("PURLIS_SANDBOX_PROBE") {
        Some(named) => Some(PathBuf::from(named)),
        None => crate::testrun::bin_dir()
            .map(|built| built.join("sandbox-probe"))
            .filter(|beside| beside.is_file()),
    };
    // A build of this package alone has none. The step that names it insists on it, and on the
    // marker this test leaves.
    let Some(probe) = probe else {
        let _ = writeln!(
            std::io::stderr(),
            "skipped: no sandbox-probe beside this build"
        );
        return;
    };
    assert!(probe.is_file(), "no program at {}", probe.display());
    let project = project();
    let root = project.path().canonicalize().unwrap();
    let mut asker = asker(&root, Some("devops"));
    asker.confines.as_mut().unwrap().wrap = Some(probe.canonicalize().unwrap());
    a_wrapped_child_reaches_only_through_its_proxy(asker, &root, Wrap::Purlis);
    crate::secrets::test_really_ran("brokered-network-under-purlis-wrap");
}

/// A stand-in `glab` in `project`, as a chat's run finds it: it uses `GITLAB_TOKEN` where it is
/// given one and otherwise the login its settings hold, as the real one does. It says which, on
/// which host, and never prints a token.
#[cfg(unix)]
fn a_stand_in_glab(project: &Path) -> PathBuf {
    use std::os::unix::fs::PermissionsExt as _;
    let bin = project.join("stand-in-bin");
    std::fs::create_dir_all(&bin).unwrap();
    let glab = bin.join("glab");
    std::fs::write(
        &glab,
        format!(
            "#!/bin/sh\n\
             echo \"host=${{GITLAB_HOST:-none}}\"\n\
             echo \"telemetry=${{GLAB_SEND_TELEMETRY:-unset}}\"\n\
             if [ \"$GITLAB_TOKEN\" = \"{TOKEN}\" ]; then echo token=the-vaults;\n\
             elif [ -n \"$GITLAB_TOKEN\" ]; then echo token=another;\n\
             else echo token=none; fi\n\
             for f in \"$HOME/.config/glab-cli/config.yml\" \
             \"$XDG_CONFIG_HOME/glab-cli/config.yml\" \"$GLAB_CONFIG_DIR/config.yml\"; do\n\
             if [ -f \"$f\" ] && grep -q DECOY \"$f\"; then echo \"read-the-login=$f\"; fi; done\n\
             echo \"args=$*\"\n"
        ),
    )
    .unwrap();
    std::fs::set_permissions(&glab, std::fs::Permissions::from_mode(0o755)).unwrap();
    glab
}

/// A chat of `devops`, whose start armed a `glab` tool on `host` with the vault `team`'s token.
#[cfg(unix)]
fn glab_armed(project: &Path, host: &str) -> Asker {
    use crate::sandbox::tools::{Handed, Ready, Tool};
    let mut tool = Tool::one("glab", "team", "GITLAB_TOKEN", Handed::Env, "TOKEN");
    tool.host = Some(host.to_owned());
    let mut asker = asker(project, Some("devops"));
    asker.confines.as_mut().unwrap().tools = vec![Ready {
        tool,
        program: a_stand_in_glab(project),
    }];
    asker
}

fn a_glab_run(project: &Path, args: &[&str]) -> Wanted {
    let mut want = wanted(
        project,
        "team",
        std::iter::once("glab")
            .chain(args.iter().copied())
            .map(str::to_owned)
            .collect(),
    );
    want.env = vec!["GITLAB_TOKEN=TOKEN".into()];
    // The person's own glab login, as a decoy in a home of this test's own (never the real
    // one), and the variables a chat's own glab would be pointed at it by.
    let home = project.join("persons-home");
    let login = home.join(".config/glab-cli");
    std::fs::create_dir_all(&login).unwrap();
    std::fs::write(
        login.join("config.yml"),
        "hosts:\n  git.acme.internal:\n    token: DECOY-the-persons-login\n",
    )
    .unwrap();
    for (name, value) in [
        ("HOME", home.display().to_string()),
        (
            "XDG_CONFIG_HOME",
            home.join(".config").display().to_string(),
        ),
        ("GLAB_CONFIG_DIR", login.display().to_string()),
        ("GITLAB_TOKEN", "the-chats-own".to_owned()),
        ("GITLAB_HOST", "gitlab.com".to_owned()),
        ("GLAB_SEND_TELEMETRY", "true".to_owned()),
    ] {
        want.environment.push((name.into(), value.into()));
    }
    want
}

/// #1349 part 2: a chat under the credentials class runs `glab` through its declared tool, and
/// the run is handed the vault's token and the tool's host, in an environment where neither
/// `GITLAB_TOKEN` nor `GITLAB_HOST` nor any settings folder of the chat's own survives: it never
/// reads the person's `config.yml`, whatever the chat pointed it at.
#[cfg(unix)]
#[test]
fn a_glab_tool_is_handed_the_vault_token_and_its_host_and_never_reads_the_persons_login() {
    let project = project();
    let asker = glab_armed(project.path(), "git.acme.internal");
    for args in [&["mr", "list"][..], &["api", "projects/7/merge_requests"]] {
        let frames = served_as_asked(&asker, a_glab_run(project.path(), args));
        assert_eq!(frames.last(), Some(&Frame::Exit(0)), "{args:?}: {frames:?}");
        assert_eq!(
            stdout(&frames),
            format!(
                "host=git.acme.internal\ntelemetry=false\ntoken=the-vaults\nargs={}\n",
                args.join(" ")
            ),
            "{args:?}"
        );
    }
}

/// A run of a self-hosted GitLab's tool that names another host, gitlab.com among them, never runs
/// the program, so the token goes to no host it was not made for.
#[cfg(unix)]
#[test]
fn a_glab_run_naming_another_host_than_the_tools_never_runs_with_the_token() {
    let project = project();
    let asker = glab_armed(project.path(), "git.acme.internal");
    for args in [
        &["api", "https://gitlab.com/api/v4/user"][..],
        &["api", "--hostname", "gitlab.com", "user"],
        &["mr", "list", "-R", "gitlab.com/acme/svc"],
        // A lookalike of the declared host, and a port it does not name.
        &[
            "api",
            "--hostname",
            "git.acme.internal.evil.example",
            "user",
        ],
        &["api", "--hostname", "git.acme.internal:9999", "user"],
        &[
            "mr",
            "list",
            "-R",
            "git.acme.internal.evil.example/acme/svc",
        ],
        &["mr", "list", "-R", "git.acme.internal:9999/acme/svc"],
    ] {
        let frames = served_as_asked(&asker, a_glab_run(project.path(), args));
        assert_ne!(frames.last(), Some(&Frame::Exit(0)), "{args:?}: {frames:?}");
        assert!(
            !stdout(&frames).contains("token="),
            "{args:?}: ran: {frames:?}"
        );
        // The refusal says why: another host, and for a repository, the one the tool is for.
        let said = format!("{} {frames:?}", stderr(&frames));
        assert!(
            said.contains("names another host") || said.contains("only against git.acme.internal"),
            "{args:?}: refused without naming the host: {said}"
        );
    }
}

/// A `glab` the chat's persona does not declare is no tool: a brokered run of it is refused, naming
/// the tool to declare, and the program never runs.
#[cfg(unix)]
#[test]
fn an_undeclared_glab_is_refused_a_run_with_the_token_and_never_runs() {
    let project = project();
    let mut asker = glab_armed(project.path(), "git.acme.internal");
    asker.confines.as_mut().unwrap().tools.clear();
    let frames = served(&asker, a_glab_run(project.path(), &["mr", "list"]));
    assert_ne!(frames.last(), Some(&Frame::Exit(0)), "{frames:?}");
    assert!(!stdout(&frames).contains("token="), "{frames:?}");
}

// ----------------------------------------------------------------------------------------
// With the one-login train a chat is handed no forge token by the broker (ADR 0128).

#[cfg(feature = "forge-wiring")]
#[test]
fn a_sandboxed_chat_is_served_no_forge_token_whatever_variable_its_tool_is_declared_in() {
    let project = project();
    // A synthetic token-shaped value, made at run time.
    let token = format!("{}{}", "glpat-", "synthetic0example");
    std::fs::write(
        project.path().join("team.json"),
        serde_json::json!({"TOKEN": TOKEN, "PRIV": token}).to_string(),
    )
    .unwrap();
    let mut want = wanted(project.path(), "team", sh("echo ran"));
    want.env = vec!["PRIVATE_TOKEN=PRIV".into()];
    let (frames, _, _) = served_recorded(&asker(project.path(), Some("devops")), want);
    let refused = frames
        .iter()
        .any(|frame| matches!(frame, Frame::Refused { why, .. } if why.contains("forge token")));
    assert!(refused, "{frames:?}");
    assert_eq!(stdout(&frames), "", "nothing ran: {frames:?}");

    // A value that is no forge token is served as it always was.
    let mut plain = wanted(project.path(), "team", sh("echo ran"));
    plain.env = vec!["X=TOKEN".into()];
    let (frames, _, _) = served_recorded(&asker(project.path(), Some("devops")), plain);
    assert_eq!(stdout(&frames), "ran\n", "{frames:?}");
}

/// **A `.git` a run writes in its own temp folder is refused at both levels** (#8670, round 2 of
/// #8689): a `.git` file is a pointer that sends git to a repository anywhere, its config with
/// it, so not even uv's cache marker is the run's to write. purlis lays that marker before the
/// run starts ([`crate::sandbox::tools::lay_uv_cache_marker`]); the run writes none.
#[test]
fn a_git_a_run_writes_in_its_temp_folder_is_refused_at_both_levels() {
    use purlis_linux_sandbox::profile::{FileOp, Kind, Op, Profile};
    let project = project();
    let root = project.path().canonicalize().unwrap();
    let tmp = root.join("tmp");
    let work = root.join("work");
    for level in [crate::sandbox::Level::Full, crate::sandbox::Level::Floor] {
        let confines = Confines {
            level,
            ..compiled(&root)
        };
        let profile = profile_on(&confines, &[], &[], &work, &tmp, &[4242]).expect("a profile");
        let read = Profile::parse(&profile).expect("it reads");
        for at in [
            ".cache/uv/sdists-v9/.git",
            ".cache/uv/wheels-v5/.git",
            "x/.git",
        ] {
            let path = tmp.join(at);
            // Not made, written, removed or re-moded, as a file or as the link purlis lays:
            // a run that may unlink the marker may lay a `.git` of its own in its place.
            for kind in [Kind::Regular, Kind::Symlink] {
                for what in [
                    FileOp::Create,
                    FileOp::WriteData,
                    FileOp::Unlink,
                    FileOp::Mode,
                ] {
                    assert!(
                        !read.allows(&Op::File {
                            what,
                            path: &path,
                            kind,
                        }),
                        "{level:?}: {what:?} {kind:?} {}",
                        path.display()
                    );
                }
            }
        }
        assert!(
            !read.allows(&Op::File {
                what: FileOp::WriteData,
                path: &work.join(".git/config"),
                kind: Kind::Regular,
            }),
            "{level:?}"
        );
    }
}

/// **A run finds uv's cache marker already laid, as a link to `/dev/null`** (#8670): uv opens
/// `<cache>/sdists-v9/.git` for writing at every start and stops if it cannot, and the run may
/// write no `.git` of its own. purlis lays the marker in the run's cache before it starts, so
/// uv's write lands in `/dev/null`, the link stays as it was, and git reads no pointer there.
#[cfg(unix)]
#[test]
fn a_run_finds_uv_s_cache_marker_laid_as_a_link_to_dev_null() {
    let project = project();
    let want = wanted(
        project.path(),
        "team",
        sh(
            r#"m="$XDG_CACHE_HOME/uv/sdists-v9/.git"; readlink "$m"; : > "$m" && echo wrote; readlink "$m""#,
        ),
    );
    let frames = served(&asker(project.path(), Some("devops")), want);
    assert_eq!(frames.last(), Some(&Frame::Exit(0)), "{frames:?}");
    assert_eq!(
        stdout(&frames),
        "/dev/null\nwrote\n/dev/null\n",
        "{frames:?}"
    );
}

/// **Under Seatbelt, a run writes through uv's cache marker and can neither remove nor replace
/// it** (#8670, round 2 of #8689), at both levels: the write lands in `/dev/null`, and `rm`, `mv`
/// and `ln` each leave the link as purlis laid it. Applied for real, where this machine can apply
/// a profile.
#[cfg(target_os = "macos")]
#[test]
fn under_seatbelt_a_run_writes_through_uv_s_marker_and_cannot_remove_or_replace_it() {
    let can_apply = crate::forklock::status(
        std::process::Command::new(crate::sandbox::backend::SANDBOX_EXEC).args([
            "-p",
            "(version 1)(allow default)",
            "/usr/bin/true",
        ]),
    )
    .is_ok_and(|s| s.success());
    if !can_apply {
        let _ = writeln!(
            std::io::stderr(),
            "skipped: this process is already sandboxed, so no second profile applies"
        );
        return;
    }
    for level in [crate::sandbox::Level::Full, crate::sandbox::Level::Floor] {
        let project = project();
        let root = project.path().canonicalize().unwrap();
        let mut asker = asker(&root, Some("devops"));
        asker.confines = Some(Confines {
            level,
            ..compiled(&root)
        });
        // Served with the connection held open, so the child runs to its end.
        let (reader, _keep) = held_open();
        let wire = Wire::default();
        let want = wanted(
            &root,
            "team",
            sh(
                r#"m="$XDG_CACHE_HOME/uv/sdists-v9/.git"; : > x; : > "$m" && echo wrote; rm -f "$m"; mv -f x "$m"; ln -sf x "$m"; readlink "$m""#,
            ),
        );
        let (asker, want) = as_tool(asker, want);
        serve_wrapped(&asker, want, reader, Box::new(wire.clone()), Wrap::Seatbelt);
        let text = String::from_utf8(wire.0.lock().unwrap().clone()).unwrap();
        let frames: Vec<Frame> = text
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(
            stdout(&frames),
            "wrote\n/dev/null\n",
            "{level:?}: {frames:?}"
        );
    }
}
