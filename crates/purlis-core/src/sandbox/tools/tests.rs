// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A persona's tools (#1407): what is read, what is refused, where the real program may come
//! from, and the shim that runs it through `purlis secret exec`.

use std::path::{Path, PathBuf};

use super::super::policy::Locks;
use super::{
    FIRST_ON_PATH, Handed, Ready, Tool, caution, first_on_path, general_purpose, guard_forges,
    keyed, loads_code, refused_name, refused_program, resolve_beside, shim, without_guard,
};

const HERE: &str = "sandbox.personas.devops";
const FILE: &str = "charter.toml";

fn read(text: &str) -> (Vec<Tool>, Vec<String>) {
    let value: toml::Value = toml::from_str(text).expect("TOML");
    let (tools, refused) = keyed(
        value.get("tools"),
        HERE,
        FILE,
        &["sandbox", "personas", "devops"],
    );
    (tools, refused.into_iter().map(|one| one.why).collect())
}

fn kubectl() -> Tool {
    Tool::one(
        "kubectl",
        "devops",
        "KUBECONFIG",
        Handed::File,
        "kubeconfig",
    )
}

#[test]
fn a_tool_is_read_with_its_vault_key_and_how_its_value_is_handed() {
    let (tools, refused) = read(
        r#"tools = { kubectl = { vault = "devops", as = "KUBECONFIG file", key = "kubeconfig" },
                     psql = { vault = "devops", as = "PGPASSWORD env", key = "db/password" } }"#,
    );
    assert_eq!(refused, Vec::<String>::new());
    assert_eq!(
        tools,
        [
            kubectl(),
            Tool::one("psql", "devops", "PGPASSWORD", Handed::Env, "db/password"),
        ]
    );
}

#[test]
fn shells_interpreters_env_sudo_xargs_and_purlis_itself_are_never_tools() {
    for name in [
        "sh",
        "bash",
        "zsh",
        "fish",
        "env",
        "sudo",
        "xargs",
        "python3",
        "python3.12",
        "node",
        "perl",
        "ruby",
        "osascript",
        "purlis",
        "charter",
        "Bash",
    ] {
        assert!(refused_name(name).is_some(), "{name}");
        let (tools, refused) = read(&format!(
            "tools = {{ {name:?} = {{ vault = \"devops\", as = \"X file\", key = \"k\" }} }}"
        ));
        assert_eq!(tools, Vec::<Tool>::new(), "{name}");
        assert_eq!(refused.len(), 1, "{name}: {refused:?}");
        assert!(refused[0].contains("runs nothing"), "{}", refused[0]);
    }
    for name in ["kubectl", "psql", "gcloud", "helm", "aws"] {
        assert_eq!(refused_name(name), None, "{name}");
    }
}

#[test]
fn a_name_that_is_a_path_or_not_a_plain_word_is_refused() {
    for name in ["/usr/bin/kubectl", "../kubectl", "-x", ".hidden", "a b", ""] {
        assert!(refused_name(name).is_some(), "{name:?}");
    }
}

#[test]
fn a_tool_with_any_fault_is_left_out_whole_with_a_sentence_and_its_key() {
    for (text, says) in [
        (
            r#"tools = { kubectl = { as = "KUBECONFIG file", key = "k" } }"#,
            "no vault",
        ),
        (
            r#"tools = { kubectl = { vault = "devops", key = "k" } }"#,
            "as what",
        ),
        (
            r#"tools = { kubectl = { vault = "devops", as = "KUBECONFIG", key = "k" } }"#,
            "neither",
        ),
        (
            r#"tools = { kubectl = { vault = "devops", as = "KUBECONFIG file" } }"#,
            "no key",
        ),
        (
            r#"tools = { kubectl = { vault = "devops", as = "PATH file", key = "k" } }"#,
            "PATH",
        ),
        (
            r#"tools = { kubectl = { vault = "devops", as = "DYLD_INSERT_LIBRARIES file", key = "k" } }"#,
            "DYLD",
        ),
        (
            r#"tools = { kubectl = { vault = "devops", as = "KUBECONFIG file", key = "k", run = "x" } }"#,
            "run is not a key",
        ),
        (r#"tools = { kubectl = "devops" }"#, "not a table"),
        (r#"tools = ["kubectl"]"#, "not a table"),
    ] {
        let (tools, refused) = read(text);
        assert_eq!(tools, Vec::<Tool>::new(), "{text}");
        assert_eq!(refused.len(), 1, "{text}: {refused:?}");
        assert!(refused[0].contains(says), "{text}: {}", refused[0]);
        assert!(refused[0].contains(HERE), "{}", refused[0]);
    }
}

#[test]
fn a_tool_s_refusal_carries_the_key_it_is_about() {
    let value: toml::Value =
        toml::from_str(r#"tools = { sh = { vault = "devops", as = "X file", key = "k" } }"#)
            .expect("TOML");
    let (_, refused) = keyed(
        value.get("tools"),
        HERE,
        FILE,
        &["sandbox", "personas", "devops"],
    );
    assert_eq!(
        refused[0].key.as_deref(),
        Some(
            &[
                "sandbox".to_owned(),
                "personas".to_owned(),
                "devops".to_owned(),
                "tools".to_owned(),
                "sh".to_owned()
            ][..]
        )
    );
}

/// A runnable program called `name` in `dir`.
fn program(dir: &Path, name: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(dir).expect("dir");
    let path = dir.join(name);
    std::fs::write(&path, "#!/bin/sh\n").expect("written");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).expect("mode");
    path
}

/// A folder a test writes in. The machine's temporary folders are not the ones the tests judge
/// by ([`resolve_beside`]): each test names its own.
fn outside_temp(name: &str) -> PathBuf {
    let dir = tempfile::tempdir().expect("a folder").keep().join(name);
    std::fs::create_dir_all(&dir).expect("dir");
    dir
}

/// [`resolve_beside`], with `temps` the only temporary folders.
fn resolve(
    root: &Path,
    persona: &str,
    tools: &[Tool],
    locks: &Locks,
    search: &[PathBuf],
    writable: &[PathBuf],
) -> Option<super::Resolved> {
    resolve_beside(root, persona, tools, locks, search, writable, &[])
}

#[test]
fn the_real_program_is_found_only_where_no_chat_writes() {
    let base = outside_temp("found");
    let root = base.join("project");
    let granted = base.join("granted");
    let system = base.join("system");
    // A chat could plant one in its project, in a folder it was granted, or in a temp folder.
    program(&root.join("bin"), "kubectl");
    program(&granted, "kubectl");
    let temp = tempfile::tempdir().expect("temp");
    program(temp.path(), "kubectl");
    let real = program(&system, "kubectl");
    let search = vec![
        root.join("bin"),
        granted.clone(),
        temp.path().to_path_buf(),
        PathBuf::from("relative/bin"),
        system.clone(),
    ];
    let resolved = resolve_beside(
        &root,
        "devops",
        &[kubectl()],
        &Locks::none(),
        &search,
        std::slice::from_ref(&granted),
        &[temp.path().to_path_buf()],
    )
    .expect("tools");
    assert_eq!(
        resolved.ready,
        [Ready {
            tool: kubectl(),
            program: real.canonicalize().expect("real"),
        }]
    );
    assert_eq!(resolved.left, Vec::<String>::new());
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn a_program_that_links_into_a_folder_a_chat_writes_is_not_the_real_one() {
    let base = outside_temp("linked");
    let root = base.join("project");
    let planted = program(&root.join("bin"), "kubectl");
    let system = base.join("system");
    std::fs::create_dir_all(&system).expect("dir");
    std::os::unix::fs::symlink(&planted, system.join("kubectl")).expect("link");
    let resolved = resolve(
        &root,
        "devops",
        &[kubectl()],
        &Locks::none(),
        std::slice::from_ref(&system),
        &[],
    )
    .expect("tools");
    assert_eq!(resolved.ready, Vec::<Ready>::new());
    assert!(
        resolved.left[0].contains("no kubectl was found"),
        "{:?}",
        resolved.left
    );
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn a_tool_policy_forbids_gets_no_shim_and_says_why() {
    let base = outside_temp("locked");
    let system = base.join("system");
    program(&system, "kubectl");
    let locks = Locks::parse(
        r#"{"sandbox": {"persona-tools": false}}"#,
        Path::new("/etc/purlis/policy.json"),
    );
    let resolved = resolve(
        &base.join("project"),
        "devops",
        &[kubectl()],
        &locks,
        std::slice::from_ref(&system),
        &[],
    )
    .expect("tools");
    assert_eq!(resolved.ready, Vec::<Ready>::new());
    assert!(
        resolved.left[0].contains("Locked by policy"),
        "{:?}",
        resolved.left
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// D-PE-ruling-1: a chat's start arms a persona's tool only once this machine allowed it with
/// the persona's hosts; before that, and after any change to it, there is no shim.
#[test]
fn a_tool_is_armed_for_a_chat_only_once_this_machine_allows_it() {
    use super::super::hosts::Host;
    use super::super::persona::{Grants, digest, digest_of};
    let base = outside_temp("allow");
    let root = base.join("project");
    std::fs::create_dir_all(&root).expect("dir");
    let system = base.join("system");
    let real = program(&system, "kubectl");
    let host = Host::parse("10.0.0.5:6443").expect("a host");
    let grants = |tool: Tool| {
        std::collections::BTreeMap::from([(
            "devops".to_owned(),
            Grants {
                hosts: vec![host.clone()],
                tools: vec![tool],
                browser: None,
            },
        )])
    };
    let armed = |personas: &std::collections::BTreeMap<String, Grants>| {
        super::for_chat_beside(
            &root,
            personas,
            "devops",
            &Locks::none(),
            std::slice::from_ref(&system),
            &[],
            &[],
            None,
        )
    };
    let listed = grants(kubectl());
    assert_eq!(armed(&listed), None, "before the Allow, no shim");
    // An Allow of its hosts alone is not one of its tools.
    super::super::local::allow_persona_hosts(
        &root,
        "devops",
        &digest(std::slice::from_ref(&host), false),
    )
    .expect("kept");
    assert_eq!(armed(&listed), None);
    super::super::local::allow_persona_hosts(
        &root,
        "devops",
        &digest_of(std::slice::from_ref(&host), &[kubectl()], false),
    )
    .expect("kept");
    assert_eq!(
        armed(&listed).expect("armed").ready,
        [Ready {
            tool: kubectl(),
            program: real.canonicalize().expect("real"),
        }]
    );
    // A teammate hands it another key: no shim until it is allowed again.
    let changed = grants(Tool::one(
        "kubectl",
        "devops",
        "KUBECONFIG",
        Handed::File,
        "admin",
    ));
    assert_eq!(armed(&changed), None);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn a_persona_without_tools_has_nothing_to_resolve() {
    assert_eq!(
        super::resolve(Path::new("/p"), "devops", &[], &Locks::none(), &[], &[]),
        None
    );
}

#[test]
fn the_shim_runs_secret_exec_with_the_absolute_program_and_every_argument() {
    let text = shim(
        Path::new("/Applications/Purlis.app/Contents/MacOS/purlis"),
        "devops",
        &Ready {
            tool: Tool::one("kubectl", "devops", "KUBECONFIG", Handed::File, "it's"),
            program: PathBuf::from("/opt/homebrew/bin/kubectl"),
        },
    );
    assert!(text.starts_with("#!/bin/sh\n"), "{text}");
    // A `secret exec` run's child has no hook channel: there the shim is the program itself, so
    // `purlis secret exec devops -- kubectl` never runs a second `secret exec` inside the first.
    assert!(
        text.contains("if [ -z \"${PURLIS_HOOK_SOCKET:-}${CHARTER_HOOK_SOCKET:-}\" ]; then\n"),
        "{text}"
    );
    assert!(
        text.contains("exec '/opt/homebrew/bin/kubectl' \"$@\"\nfi\n"),
        "{text}"
    );
    assert!(
        text.ends_with(
            "exec '/Applications/Purlis.app/Contents/MacOS/purlis' 'secret' 'exec' 'devops' \
             '--file' 'KUBECONFIG=it'\\''s' '--' '/opt/homebrew/bin/kubectl' \"$@\"\n"
        ),
        "{text}"
    );
}

#[test]
fn shims_are_written_and_an_earlier_start_s_are_taken_away() {
    let base = outside_temp("written");
    let root = base.join("project");
    let system = base.join("system");
    program(&system, "kubectl");
    let resolved = resolve(
        &root,
        "devops",
        &[kubectl()],
        &Locks::none(),
        std::slice::from_ref(&system),
        &[],
    )
    .expect("tools");
    let stale = resolved.folder.join("bin").join("helm");
    std::fs::create_dir_all(stale.parent().unwrap()).expect("dir");
    std::fs::write(&stale, "old").expect("old");
    let written = resolved
        .write(Path::new("/x/purlis"))
        .expect("written")
        .expect("one ready");
    assert!(written.bin.starts_with(&root), "{}", written.bin.display());
    assert!(written.bin.join("kubectl").is_file());
    assert!(!stale.exists(), "an earlier start's shim stays");
    let env = std::fs::read_to_string(&written.env_file).expect("env file");
    assert!(env.contains(&written.bin.display().to_string()), "{env}");
    // Under the app's state, which every chat is denied writing.
    assert!(
        written
            .bin
            .components()
            .any(|part| part.as_os_str() == "app"),
        "{}",
        written.bin.display()
    );
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn a_claude_code_chat_also_gets_the_env_file_and_others_the_path_alone() {
    let written = super::Written {
        bin: PathBuf::from("/p/.purlis/app/tools/devops/bin"),
        env_file: PathBuf::from("/p/.purlis/app/tools/devops/claude-env.sh"),
    };
    let claude = written.env(crate::harness::Harness::ClaudeCode);
    assert!(claude.contains(&(
        "CLAUDE_ENV_FILE".to_owned(),
        "/p/.purlis/app/tools/devops/claude-env.sh".to_owned()
    )));
    let codex = written.env(crate::harness::Harness::Codex);
    assert_eq!(
        codex,
        [(
            FIRST_ON_PATH.to_owned(),
            "/p/.purlis/app/tools/devops/bin".to_owned()
        )]
    );
}

#[test]
fn the_tools_folder_goes_first_on_path_and_the_hand_over_is_taken_out() {
    let pair = |a: &str, b: &str| (a.to_owned(), b.to_owned());
    assert_eq!(
        first_on_path(
            vec![
                pair(FIRST_ON_PATH, "/t/bin"),
                pair("PATH", "/usr/bin:/t/bin:/bin")
            ],
            Some("/ignored".to_owned()),
        ),
        [pair("PATH", "/t/bin:/usr/bin:/bin")]
    );
    assert_eq!(
        first_on_path(
            vec![pair(FIRST_ON_PATH, "/t/bin")],
            Some("/app:/usr/bin".to_owned())
        ),
        [pair("PATH", "/t/bin:/app:/usr/bin")]
    );
    assert_eq!(
        first_on_path(vec![pair("PATH", "/usr/bin")], None),
        [pair("PATH", "/usr/bin")],
        "no tools, no change"
    );
    assert_eq!(
        first_on_path(vec![pair(FIRST_ON_PATH, "/t/bin"), pair("A", "b")], None),
        [pair("A", "b")],
        "no PATH to go in front of: the inherited one stands, never the tools alone"
    );
}

// ---- what a brokered `secret exec` from a chat may run (D-PE-ruling-2) -----------------------

fn armed_kubectl() -> Vec<Ready> {
    vec![Ready {
        tool: kubectl(),
        program: PathBuf::from("/opt/tools/bin/kubectl"),
    }]
}

fn asked<'a>(program: &'a str, file: &'a [String]) -> super::Asked<'a> {
    super::Asked {
        vault: "devops",
        env: &[],
        file,
        dotenv: &[],
        program,
    }
}

#[test]
fn a_declared_tool_named_bare_or_by_its_program_runs_as_that_program() {
    let file = vec!["KUBECONFIG=kubeconfig".to_owned()];
    let armed = armed_kubectl();
    for named in ["kubectl", "/opt/tools/bin/kubectl"] {
        let ready = super::declared(None, &armed, &[kubectl()], "devops", &asked(named, &file))
            .expect("declared");
        assert_eq!(ready.program, PathBuf::from("/opt/tools/bin/kubectl"));
    }
    // Another program of the same name, as a chat's PATH or a path might name it, is not.
    let other = super::declared(
        None,
        &armed,
        &[kubectl()],
        "devops",
        &asked("./kubectl", &file),
    )
    .expect_err("not the tool's program");
    assert!(
        other.contains("is devops's tool, and it is not armed"),
        "{other}"
    );
    let elsewhere = super::declared(None, &armed, &[], "devops", &asked("/tmp/x/kubectl", &file))
        .expect_err("no");
    assert!(elsewhere.contains("kubectl is not one"), "{elsewhere}");
}

#[test]
fn a_tool_declared_and_not_armed_here_says_what_arms_it() {
    let file = vec!["KUBECONFIG=kubeconfig".to_owned()];
    let why = super::declared(None, &[], &[kubectl()], "devops", &asked("kubectl", &file))
        .expect_err("not armed");
    assert!(
        why.contains("kubectl is devops's tool, and it is not armed in this chat"),
        "{why}"
    );
    assert!(why.contains("allowed on this machine"), "{why}");
    // Where that Allow waits: its row in Asks, which the ✋ counts (ADR 0121, amended
    // 2026-11-12), so the person finds it from the ✋ alone, not a Notice among many.
    assert!(
        why.contains("the persona's row in Asks, under the ✋ in the purlis window"),
        "{why}"
    );
    assert!(why.contains("Start the chat again"), "{why}");
}

#[test]
fn an_undeclared_program_is_refused_naming_the_tool_to_declare_and_a_shell_never_is() {
    let env = vec!["TOKEN=api".to_owned()];
    let curl = super::Asked {
        vault: "team",
        env: &env,
        file: &[],
        dotenv: &[],
        program: "curl",
    };
    let why =
        super::declared(None, &armed_kubectl(), &[kubectl()], "devops", &curl).expect_err("no");
    assert!(
        why.contains(
            "[sandbox.personas.devops] tools = { curl = { vault = \"team\", as = \"<VARIABLE> \
             file\", key = \"<key>\" } }"
        ),
        "{why}"
    );
    // A tool that needs more than one value is told the form that hands it several (T-1).
    assert!(
        why.contains(
            "(for several values, values = { <VARIABLE> = { key = \"<key>\", as = \"file\" }, \
             … } in place of as and key)"
        ),
        "{why}"
    );
    let bash = super::Asked {
        program: "/bin/bash",
        ..curl
    };
    let why = super::declared(None, &armed_kubectl(), &[], "devops", &bash).expect_err("no");
    assert!(why.contains("bash cannot be one"), "{why}");
}

#[test]
fn a_tool_runs_with_its_own_vault_and_hand_over_and_nothing_more() {
    let armed = armed_kubectl();
    let own = vec!["KUBECONFIG=kubeconfig".to_owned()];
    let other_key = vec!["KUBECONFIG=admin".to_owned()];
    let two = vec![own[0].clone(), "OTHER=admin".to_owned()];
    assert!(super::declared(None, &armed, &[], "devops", &asked("kubectl", &own)).is_ok());
    for file in [&other_key, &two, &Vec::new()] {
        let why = super::declared(None, &armed, &[], "devops", &asked("kubectl", file))
            .expect_err("not its hand-over");
        assert!(why.contains("a chat runs it with exactly that"), "{why}");
        assert!(
            why.contains("`purlis secret exec devops --file KUBECONFIG=kubeconfig -- kubectl`"),
            "{why}"
        );
    }
    let as_env = super::Asked {
        env: &own,
        file: &[],
        ..asked("kubectl", &[])
    };
    assert!(super::declared(None, &armed, &[], "devops", &as_env).is_err());
    let another_vault = super::Asked {
        vault: "team",
        ..asked("kubectl", &own)
    };
    assert!(super::declared(None, &armed, &[], "devops", &another_vault).is_err());
}

#[test]
fn a_tool_run_starts_from_a_path_without_the_folders_a_chat_writes() {
    let root = PathBuf::from("/p/project");
    let granted = PathBuf::from("/p/granted");
    let path = "/p/project/node_modules/.bin:/usr/bin:relative:/p/granted/bin:/opt/tools/bin";
    let kept = super::path_outside(path, &root, &[granted]);
    assert_eq!(kept, "/usr/bin:/opt/tools/bin");
}

/// D-PE-ruling-2: what makes a program load or run code it names is taken out of a brokered
/// run's environment, and nothing else is.
#[test]
fn the_loaders_and_runtimes_start_up_variables_load_code_and_others_do_not() {
    for var in [
        "LD_PRELOAD",
        "DYLD_INSERT_LIBRARIES",
        "NODE_OPTIONS",
        "PYTHONPATH",
        "PERL5OPT",
        "RUBYOPT",
        "BASH_ENV",
        "JAVA_TOOL_OPTIONS",
        "GCONV_PATH",
        "LOCPATH",
        "GIO_EXTRA_MODULES",
        "GTK_MODULES",
    ] {
        assert!(loads_code(var), "{var}");
    }
    for var in [
        "PATH",
        "HOME",
        "KUBECONFIG",
        "LANG",
        "NODE_ENV",
        "PYTHONUNBUFFERED",
    ] {
        assert!(!loads_code(var), "{var}");
    }
}

// ---- a tool handed several values (T-1, the operator's ruling of 2026-10-14) ----------------

const KIBANA: &str = r#"tools = { curl = { vault = "logs", values = {
    KIBANA_USER = { key = "kibana-username", as = "env" },
    KIBANA_PASS = { key = "kibana-password", as = "file" } } } }"#;

fn value(var: &str, handed: Handed, key: &str) -> super::Value {
    super::Value {
        var: var.to_owned(),
        handed,
        key: key.to_owned(),
        optional: false,
    }
}

fn kibana() -> Tool {
    Tool {
        name: "curl".to_owned(),
        program: None,
        vault: "logs".to_owned(),
        values: vec![
            value("KIBANA_PASS", Handed::File, "kibana-password"),
            value("KIBANA_USER", Handed::Env, "kibana-username"),
        ],
        login: None,
        args: None,
        mint: None,
        host: None,
        fill: None,
        plain: false,
    }
}

#[test]
fn a_tool_is_read_with_each_of_its_values_in_the_order_of_their_variables() {
    let (tools, refused) = read(KIBANA);
    assert_eq!(refused, Vec::<String>::new());
    assert_eq!(tools, [kibana()]);
}

#[test]
fn a_tool_written_both_ways_or_with_a_faulty_value_is_left_out_whole() {
    let several = |values: &str| {
        format!(r#"tools = {{ curl = {{ vault = "logs", values = {{ {values} }} }} }}"#)
    };
    for (text, says) in [
        (
            r#"tools = { curl = { vault = "logs", key = "k", as = "A env", values = { B = { key = "k", as = "env" } } } }"#.to_owned(),
            "both values and key",
        ),
        (
            r#"tools = { curl = { vault = "logs", as = "A env", values = { B = { key = "k", as = "env" } } } }"#.to_owned(),
            "both values and as",
        ),
        (
            r#"tools = { curl = { vault = "logs", browser = "https://a.example.test/", values = { B = { key = "k", as = "file" } } } }"#.to_owned(),
            "both values and browser",
        ),
        (
            several(r#"KIBANA_USER = { key = "u", as = "env" }, kibana_user = { key = "p", as = "file" }"#),
            "one variable twice",
        ),
        (several(r#"PATH = { key = "k", as = "env" }"#), "PATH decides"),
        (several(r#"LD_PRELOAD = { key = "k", as = "file" }"#), "LD_PRELOAD decides"),
        (several(r#"DYLD_LIBRARY_PATH = { key = "k", as = "file" }"#), "DYLD_LIBRARY_PATH decides"),
        (several(r#"PURLIS_X = { key = "k", as = "env" }"#), "PURLIS_X decides"),
        (several(r#"CHARTER_X = { key = "k", as = "env" }"#), "CHARTER_X decides"),
        (several(r#"HOME = { key = "k", as = "env" }"#), "HOME decides"),
        (several(r#""1ST" = { key = "k", as = "env" }"#), "not a variable's name"),
        (several(r#""A-B" = { key = "k", as = "env" }"#), "not a variable's name"),
        (
            several(r#"A = { key = "k", as = "env", run = "x" }"#),
            "values.A.run is not a key purlis reads",
        ),
        (several(r#"A = { key = "k", as = "A env" }"#), "neither \"file\" nor \"env\""),
        (several(r#"A = { key = "k" }"#), "does not say as what"),
        (several(r#"A = { as = "env" }"#), "names no key"),
        (several(r#"A = { key = " ", as = "env" }"#), "names no key"),
        (several(r#"A = "k""#), "not a table of key and as"),
        (several(""), "names no value"),
        (
            r#"tools = { curl = { vault = "logs", values = ["A"] } }"#.to_owned(),
            "values is not a table",
        ),
    ] {
        let (tools, refused) = read(&text);
        assert_eq!(tools, Vec::<Tool>::new(), "{text}");
        assert_eq!(refused.len(), 1, "{text}: {refused:?}");
        assert!(refused[0].contains(says), "{text}: {}", refused[0]);
        assert!(refused[0].contains("runs nothing"), "{}", refused[0]);
    }
    // The same variable written twice is not TOML at all: the file is refused before purlis
    // reads a tool from it.
    assert!(
        toml::from_str::<toml::Value>(
            r#"tools = { curl = { vault = "logs", values = { A = { key = "u", as = "env" }, A = { key = "p", as = "file" } } } }"#
        )
        .is_err()
    );
}

#[test]
fn a_tool_is_handed_at_most_sixteen_values() {
    let values = |n: usize| {
        (0..n)
            .map(|i| format!(r#"V{i} = {{ key = "k{i}", as = "file" }}"#))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let text = |n: usize| {
        format!(
            r#"tools = {{ curl = {{ vault = "logs", values = {{ {} }} }} }}"#,
            values(n)
        )
    };
    assert_eq!(super::MOST_VALUES, 16);
    let (tools, refused) = read(&text(16));
    assert_eq!(refused, Vec::<String>::new());
    assert_eq!(tools[0].values.len(), 16);
    let (tools, refused) = read(&text(17));
    assert_eq!(tools, Vec::<Tool>::new());
    assert!(
        refused[0].contains("names 17 values, and a tool is handed at most 16"),
        "{refused:?}"
    );
}

#[test]
fn a_tool_s_line_names_every_value_with_its_key_quoted() {
    assert_eq!(
        kibana().whole(),
        "curl with \"kibana-password\" as KIBANA_PASS file and \"kibana-username\" as \
         KIBANA_USER env from vault logs"
    );
    let three = Tool {
        values: vec![
            value("A", Handed::Env, "a"),
            value("B", Handed::File, "b"),
            value("C", Handed::Env, "c"),
        ],
        ..kibana()
    };
    assert_eq!(
        three.whole(),
        "curl with \"a\" as A env, \"b\" as B file and \"c\" as C env from vault logs"
    );
    // One value is the one-value form, whichever way it is written: the same line and Allow.
    let (written_once, _) = read(
        r#"tools = { kubectl = { vault = "devops", values = { KUBECONFIG = { key = "kubeconfig", as = "file" } } } }"#,
    );
    assert_eq!(written_once, [kubectl()]);
    assert_eq!(
        kubectl().whole(),
        "kubectl with kubeconfig from vault devops as KUBECONFIG file"
    );
}

/// T-1: the Allow covers the whole declaration. Any change to any value's variable, key or
/// hand-over, a value added or taken away, or the vault, asks again; the order the values are
/// written in does not.
#[test]
fn the_allow_is_bound_to_every_value_and_not_to_the_order_they_are_written_in() {
    let digest =
        |tool: &Tool| super::super::persona::digest_of(&[], std::slice::from_ref(tool), false);
    let (reordered, refused) = read(
        r#"tools = { curl = { vault = "logs", values = {
            KIBANA_PASS = { as = "file", key = "kibana-password" },
            KIBANA_USER = { as = "env", key = "kibana-username" } } } }"#,
    );
    assert_eq!(refused, Vec::<String>::new());
    assert_eq!(digest(&reordered[0]), digest(&kibana()));
    let changed = |change: &dyn Fn(&mut Tool)| {
        let mut tool = kibana();
        change(&mut tool);
        tool
    };
    let others = [
        changed(&|tool| tool.values[0].key = "admin-password".to_owned()),
        changed(&|tool| tool.values[1].key = "admin-username".to_owned()),
        changed(&|tool| tool.values[0].var = "ES_PASS".to_owned()),
        changed(&|tool| tool.values[1].var = "ES_USER".to_owned()),
        changed(&|tool| tool.values[0].handed = Handed::Env),
        changed(&|tool| tool.values[1].handed = Handed::File),
        changed(&|tool| {
            tool.values.swap(0, 1);
            let (a, b) = (tool.values[0].key.clone(), tool.values[1].key.clone());
            tool.values[0].key = b;
            tool.values[1].key = a;
            tool.values.swap(0, 1);
        }),
        changed(&|tool| {
            tool.values.pop();
        }),
        changed(&|tool| {
            tool.values
                .push(value("KIBANA_SPACE", Handed::Env, "space"))
        }),
        changed(&|tool| tool.vault = "other".to_owned()),
    ];
    for other in &others {
        assert_ne!(digest(other), digest(&kibana()), "{}", other.whole());
    }
}

#[test]
fn the_shim_hands_every_value_the_way_it_is_declared() {
    let text = shim(
        Path::new("/Applications/Purlis.app/Contents/MacOS/purlis"),
        "logs",
        &Ready {
            tool: kibana(),
            program: PathBuf::from("/usr/bin/curl"),
        },
    );
    assert!(
        text.ends_with(
            "exec '/Applications/Purlis.app/Contents/MacOS/purlis' 'secret' 'exec' 'logs' \
             '--file' 'KIBANA_PASS=kibana-password' '--env' 'KIBANA_USER=kibana-username' \
             '--' '/usr/bin/curl' \"$@\"\n"
        ),
        "{text}"
    );
    assert!(
        text.contains("hands it KIBANA_PASS and KIBANA_USER from the logs vault"),
        "{text}"
    );
}

/// T-1, from the hostile side: a chat's `secret exec` of a tool handed several values runs only
/// with exactly the declared set. Any other vault, a subset, a superset, the same pair twice,
/// another pairing of variable and key, a file where an env was declared or the other way, or a
/// `--dotenv`, is refused with a sentence naming the declared line, and never names a value.
#[test]
fn a_tool_handed_several_values_runs_only_with_exactly_its_declared_set() {
    let armed = vec![Ready {
        tool: kibana(),
        program: PathBuf::from("/usr/bin/curl"),
    }];
    let strings = |words: &[&str]| words.iter().map(|w| (*w).to_owned()).collect::<Vec<_>>();
    let ask = |vault: &str, file: &[&str], env: &[&str], dotenv: &[&str]| {
        let (file, env, dotenv) = (strings(file), strings(env), strings(dotenv));
        super::declared(
            None,
            &armed,
            &[kibana()],
            "logs",
            &super::Asked {
                vault,
                env: &env,
                file: &file,
                dotenv: &dotenv,
                program: "curl",
            },
        )
        .map(|ready| ready.tool.clone())
    };
    let pass = "KIBANA_PASS=kibana-password";
    let user = "KIBANA_USER=kibana-username";
    assert_eq!(ask("logs", &[pass], &[user], &[]), Ok(kibana()));
    /// A vault, then the `--file`, `--env` and `--dotenv` hand-overs asked for.
    type Asking<'a> = (&'a str, &'a [&'a str], &'a [&'a str], &'a [&'a str]);
    let hostile: [Asking<'_>; 13] = [
        ("other", &[pass], &[user], &[]),
        ("logs", &[pass], &[], &[]),
        ("logs", &[], &[user], &[]),
        ("logs", &[], &[], &[]),
        ("logs", &[pass], &[user, "KIBANA_SPACE=space"], &[]),
        ("logs", &[pass, "EXTRA=kibana-username"], &[user], &[]),
        ("logs", &[pass, pass], &[user], &[]),
        ("logs", &[pass], &[user, user], &[]),
        (
            "logs",
            &["KIBANA_PASS=kibana-username"],
            &["KIBANA_USER=kibana-password"],
            &[],
        ),
        ("logs", &[pass, user], &[], &[]),
        ("logs", &[], &[pass, user], &[]),
        ("logs", &[user], &[pass], &[]),
        ("logs", &[pass], &[user], &["F=A:kibana-password"]),
    ];
    for (vault, file, env, dotenv) in hostile {
        let why = ask(vault, file, env, dotenv).expect_err("refused");
        assert!(
            why.contains("is logs's tool curl with \"kibana-password\" as KIBANA_PASS file and"),
            "{vault} {file:?} {env:?} {dotenv:?}: {why}"
        );
        assert!(
            why.contains(
                "`purlis secret exec logs --file KIBANA_PASS=kibana-password --env \
                 KIBANA_USER=kibana-username -- curl`"
            ),
            "{why}"
        );
    }
}

/// A tool named `name` handed one token, as a declaration writes it.
fn token_tool(name: &str) -> Tool {
    Tool::one(name, "api", "API_TOKEN", Handed::Env, "api-token")
}

#[test]
fn a_general_purpose_program_is_known_by_its_file_name_whatever_its_folder_or_case() {
    for program in [
        "curl",
        "/usr/bin/curl",
        "/opt/homebrew/bin/wget",
        "CURL",
        "/usr/local/bin/Http",
        "xh",
        "socat",
        "rsync",
        "ssh",
        "curl.exe",
        // Programs that copy, encode or rewrite what they are given.
        "base64",
        "/usr/bin/xxd",
        "Tee",
        "/usr/bin/openssl",
        // and the bundled openssl MySQL's test package ships under its own name (#6329)
        "/usr/bin/my_openssl",
        // Forge command lines, which make whatever request their arguments name.
        "gh",
        "/opt/homebrew/bin/gh",
        "/usr/local/bin/GLAB",
        // So is a name no tool may take.
        "/usr/bin/python3.12",
        "/bin/bash",
    ] {
        assert!(general_purpose(Path::new(program)), "{program}");
    }
    for program in [
        "kubectl",
        "/usr/local/bin/aws",
        "psql",
        "ghq",
        "curlish",
        "/usr/bin/curl/kubectl",
        "",
    ] {
        assert!(!general_purpose(Path::new(program)), "{program}");
    }
}

#[test]
fn a_general_purpose_tool_says_so_in_one_sentence_and_an_unlisted_one_says_nothing() {
    let said = caution(&token_tool("curl"), &[]).expect("curl is general-purpose");
    assert_eq!(
        said,
        "curl can show the values it is handed in the chat's output; allow it only for a \
         persona you trust with them."
    );
    assert_eq!(
        caution(&token_tool("Wget"), &[])
            .as_deref()
            .map(|s| s.starts_with("Wget ")),
        Some(true)
    );
    assert_eq!(caution(&token_tool("aws"), &[]), None);
    assert!(caution(&token_tool("base64"), &[]).is_some());
    assert_eq!(caution(&kubectl(), &[]), None);
    for forge in ["gh", "glab"] {
        assert_eq!(
            caution(&token_tool(forge), &[]),
            Some(format!(
                "{forge} can show the values it is handed in the chat's output; allow it only \
                 for a persona you trust with them."
            )),
            "{forge}"
        );
    }
}

#[test]
fn a_tool_whose_name_finds_a_general_purpose_program_says_so_too() {
    let base = outside_temp("general");
    let system = base.join("system");
    let real = program(&base.join("cellar"), "curl");
    std::fs::create_dir_all(&system).expect("dir");
    std::os::unix::fs::symlink(&real, system.join("fetch")).expect("link");
    program(&base.join("other"), "kubectl");
    let search = vec![base.join("other"), system.clone()];
    let said = caution(&token_tool("fetch"), &search).expect("fetch runs curl");
    assert!(said.starts_with("fetch can show"), "{said}");
    assert_eq!(caution(&kubectl(), &search), None);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn the_sentence_is_not_part_of_what_an_allow_is_bound_to() {
    // An Allow made before the sentence existed still stands: the digest is of the tool's whole
    // line, as it was.
    assert_eq!(
        super::super::persona::digest_of(&[], &[token_tool("curl")], false),
        "2a4a76e02cadfb54839e461f5a7fa833809de99504ec817e9bdc382a318ff7c7"
    );
    assert_eq!(
        token_tool("curl").whole(),
        "curl with api-token from vault api as API_TOKEN env"
    );
}

#[test]
fn a_tool_whose_program_runs_what_it_is_told_is_refused_as_found_and_as_its_links_resolve() {
    for target in ["bash", "Python3.12", "env"] {
        let base = outside_temp("judged");
        let system = base.join("system");
        let real = program(&base.join("elsewhere"), target);
        std::fs::create_dir_all(&system).expect("dir");
        std::os::unix::fs::symlink(&real, system.join("fetch")).expect("link");
        let resolved = resolve(
            &base.join("project"),
            "devops",
            &[token_tool("fetch")],
            &Locks::none(),
            std::slice::from_ref(&system),
            &[],
        )
        .expect("tools");
        assert_eq!(resolved.ready, Vec::<Ready>::new(), "{target}");
        assert_eq!(resolved.left.len(), 1, "{target}: {:?}", resolved.left);
        assert!(
            // It names the program found, through the link (#6966).
            resolved.left[0].starts_with(&format!(
                "devops's tool fetch runs nothing: {} runs whatever",
                target.to_ascii_lowercase()
            )),
            "{target}: {:?}",
            resolved.left
        );
        let _ = std::fs::remove_dir_all(&base);
    }
    // A program that runs only itself, under a link of another name, is the tool's.
    let base = outside_temp("judged-fine");
    let system = base.join("system");
    let real = program(&base.join("elsewhere"), "kubectl-1.31");
    std::fs::create_dir_all(&system).expect("dir");
    std::os::unix::fs::symlink(&real, system.join("kubectl")).expect("link");
    let resolved = resolve(
        &base.join("project"),
        "devops",
        &[kubectl()],
        &Locks::none(),
        std::slice::from_ref(&system),
        &[],
    )
    .expect("tools");
    assert_eq!(resolved.ready.len(), 1, "{:?}", resolved.left);
    assert_eq!(refused_program(&kubectl(), &system.join("kubectl")), None);
    assert!(refused_program(&token_tool("fetch"), Path::new("/bin/SH")).is_some());
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn a_tool_runs_the_program_its_start_judged_by_its_resolved_path() {
    let base = outside_temp("bound");
    let system = base.join("system");
    let real = program(&base.join("elsewhere"), "kubectl-1.31");
    std::fs::create_dir_all(&system).expect("dir");
    std::os::unix::fs::symlink(&real, system.join("kubectl")).expect("link");
    let resolved = resolve(
        &base.join("project"),
        "devops",
        &[kubectl()],
        &Locks::none(),
        std::slice::from_ref(&system),
        &[],
    )
    .expect("tools");
    assert_eq!(
        resolved.ready,
        [Ready {
            tool: kubectl(),
            program: real.canonicalize().expect("real"),
        }]
    );
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn every_link_on_the_way_to_a_tool_s_program_is_where_no_chat_writes() {
    let base = outside_temp("chain");
    let system = base.join("system");
    let granted = base.join("granted");
    let real = program(&base.join("elsewhere"), "kubectl");
    std::fs::create_dir_all(&system).expect("dir");
    std::fs::create_dir_all(&granted).expect("dir");
    // A link in a folder no chat writes, to a link in one a chat writes, to the program.
    std::os::unix::fs::symlink(&real, granted.join("middle")).expect("link");
    std::os::unix::fs::symlink(granted.join("middle"), system.join("kubectl")).expect("link");
    let resolved = resolve(
        &base.join("project"),
        "devops",
        &[kubectl()],
        &Locks::none(),
        std::slice::from_ref(&system),
        std::slice::from_ref(&granted),
    )
    .expect("tools");
    assert_eq!(resolved.ready, Vec::<Ready>::new());
    assert!(
        resolved.left[0].contains("no kubectl was found"),
        "{:?}",
        resolved.left
    );
    // A folder on the way that is a link through one a chat writes is the same.
    let via = base.join("via");
    std::fs::create_dir_all(granted.join("bin")).expect("dir");
    std::os::unix::fs::symlink(&real, granted.join("bin/kubectl")).expect("link");
    std::os::unix::fs::symlink(&granted, via.with_extension("d")).expect("link");
    std::fs::create_dir_all(&via).expect("dir");
    std::os::unix::fs::symlink(
        via.with_extension("d").join("bin/kubectl"),
        via.join("kubectl"),
    )
    .expect("link");
    let resolved = resolve(
        &base.join("project"),
        "devops",
        &[kubectl()],
        &Locks::none(),
        std::slice::from_ref(&via),
        std::slice::from_ref(&granted),
    )
    .expect("tools");
    assert_eq!(resolved.ready, Vec::<Ready>::new(), "{:?}", resolved.left);
    // With nothing on the way a chat writes, the same chain runs the program itself.
    let resolved = resolve(
        &base.join("project"),
        "devops",
        &[kubectl()],
        &Locks::none(),
        std::slice::from_ref(&system),
        &[],
    )
    .expect("tools");
    assert_eq!(resolved.ready.len(), 1, "{:?}", resolved.left);
    assert_eq!(
        resolved.ready[0].program,
        real.canonicalize().expect("real")
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// `unxz`, declared as a tool, found as a link to xz: what it runs is xz, by its own path.
fn unxz_at(xz: &Path) -> Ready {
    Ready {
        tool: Tool::one("unxz", "devops", "T", Handed::Env, "TOKEN"),
        program: xz.to_path_buf(),
    }
}

#[test]
fn a_tool_whose_program_has_another_name_hands_secret_exec_the_declared_one() {
    let text = shim(
        Path::new("/Applications/Purlis.app/Contents/MacOS/purlis"),
        "devops",
        &unxz_at(Path::new("/opt/homebrew/Cellar/xz/5.8.4/bin/xz")),
    );
    assert!(
        text.ends_with(
            "exec '/Applications/Purlis.app/Contents/MacOS/purlis' 'secret' 'exec' 'devops' \
             '--env' 'T=TOKEN' '--argv0' 'unxz' '--' '/opt/homebrew/Cellar/xz/5.8.4/bin/xz' \
             \"$@\"\n"
        ),
        "{text}"
    );
}

#[test]
fn a_tool_named_as_its_program_is_handed_no_other_name() {
    let text = shim(
        Path::new("/purlis"),
        "devops",
        &Ready {
            tool: Tool::one("kubectl", "devops", "T", Handed::Env, "TOKEN"),
            program: PathBuf::from("/opt/homebrew/bin/kubectl"),
        },
    );
    assert!(!text.contains("argv0"), "{text}");
    assert!(!text.contains("exec -a"), "{text}");
}

/// The shim with no app to ask, run as a chat runs it (through its own `#!/bin/sh`), runs the
/// program itself: under the declared name where that shell has `exec -a` (macOS's `sh` is
/// bash), and by its own path where it has not (dash, Debian's and Ubuntu's `sh`), which still
/// runs and fails nothing.
#[test]
fn a_shim_with_no_app_names_its_program_where_its_own_shell_can_and_runs_it_where_it_cannot() {
    use std::os::unix::fs::PermissionsExt;
    let Some(xz) = crate::testmulticall::xz() else {
        let _ =
            std::io::Write::write_all(&mut std::io::stderr(), b"skipped: no xz on this machine\n");
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let file = crate::testmulticall::packed(&xz, tmp.path(), "unpacked\n");
    let script = tmp.path().join("unxz");
    std::fs::write(&script, shim(Path::new("/purlis"), "devops", &unxz_at(&xz))).unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
    let out = crate::forklock::output(
        std::process::Command::new(&script)
            .arg("-c")
            .arg(&file)
            .env_remove("PURLIS_HOOK_SOCKET")
            .env_remove("CHARTER_HOOK_SOCKET"),
    )
    .unwrap();
    assert!(out.status.success(), "{out:?}");
    let names = crate::forklock::status(
        std::process::Command::new("/bin/sh").args(["-c", "(exec -a probe true) 2>/dev/null"]),
    )
    .unwrap()
    .success();
    if names {
        // Started as `unxz`: unpacked. `xz -c` would pack it again.
        assert_eq!(String::from_utf8_lossy(&out.stdout), "unpacked\n");
    } else {
        // Started by its own name: xz packed the file again, as `xz -c` does.
        assert!(out.stdout.starts_with(b"\xfd7zXZ\0"), "{out:?}");
    }
}

// A tool whose program is not in a runner's image (#4354)

fn gh() -> Tool {
    Tool::one("gh", "forge", "GH_TOKEN", Handed::Env, "token")
}

/// `gh` resolved in the search `dirs`, as a start on a runner of the pool's image or not.
fn resolved_for_a_start(root: &Path, dirs: &[PathBuf], on_a_runner: bool) -> super::Resolved {
    let mut resolved = resolve_beside(root, "devops", &[gh()], &Locks::none(), dirs, &[], &[])
        .expect("a persona with a tool");
    if on_a_runner {
        resolved.refuse_what_is_absent(Some("team/runner@sha256:ab"));
    }
    resolved
}

#[test]
fn the_sentence_names_the_program_and_the_pools_image() {
    let said = super::not_in_the_image("devops", "gh", Some("team/runner@sha256:ab"));
    assert!(said.starts_with("gh is devops's tool"), "{said}");
    assert!(said.contains("team/runner@sha256:ab"), "{said}");
    assert!(said.contains("has no gh"), "{said}");
    let unnamed = super::not_in_the_image("devops", "glab", None);
    assert!(
        unnamed.contains("this pool's image has no glab"),
        "{unnamed}"
    );
}

#[cfg(unix)]
#[test]
fn a_program_nowhere_is_absent_and_one_only_where_a_chat_writes_is_not() {
    let base = outside_temp("absent");
    let (root, bin) = (base.join("project"), base.join("elsewhere"));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(&bin).unwrap();
    let nowhere = resolved_for_a_start(&root, std::slice::from_ref(&bin), false);
    assert_eq!(nowhere.absent, ["gh"]);
    assert!(nowhere.ready.is_empty());

    // Planted where a chat writes: not the image's want of it, and never a shim saying so.
    let planted = root.join("bin");
    std::fs::create_dir_all(&planted).unwrap();
    program(&planted, "gh");
    let held = resolved_for_a_start(&root, std::slice::from_ref(&planted), true);
    assert!(held.absent.is_empty(), "{:?}", held.absent);
    assert!(held.refusing.is_empty());
    let _ = std::fs::remove_dir_all(base);
}

#[cfg(unix)]
#[cfg(not(feature = "forge-wiring"))]
#[test]
fn on_a_runner_the_tools_name_says_why_and_fails_as_a_missing_program() {
    let base = outside_temp("refusing");
    let (root, bin) = (base.join("project"), base.join("elsewhere"));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(&bin).unwrap();
    let resolved = resolved_for_a_start(&root, std::slice::from_ref(&bin), true);
    let written = resolved
        .write(Path::new("/usr/local/bin/purlis"))
        .expect("written")
        .expect("a shim, though no tool is ready");
    let out = crate::forklock::output(
        std::process::Command::new(written.bin.join("gh")).arg("--version"),
    )
    .expect("the shim runs");
    assert_eq!(out.status.code(), Some(127));
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(said.contains("has no gh"), "{said}");
    assert!(said.contains("team/runner@sha256:ab"), "{said}");

    // A later start with the program runs it: the refusal is gone with its shim.
    program(&bin, "gh");
    let later = resolved_for_a_start(&root, std::slice::from_ref(&bin), true);
    assert!(later.refusing.is_empty());
    later
        .write(Path::new("/usr/local/bin/purlis"))
        .expect("written");
    let shim = std::fs::read_to_string(written.bin.join("gh")).expect("its shim");
    assert!(!shim.contains("has no gh"), "{shim}");
    let _ = std::fs::remove_dir_all(base);
}

#[cfg(unix)]
#[test]
fn off_a_runner_a_missing_program_writes_no_shim() {
    let base = outside_temp("own-machine");
    let (root, bin) = (base.join("project"), base.join("elsewhere"));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(&bin).unwrap();
    let resolved = resolved_for_a_start(&root, std::slice::from_ref(&bin), false);
    assert_eq!(
        resolved
            .write(Path::new("/usr/local/bin/purlis"))
            .expect("written"),
        None
    );
    let _ = std::fs::remove_dir_all(base);
}

#[cfg(unix)]
#[test]
fn a_tool_with_a_program_or_not_listed_is_not_absent_from_the_image() {
    let found = outside_temp("asked");
    std::fs::create_dir_all(&found).unwrap();
    super::SEARCH_HERE.with(|here| *here.borrow_mut() = Some(vec![found.clone()]));
    let asked = |listed: &[Tool]| super::absent_from_the_image(&[], listed, "devops", "gh");
    assert!(asked(&[gh()]).expect("refused").contains("has no gh"));
    assert_eq!(asked(&[]), None, "not declared: `declared` says so");
    program(&found, "gh");
    assert_eq!(
        asked(&[gh()]),
        None,
        "there, and not armed: `declared` says why"
    );
    super::SEARCH_HERE.with(|here| *here.borrow_mut() = None);
    let _ = std::fs::remove_dir_all(found);
}

/// **On a runner, a listed tool nobody allowed says the sentence too, where its program is absent**
/// (#4373), and no shim is ready; on the person's own machine it stays as it was.
#[test]
fn an_unallowed_tool_absent_from_the_image_refuses_in_a_sentence() {
    use super::super::persona::Grants;

    let root = outside_temp("unallowed-root");
    let system = outside_temp("unallowed-system");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(&system).unwrap();
    program(&system, "kubectl");
    let personas = std::collections::BTreeMap::from([(
        "devops".to_owned(),
        Grants {
            hosts: Vec::new(),
            tools: vec![gh(), kubectl()],
            browser: None,
        },
    )]);
    let started = |image: Option<&str>| {
        super::for_chat_on(
            &root,
            &personas,
            "devops",
            &Locks::none(),
            std::slice::from_ref(&system),
            &[],
            &[],
            None,
            image,
        )
    };

    let resolved = started(Some("example/team:1")).expect("it has something to say");

    assert!(
        resolved.ready.is_empty(),
        "nothing allowed runs: {resolved:?}"
    );
    assert_eq!(resolved.refusing.len(), 1, "kubectl is there: {resolved:?}");
    assert_eq!(resolved.refusing[0].0, "gh");
    assert!(
        resolved.refusing[0].1.contains("example/team:1, has no gh"),
        "{resolved:?}"
    );
    assert!(
        resolved.refusing[0]
            .1
            .contains("devops's hosts and tools are allowed on the desktop"),
        "nobody allowed it, and the sentence says that is wanted too: {resolved:?}"
    );
    assert_eq!(started(None), None, "not on a runner");
    let _ = std::fs::remove_dir_all(root);
    let _ = std::fs::remove_dir_all(system);
}

/// **A start from a desktop is decided one line at a time** (#4071, #10140): the lines allowed on
/// this machine, and those the desktop names that have no answer here. A line refused here stays
/// refused, whichever word the desktop sends.
#[test]
fn a_start_from_a_desktop_arms_each_line_by_its_answer_here_and_then_by_the_desktops_word() {
    use super::super::persona::{DesktopAllowed, Press, arming, keep_line};

    let system = outside_temp("by-line-system");
    program(&system, "sentry-cli");
    program(&system, "kubectl");
    // Not a forge's CLI, which takes no value from a vault whatever is allowed (ADR 0128).
    let sentry = Tool::one("sentry-cli", "devops", "SENTRY_TOKEN", Handed::Env, "token");
    let personas = devops_declaring(vec![sentry, kubectl()]);
    let shown = |root: &Path| {
        arming(root, &personas, "devops", &Locks::none(), true).expect("devops is declared")
    };
    let nothing_answered = outside_temp("by-line-desktop");
    let there = shown(&nothing_answered);
    let digest = |tool: &str| {
        there
            .lines
            .iter()
            .find(|line| line.tool.name == tool)
            .map(|line| line.digest.clone())
            .expect("a line")
    };
    let armed = |answered: &[(&str, Press)], said: &DesktopAllowed| -> Vec<String> {
        let root = outside_temp("by-line-root");
        for (tool, press) in answered {
            keep_line(&root, &shown(&root), tool, &digest(tool), *press).expect("kept");
        }
        super::for_chat_on(
            &root,
            &personas,
            "devops",
            &Locks::none(),
            std::slice::from_ref(&system),
            &[],
            &[],
            Some(said),
            None,
        )
        .map(|resolved| {
            resolved
                .ready
                .into_iter()
                .map(|one| one.tool.name)
                .collect()
        })
        .unwrap_or_default()
    };
    let both = DesktopAllowed {
        whole: None,
        lines: Some(vec![digest("sentry-cli"), digest("kubectl")]),
    };
    let whole = DesktopAllowed::whole(&there.digest);
    let nothing = DesktopAllowed::default();

    for said in [&both, &whole] {
        assert_eq!(
            armed(&[], said),
            ["sentry-cli", "kubectl"],
            "no answer here"
        );
        assert_eq!(armed(&[("sentry-cli", Press::Refuse)], said), ["kubectl"]);
        assert_eq!(
            armed(&[("sentry-cli", Press::Allow)], said),
            ["sentry-cli", "kubectl"]
        );
        assert_eq!(
            armed(
                &[("sentry-cli", Press::Allow), ("kubectl", Press::Refuse)],
                said
            ),
            ["sentry-cli"]
        );
    }
    assert_eq!(
        armed(&[("sentry-cli", Press::Allow)], &nothing),
        ["sentry-cli"]
    );
    assert_eq!(armed(&[], &nothing), Vec::<String>::new());
}

/// The persona `devops` declaring `tools`, none of them allowed on this machine.
fn devops_declaring(
    tools: Vec<Tool>,
) -> std::collections::BTreeMap<String, super::super::persona::Grants> {
    std::collections::BTreeMap::from([(
        "devops".to_owned(),
        super::super::persona::Grants {
            hosts: Vec::new(),
            tools,
            browser: None,
        },
    )])
}

/// A chat of `devops` starting on a runner of `example/team:1`, nothing allowed, its programs
/// found in `search`.
fn started_on_a_runner(
    root: &Path,
    personas: &std::collections::BTreeMap<String, super::super::persona::Grants>,
    search: &[PathBuf],
) -> Option<super::Resolved> {
    super::for_chat_on(
        root,
        personas,
        "devops",
        &Locks::none(),
        search,
        &[],
        &[],
        None,
        Some("example/team:1"),
    )
}

/// A runnable program called `name` in `dir` that prints its name and its arguments.
fn saying_program(dir: &Path, name: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(dir).expect("dir");
    let path = dir.join(name);
    std::fs::write(&path, format!("#!/bin/sh\necho {name} \"$@\"\n")).expect("written");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).expect("mode");
    path
}

/// **A tool nobody allowed, absent as the chat started, runs its program once one has come**
/// (#4373): it would run as the bare program with no shim, so its refusal does not hide a `gh`
/// put on `PATH` after the start, and refuses only while there is none.
#[test]
fn an_unallowed_tool_s_refusal_runs_a_program_of_its_name_that_came_since() {
    let root = outside_temp("since-root");
    let system = outside_temp("since-system");
    let later = outside_temp("since-later");
    let resolved = started_on_a_runner(
        &root,
        &devops_declaring(vec![gh()]),
        std::slice::from_ref(&system),
    )
    .expect("it has something to say");
    let written = resolved
        .write(Path::new("/usr/local/bin/purlis"))
        .expect("written")
        .expect("a refusing shim");
    let run = |path: String| {
        crate::forklock::output(
            std::process::Command::new(written.bin.join("gh"))
                .arg("--version")
                .env("PATH", path),
        )
        .expect("the shim runs")
    };
    // No system folder on `PATH`, which may hold a `gh` of its own (a CI runner's does): only
    // the `grep` the shim reads another shim with.
    let tools = outside_temp("since-tools");
    let grep = ["/usr/bin/grep", "/bin/grep"]
        .into_iter()
        .find(|at| Path::new(at).exists())
        .expect("a grep");
    std::os::unix::fs::symlink(grep, tools.join("grep")).expect("linked");
    let path = format!(
        "{}:{}:{}",
        written.bin.display(),
        later.display(),
        tools.display()
    );

    let before = run(path.clone());
    assert_eq!(before.status.code(), Some(127), "none yet: {before:?}");
    assert!(String::from_utf8_lossy(&before.stderr).contains("has no gh"));

    saying_program(&later, "gh");
    let after = run(path);
    assert_eq!(after.status.code(), Some(0), "{after:?}");
    assert_eq!(String::from_utf8_lossy(&after.stdout), "gh --version\n");
    for dir in [root, system, later, tools] {
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// **An allowed tool absent from the image keeps refusing a program that came since** (#4354): its
/// start never judged that program, and it would run without the vault's value.
#[test]
fn an_allowed_tool_s_refusal_still_refuses_a_program_that_came_since() {
    let base = outside_temp("allowed-since");
    let (root, bin, later) = (
        base.join("project"),
        base.join("elsewhere"),
        base.join("later"),
    );
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(&bin).unwrap();
    let written = resolved_for_a_start(&root, std::slice::from_ref(&bin), true)
        .write(Path::new("/usr/local/bin/purlis"))
        .expect("written")
        .expect("a refusing shim");
    saying_program(&later, "gh");
    let out = crate::forklock::output(std::process::Command::new(written.bin.join("gh")).env(
        "PATH",
        format!(
            "{}:{}:/usr/bin:/bin",
            written.bin.display(),
            later.display()
        ),
    ))
    .expect("the shim runs");
    assert_eq!(out.status.code(), Some(127), "{out:?}");
    let _ = std::fs::remove_dir_all(base);
}

/// **A chat with nothing allowed finds only its own refusals first on its `PATH`** (#4373): the
/// persona's folder holds the shims another chat's Allow wrote, and they stay there, out of its
/// way.
#[test]
fn a_chat_that_only_refuses_writes_its_shims_apart_from_another_chat_s() {
    let root = outside_temp("apart-root");
    let system = outside_temp("apart-system");
    program(&system, "kubectl");
    let purlis = Path::new("/usr/local/bin/purlis");
    // Another chat of devops, whose kubectl is allowed and ready.
    let another = resolve(
        &root,
        "devops",
        &[kubectl()],
        &Locks::none(),
        std::slice::from_ref(&system),
        &[],
    )
    .expect("a tool")
    .write(purlis)
    .expect("written")
    .expect("its shim");
    assert!(another.bin.join("kubectl").exists());

    let resolved = started_on_a_runner(
        &root,
        &devops_declaring(vec![gh(), kubectl()]),
        std::slice::from_ref(&system),
    )
    .expect("it has something to say");
    assert!(resolved.only_refuses, "{resolved:?}");
    let written = resolved
        .write(purlis)
        .expect("written")
        .expect("a refusing shim");

    assert!(written.bin.join("gh").exists(), "it says the sentence");
    assert!(
        !written.bin.join("kubectl").exists(),
        "another chat's working shim is not first on this chat's PATH: {}",
        written.bin.display()
    );
    assert!(
        another.bin.join("kubectl").exists(),
        "and another chat's shim stays where it is"
    );
    let _ = std::fs::remove_dir_all(root);
    let _ = std::fs::remove_dir_all(system);
}

/// **An undeclared `glab` in a chat under the credentials class says to sign in and fails**
/// (#1349, ADR 0128): its shim is written apart from another chat's, names no token flow (none is
/// set up for a chat any more, G8 of #7133), exits 1, and never runs the program.
#[test]
fn an_undeclared_glab_gets_a_shim_that_says_to_sign_in_and_exits_1() {
    use std::os::unix::fs::PermissionsExt as _;
    let root = outside_temp("guard-root");
    let system = outside_temp("guard-system");
    let ran = system.join("ran");
    let real = system.join("glab");
    std::fs::write(&real, format!("#!/bin/sh\ntouch '{}'\n", ran.display())).unwrap();
    std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o755)).unwrap();
    program(&system, "kubectl");
    let purlis = Path::new("/usr/local/bin/purlis");
    // Another chat of devops, whose kubectl is ready.
    let another = resolve(
        &root,
        "devops",
        &[kubectl()],
        &Locks::none(),
        std::slice::from_ref(&system),
        &[],
    )
    .expect("a tool")
    .write(purlis)
    .expect("written")
    .expect("its shim");

    let guarded = guard_forges(None, &root, "devops").expect("a guard");
    assert!(guarded.only_refuses, "{guarded:?}");
    let written = guarded.write(purlis).expect("written").expect("a shim");
    assert!(
        !written.bin.join("kubectl").exists(),
        "another chat's shim is not first here"
    );
    assert!(another.bin.join("kubectl").exists());
    let out = crate::forklock::output(
        std::process::Command::new(written.bin.join("glab"))
            .args(["mr", "list"])
            .env(
                "PATH",
                format!("{}:{}", written.bin.display(), system.display()),
            ),
    )
    .expect("the shim runs");
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(said.contains("Sign in under Settings › Accounts"), "{said}");
    assert!(said.contains("never your own glab login"), "{said}");
    assert!(!said.contains("gitlab access"), "{said}");
    assert!(!ran.exists(), "the program ran");
    let _ = std::fs::remove_dir_all(root);
    let _ = std::fs::remove_dir_all(system);
}

/// #9986: a tool named `GLAB` is no `glab`, so the guard is still written, and after every
/// tool's shim: where case is ignored, as on macOS, the two are one file and it is the guard's,
/// so `glab` never runs the tool's program with its values without its own line.
#[cfg(not(feature = "forge-wiring"))]
#[test]
fn a_tool_named_glab_in_another_case_never_takes_the_place_of_the_guard() {
    let root = outside_temp("glab-case-root");
    let system = outside_temp("glab-case-system");
    program(&system, "glab");
    let purlis = Path::new("/usr/local/bin/purlis");
    let mut upper = Tool {
        program: Some("glab".to_owned()),
        ..Tool::one("GLAB", "forge", "GITLAB_TOKEN", Handed::Env, "token")
    };
    upper.host = Some("gitlab.example.com".to_owned());
    let resolved = resolve(
        &root,
        "devops",
        &[upper],
        &Locks::none(),
        std::slice::from_ref(&system),
        &[],
    );

    let guarded = guard_forges(resolved, &root, "devops").expect("tools");

    assert_eq!(
        guarded.guards,
        [("glab".to_owned(), super::GLAB_SIGN_IN_SAID.to_owned())]
    );
    let written = guarded.write(purlis).expect("written").expect("shims");
    let guard = std::fs::read_to_string(written.bin.join("glab")).expect("the guard");
    assert!(guard.contains("exit 1"), "{guard}");
    assert!(
        !guard.contains(&purlis.display().to_string()),
        "the guard runs nothing: {guard}"
    );
    let _ = std::fs::remove_dir_all(root);
    let _ = std::fs::remove_dir_all(system);
}

/// A persona's declared `glab` has its own shim, which a guard never replaces; with another tool
/// ready, the guard sits in the same folder and a start without it takes it away again.
#[cfg(not(feature = "forge-wiring"))]
#[test]
fn a_declared_glab_keeps_its_own_shim_and_a_guard_goes_when_the_chat_no_longer_has_the_class() {
    let root = outside_temp("declared-root");
    let system = outside_temp("declared-system");
    program(&system, "kubectl");
    program(&system, "glab");
    let purlis = Path::new("/usr/local/bin/purlis");
    let mut glab = Tool::one("glab", "forge", "GITLAB_TOKEN", Handed::Env, "token");
    glab.host = Some("gitlab.example.com".to_owned());
    let resolved = |tools: &[Tool]| {
        resolve(
            &root,
            "devops",
            tools,
            &Locks::none(),
            std::slice::from_ref(&system),
            &[],
        )
    };
    // Declared: a guard is not added.
    let declared = guard_forges(resolved(&[glab.clone()]), &root, "devops").expect("tools");
    assert!(declared.guards.is_empty(), "{:?}", declared.guards);
    // Declared by the persona but not ready (waiting for the Allow, or no program found): the
    // guard says to sign in, as for any chat with no route.
    let waiting = guard_forges(resolved(&[kubectl()]), &root, "devops").expect("tools");
    assert_eq!(
        waiting.guards,
        [("glab".to_owned(), super::GLAB_SIGN_IN_SAID.to_owned())]
    );
    // Not declared, with kubectl ready: the guard sits beside kubectl's shim, in a folder of this
    // chat's own.
    let with_guard = guard_forges(resolved(&[kubectl()]), &root, "devops").expect("tools");
    assert!(!with_guard.only_refuses);
    let written = with_guard.write(purlis).unwrap().unwrap();
    assert!(written.bin.join("glab").exists() && written.bin.join("kubectl").exists());
    // A start of the same persona without a guard, as where the class is off, writes the
    // persona's own folder and never takes this chat's guard away.
    let plain = resolved(&[kubectl()]).unwrap();
    assert_ne!(plain.folder, with_guard.folder);
    let unguarded = plain.write(purlis).unwrap().unwrap();
    assert!(!unguarded.bin.join("glab").exists());
    assert!(written.bin.join("glab").exists());
    // And the other way: this chat starting again leaves the plain chat's folder alone.
    guard_forges(resolved(&[kubectl()]), &root, "devops")
        .unwrap()
        .write(purlis)
        .unwrap();
    assert!(unguarded.bin.join("kubectl").exists());
    assert!(!unguarded.bin.join("glab").exists());
    let _ = std::fs::remove_dir_all(root);
    let _ = std::fs::remove_dir_all(system);
}

/// **Two chats of one persona with the same guard and different ready tools get different
/// folders** (#7230): the chat without the Allow never finds the other's shim first on its
/// `PATH`, and its start never deletes the live chat's shim.
#[test]
fn chats_with_the_same_guard_and_different_ready_tools_have_folders_of_their_own() {
    let root = outside_temp("ready-root");
    let system = outside_temp("ready-system");
    program(&system, "kubectl");
    let purlis = Path::new("/usr/local/bin/purlis");
    let resolved = |tools: &[Tool]| {
        resolve(
            &root,
            "devops",
            tools,
            &Locks::none(),
            std::slice::from_ref(&system),
            &[],
        )
    };
    let with_allow = guard_forges(resolved(&[kubectl()]), &root, "devops").unwrap();
    let without = guard_forges(None, &root, "devops").unwrap();
    assert_eq!(with_allow.guards, without.guards, "the same guard sentence");
    assert_ne!(with_allow.folder, without.folder);
    let live = with_allow.write(purlis).unwrap().unwrap();
    let other = without.write(purlis).unwrap().unwrap();
    assert!(live.bin.join("kubectl").exists() && live.bin.join("glab").exists());
    assert!(!other.bin.join("kubectl").exists(), "not first on its PATH");
    // Its start again, and a start of the first, take nothing from the other.
    without.write(purlis).unwrap();
    assert!(live.bin.join("kubectl").exists());
    with_allow.write(purlis).unwrap();
    assert!(live.bin.join("kubectl").exists() && live.bin.join("glab").exists());
    // The same ready set is the same folder.
    let again = guard_forges(resolved(&[kubectl()]), &root, "devops").unwrap();
    assert_eq!(again.folder, with_allow.folder);
    let _ = std::fs::remove_dir_all(root);
    let _ = std::fs::remove_dir_all(system);
}

#[test]
fn the_forms_a_run_grant_refuses_by_name_leave_curl_and_the_usual_tools_offered() {
    for name in [
        "curl",
        "gh",
        "glab",
        "wget",
        "openssl",
        "kubectl",
        "psql",
        "aws",
        "gcloud",
        "printenv",
        "gpg",
        "gpg2",
        "jq",
        "base64",
        "Curl",
        "curl.exe",
        "ssh-keygen",
        "gsutil",
        "glab",
        "pg_dump",
        "s3cmd",
        // #5799: offered, and only their forms that name a command refused
        "ssh",
        "scp",
        "sftp",
        "rsync",
        "zip",
        "mysql",
        "mariadb",
        "mysqldump",
        "mysqladmin",
        // and the rest of the clients, whatever the server-side names refused beside them
        // (#5931)
        "mariadb-dump",
        "mariadb-admin",
        "mysqlcheck",
        "mariadb-check",
        "mysqlshow",
        "mariadb-show",
        "mysqlimport",
        "mariadb-import",
        "mysqlbinlog",
        "mariadb-binlog",
        "mysql-8.0",
        // and the client-side kin left offered beside mydumper, Percona Toolkit and Galera's
        // helpers (#5994); `pt-` takes away only names with the hyphen
        "mysql_config_editor",
        "mysql_tzinfo_to_sql",
        "mariadb-tzinfo-to-sql",
        "ptx",
        "gptx",
        "ptar",
        "pt_online_schema_change",
        // RocksDB's `ldb` and `sst_dump`, as MariaDB's RocksDB plugin and Percona's packages ship
        // them (#6322): their `--env_uri` and `--fs_uri` go through RocksDB's object registry,
        // which loads no library, and neither runs a command
        "mariadb-ldb",
        "mysql_ldb",
        "ldb",
        "sst_dump",
    ] {
        assert!(!super::not_for_a_run_grant(name), "{name}");
    }
}

/// A program reached through links that never sit in an `init.d` folder is no init script, and
/// one reached through a link in `init.d` that points on out of it is, whatever the last file is
/// called (#6321).
#[cfg(unix)]
#[test]
fn a_program_is_an_init_script_only_where_it_or_a_link_on_the_way_sits_in_init_d() {
    let system = tempfile::tempdir().unwrap();
    let system = system.path().canonicalize().unwrap();
    let (opt, init_d, lib, bin) = (
        system.join("opt/tool/bin"),
        system.join("etc/init.d"),
        system.join("lib/init"),
        system.join("bin"),
    );
    for folder in [&opt, &init_d, &lib, &bin] {
        std::fs::create_dir_all(folder).unwrap();
    }
    std::fs::write(opt.join("tool"), "").unwrap();
    std::os::unix::fs::symlink(opt.join("tool"), bin.join("tool")).unwrap();
    assert!(!super::an_init_script(&bin.join("tool"), &opt.join("tool")));
    std::fs::write(lib.join("upstart-job"), "").unwrap();
    std::os::unix::fs::symlink(lib.join("upstart-job"), init_d.join("job")).unwrap();
    std::os::unix::fs::symlink(init_d.join("job"), bin.join("rcjob")).unwrap();
    assert!(super::an_init_script(
        &bin.join("rcjob"),
        &lib.join("upstart-job")
    ));
}

#[test]
fn a_guarded_glab_says_to_sign_in_and_names_no_token_flow() {
    let said = crate::sandbox::tools::GLAB_SIGN_IN_SAID;
    assert!(said.contains("Settings › Accounts"), "{said}");
    assert!(!said.contains("Settings › Forges"), "{said}");
    assert!(!said.contains("never uses the person's own"), "{said}");
    assert!(!said.contains("gitlab access"), "{said}");
}

/// **`without_guard` takes out the one guard it is asked for** (ADR 0128): a persona with ready
/// tools keeps them and goes back to its own folder, a guard of another name stays, a tool the
/// persona declares but has not had allowed loses its guard too (the sign-in replaces the tokens
/// that tool would have run with), the persona's own tool is left alone, and
/// nothing is returned only where nothing is left to arm or to say.
#[test]
fn without_guard_takes_out_the_one_guard_and_names_the_folder_by_what_is_left() {
    let root = outside_temp("without-guard-root");
    let system = outside_temp("without-guard-system");
    program(&system, "kubectl");
    let resolved = |tools: &[Tool]| {
        resolve(
            &root,
            "devops",
            tools,
            &Locks::none(),
            std::slice::from_ref(&system),
            &[],
        )
    };
    let names = |one: &super::Resolved| -> Vec<String> {
        one.ready
            .iter()
            .map(|ready| ready.tool.name.clone())
            .collect()
    };
    // Ready tools and a guard: the guard goes, the tools stay, and the folder is the persona's.
    let plain = resolved(&[kubectl()]).expect("tools");
    let guarded = guard_forges(Some(plain.clone()), &root, "devops").expect("tools");
    assert_ne!(
        guarded.folder, plain.folder,
        "a guard has a folder of its own"
    );
    let open = without_guard(guarded.clone(), &root, "glab").expect("kubectl is left");
    assert!(open.guards.is_empty(), "{:?}", open.guards);
    assert_eq!(names(&open), ["kubectl"]);
    assert_eq!(open.folder, plain.folder, "not a refusing/<digest> folder");
    assert!(!open.only_refuses);
    // A guard of another name stays, and nothing changes.
    assert_eq!(without_guard(guarded.clone(), &root, "gh"), Some(guarded));
    // A program the persona declares but that is not ready loses it too: the route runs it.
    let waiting = guard_forges(resolved(&[kubectl()]), &root, "devops").expect("tools");
    assert_eq!(waiting.guards.len(), 1);
    let open = without_guard(waiting, &root, "glab").expect("kubectl is left");
    assert!(open.guards.is_empty(), "{:?}", open.guards);
    // The persona's own ready tool of that name has no guard to take: it is left as it is.
    let mut own = plain.clone();
    own.ready[0].tool.name = "glab".to_owned();
    let own = guard_forges(Some(own), &root, "devops").expect("tools");
    assert!(own.guards.is_empty());
    assert_eq!(without_guard(own.clone(), &root, "glab"), Some(own));
    // A guard and nothing else: nothing is left.
    let only = guard_forges(None, &root, "devops").expect("a guard");
    assert!(only.only_refuses);
    assert_eq!(without_guard(only.clone(), &root, "glab"), None);
    // But tools left out or absent still say they run nothing when armed, so they are kept.
    let mut left = only.clone();
    left.left = vec!["kubectl is left out".to_owned()];
    let kept = without_guard(left, &root, "glab").expect("a left tool is kept");
    assert!(kept.guards.is_empty());
    assert_eq!(kept.left, ["kubectl is left out"]);
    assert!(kept.only_refuses);
    let mut absent = only;
    absent.absent = vec!["psql".to_owned()];
    assert!(without_guard(absent, &root, "glab").is_some());
    let _ = std::fs::remove_dir_all(root);
    let _ = std::fs::remove_dir_all(system);
}

/// OpenRC's `supervise-daemon` runs the program it is named (round 3 of #7828's review). Its first
/// part reaches the `supervise` row as well, but a give-back of the forms (#7825) must not give it
/// back, so it is refused by a row of its own.
#[test]
fn supervise_daemon_is_refused_by_a_row_of_its_own_and_not_only_by_its_first_part() {
    assert!(super::NOT_FOR_A_RUN_GRANT.contains(&"supervise-daemon"));
}

/// `find-repos-of-install`, of dnf-plugins-core, loads plugins as `dnf` does (round 6 of #7828's
/// review). Its first part reaches the `find` row as well, but by chance, so it is refused by a
/// row of its own, which a give-back of the forms (#7825) must not take with it.
#[test]
fn find_repos_of_install_is_refused_by_a_row_of_its_own_and_not_only_by_its_first_part() {
    assert!(super::NOT_FOR_A_RUN_GRANT.contains(&"find-repos-of-install"));
}

/// `deb-systemd-invoke` has `systemctl` act on the unit it is named (round 4 of #7828's review).
/// Its last part reaches the `invoke` row, Python's task runner's, but by chance, so it is
/// refused by a row of its own (round 12).
#[test]
fn deb_systemd_invoke_is_refused_by_a_row_of_its_own_and_not_only_by_its_last_part() {
    assert!(super::NOT_FOR_A_RUN_GRANT.contains(&"deb-systemd-invoke"));
}

/// Rows that were there before #7828 and that a row it added now reaches by a form of their name
/// as well (round 8 of its review): `systemd` reaches the `systemd-<name>` and `<name>-systemd`
/// programs, and `supervise`, `svscan`, `setuidgid` and `softlimit` reach their `s6-` twins. Their
/// `run_grants` tests pass through either row, so a give-back of the forms (#7825) must not take
/// them with it: each keeps a row of its own.
#[test]
fn the_rows_a_new_rows_form_also_reaches_are_each_kept_as_a_row_of_their_own() {
    for name in [
        "systemd-run",
        "systemd-cat",
        "systemd-inhibit",
        "systemd-socket-activate",
        "systemd-notify",
        "systemd-dissect",
        "garb-systemd",
        "mysql-systemd",
        "s6-supervise",
        "s6-svscan",
        "s6-setuidgid",
        "s6-softlimit",
    ] {
        assert!(super::NOT_FOR_A_RUN_GRANT.contains(&name), "{name}");
    }
}

/// s6's `s6-envuidgid`, `s6-fghack` and `s6-setlock` run the program after them, and `s6-rc-init`
/// hands a running s6 the service folders of a compiled database a chat may have written, as
/// `s6-rc-update` does (round 13 of #7828's review). Daemontools' `envuidgid`, `fghack` and
/// `setlock` rows and the `init` row reach them by their last part, but only by chance, from
/// another family, so each is refused by a row of its own.
#[test]
fn the_s6_programs_other_families_rows_reach_by_chance_each_have_a_row_of_their_own() {
    for name in ["s6-envuidgid", "s6-fghack", "s6-setlock", "s6-rc-init"] {
        assert!(super::NOT_FOR_A_RUN_GRANT.contains(&name), "{name}");
    }
}

/// The programs of other families that the new `init` and `telinit` rows reach by their last part,
/// only by chance (round 14 of #7828's review): `cloud-init` runs the `bootcmd` and `runcmd` of the
/// file it is handed, Yelp's `dumb-init` and LXC's `lxc-init` run the command after them, and s6's
/// `s6-linux-init`, its stage 1, runs the `rc.init` of the folder its `-c` names; its
/// `s6-linux-init-telinit` is kept with it on the conservative side. Each is refused by a row of
/// its own.
#[test]
fn the_programs_the_init_rows_reach_by_chance_each_have_a_row_of_their_own() {
    for name in [
        "cloud-init",
        "dumb-init",
        "lxc-init",
        "s6-linux-init",
        "s6-linux-init-telinit",
    ] {
        assert!(super::NOT_FOR_A_RUN_GRANT.contains(&name), "{name}");
    }
}

/// Programs of other families that a new row reaches by a form only by chance (round 20 of
/// #7828's review): Raku's `prove6` runs the test files it is pointed at and reaches `prove`
/// without its version; `fakeroot-ng`, a project of its own, runs the command after it and
/// reaches `fakeroot` by its first part; and `grunt-init` runs a template's code and reaches
/// `init` by its last part. Each is refused by a row of its own.
#[test]
fn the_programs_the_prove_fakeroot_and_init_rows_reach_by_chance_each_have_a_row_of_their_own() {
    for name in ["prove6", "fakeroot-ng", "grunt-init"] {
        assert!(super::NOT_FOR_A_RUN_GRANT.contains(&name), "{name}");
    }
}

/// Programs #7833 names that are refused today only because another family's row meets a form
/// of their name by chance (rounds 13, 14, 16 and 19 of #7828's review): REFUSED_NAMES' `rc`
/// reaches s6's `s6-rc`, `update-rc.d`, `invoke-rc.d` and OpenRC's `rc-service` and `rc-status`;
/// the `service` row reaches daemontools' `update-service`; the `envdir`, `setsid` and
/// `svscanboot` rows reach `s6-envdir`, `s6-setsid` and `s6-svscanboot`; and the `node` prefix
/// reaches `nodemon`. Each runs or starts what it is handed, so a give-back of the forms (#7825)
/// must not take it with it: each is refused by a row of its own.
#[test]
fn the_7833_programs_other_families_rows_reach_by_chance_each_have_a_row_of_their_own() {
    for name in [
        "s6-rc",
        "update-rc.d",
        "invoke-rc.d",
        "rc-service",
        "rc-status",
        "update-service",
        "s6-envdir",
        "s6-setsid",
        "s6-svscanboot",
        "nodemon",
    ] {
        assert!(super::NOT_FOR_A_RUN_GRANT.contains(&name), "{name}");
    }
}

/// Rows that were there before #7833 and that a row it added now reaches by a form of their name
/// as well: ucspi-tcp's `tcpserver` and `tcpclient` reach s6-networking's `s6-tcpserver` and
/// `s6-tcpclient` by their last part, and libslack's `daemon` reaches `start-stop-daemon` and
/// OpenRC's `supervise-daemon`. Their `run_grants` tests pass through either row, so a give-back
/// of the forms (#7825) must not take them with it: each keeps a row of its own.
#[test]
fn the_rows_a_7833_rows_form_also_reaches_are_each_kept_as_a_row_of_their_own() {
    for name in [
        "s6-tcpserver",
        "s6-tcpclient",
        "start-stop-daemon",
        "supervise-daemon",
    ] {
        assert!(super::NOT_FOR_A_RUN_GRANT.contains(&name), "{name}");
    }
}

/// `arch-chroot` (#7964's comment) runs the command after it in a new root, and REFUSED_NAMES'
/// `arch` and `chroot` reach it only by meeting a form of its name by chance. A give-back of the
/// forms (#7825) must not take it with them, so it is refused by a row of its own.
#[test]
fn arch_chroot_which_refused_names_reach_by_chance_has_a_row_of_its_own() {
    assert!(super::NOT_FOR_A_RUN_GRANT.contains(&"arch-chroot"));
}

/// `buck2`, a row of #7833's, is reached as well by #7964's `buck` row, as Buck 1 is its own
/// version's name. Its `run_grants` test passes through either row, so a give-back of the forms
/// (#7825) must not take it with them: it keeps a row of its own.
#[test]
fn buck2_which_the_buck_row_also_reaches_is_kept_as_a_row_of_its_own() {
    assert!(super::NOT_FOR_A_RUN_GRANT.contains(&"buck2"));
}

/// `lxc-attach`, `lxc-execute` and `lxc-init`, rows of their own, are reached as well by
/// #7988's `lxc` row, by their first part. Each one's `run_grants` test passes through either
/// row, so a give-back of the forms (#7825) must not take them with it: each keeps its row.
#[test]
fn the_lxc_programs_which_the_lxc_row_also_reaches_are_kept_as_rows_of_their_own() {
    for name in ["lxc-attach", "lxc-execute", "lxc-init"] {
        assert!(super::NOT_FOR_A_RUN_GRANT.contains(&name), "{name}");
    }
}

/// `rebar3`, a row of #7964's, is reached as well by #7988's `rebar` row, by its unversioned
/// form. Its `run_grants` test passes through either row, so a give-back of the forms (#7825)
/// must not take it with them: it keeps a row of its own.
#[test]
fn rebar3_which_the_rebar_row_also_reaches_is_kept_as_a_row_of_its_own() {
    assert!(super::NOT_FOR_A_RUN_GRANT.contains(&"rebar3"));
}

/// `ipython3`, a row of #8047's, is reached as well by the `ipython` row, by its unversioned
/// form. Its `run_grants` test passes through either row, so a give-back of the forms (#7825)
/// must not take it with them: it keeps a row of its own.
#[test]
fn ipython3_which_the_ipython_row_also_reaches_is_kept_as_a_row_of_its_own() {
    assert!(super::NOT_FOR_A_RUN_GRANT.contains(&"ipython3"));
}

/// `mate-terminal`, a row of #7988's, is reached as well by #8047's `mate` row (TextMate's), by
/// its first part, only by chance. Its `run_grants` test passes through either row, so a
/// give-back of the forms (#7825) must not take it with them: it keeps a row of its own.
#[test]
fn mate_terminal_which_the_mate_row_also_reaches_is_kept_as_a_row_of_its_own() {
    assert!(super::NOT_FOR_A_RUN_GRANT.contains(&"mate-terminal"));
}

/// `lite-xl`, a row of #8037's, is reached as well by #8047's `lite` row, by its first part. Its
/// `run_grants` test passes through either row, so a give-back of the forms (#7825) must not
/// take it with them: it keeps a row of its own.
#[test]
fn lite_xl_which_the_lite_row_also_reaches_is_kept_as_a_row_of_its_own() {
    assert!(super::NOT_FOR_A_RUN_GRANT.contains(&"lite-xl"));
}

/// `idle3`, a row of #8055's, is reached as well by #8055's `idle` row, by its unversioned form.
/// Its `run_grants` test passes through either row, so a give-back of the forms (#7825) must not
/// take it with them: it keeps a row of its own.
#[test]
fn idle3_which_the_idle_row_also_reaches_is_kept_as_a_row_of_its_own() {
    assert!(super::NOT_FOR_A_RUN_GRANT.contains(&"idle3"));
}

/// `gnu-apl`, a row of #8055's, is reached as well by #8055's `apl` row, GNU APL's own program,
/// by its last part. Its `run_grants` test passes through either row, so a give-back of the forms
/// (#7825) must not take it with them: it keeps a row of its own.
#[test]
fn gnu_apl_which_the_apl_row_also_reaches_is_kept_as_a_row_of_its_own() {
    assert!(super::NOT_FOR_A_RUN_GRANT.contains(&"gnu-apl"));
}

/// **uv's cache marker is laid as a link to `/dev/null`, and uv's write goes through it**
/// (#8670): uv opens the marker for writing, creating it if it is missing and emptying it, at
/// every start. Written that way, the link stays a link to `/dev/null`, so the file git would
/// read as a pointer holds nothing the run wrote.
#[cfg(unix)]
#[test]
fn uv_s_cache_marker_is_laid_as_a_link_to_dev_null_that_uv_s_write_goes_through() {
    let tmp = tempfile::tempdir().expect("a temp folder");
    super::lay_uv_cache_marker(tmp.path()).expect("laid");
    let marker = tmp.path().join(super::UV_CACHE_MARKER);
    assert_eq!(
        std::fs::read_link(&marker).expect("a link"),
        Path::new("/dev/null")
    );
    // As uv opens it.
    std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&marker)
        .expect("uv's open");
    assert_eq!(
        std::fs::read_link(&marker).expect("still a link"),
        Path::new("/dev/null")
    );
    // Laid again, as a second run in the same folder would, it is left as it is.
    super::lay_uv_cache_marker(tmp.path()).expect("laid again");
    assert_eq!(
        std::fs::read_link(&marker).expect("a link"),
        Path::new("/dev/null")
    );
}

// ---- a plain tool (#6883) -------------------------------------------------------------------

const PLAIN_CURL: &str = r#"tools = { curl = { vault = "sentry", key = "intake-read-token",
    as = "SENTRY_TOKEN env", plain = true } }"#;

const WRAPPED_CURL: &str = r#"tools = { curl = { vault = "sentry", key = "intake-read-token",
    as = "SENTRY_TOKEN env" } }"#;

fn curl_read(text: &str) -> Tool {
    let (mut tools, refused) = read(text);
    assert_eq!(refused, Vec::<String>::new());
    tools.pop().expect("one tool")
}

/// The shim of the plain `curl`, run where the app's hook channel is set, as in a chat, with a
/// `purlis` that isn't there: what its program printed, on each stream.
fn run_plain_shim() -> std::process::Output {
    let dir = outside_temp("plain-shim");
    let real = program(&dir, "curl");
    std::fs::write(
        &real,
        "#!/bin/sh\necho \"ran $* token=${SENTRY_TOKEN:-none}\"\n",
    )
    .expect("written");
    let text = shim(
        Path::new("/nonexistent/purlis"),
        "devops",
        &Ready {
            tool: curl_read(PLAIN_CURL),
            program: real,
        },
    );
    let script = dir.join("shim.sh");
    std::fs::write(&script, text).expect("written");
    let mut run = std::process::Command::new("/bin/sh");
    run.arg(&script)
        .arg("https://example.test/")
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("PURLIS_HOOK_SOCKET", "/nonexistent/hooks.sock");
    crate::forklock::output(&mut run).expect("run")
}

#[test]
fn a_plain_tool_call_through_its_shim_runs_unwrapped_and_reads_no_vault() {
    let out = run_plain_shim();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "ran https://example.test/ token=none\n"
    );
}

#[test]
fn a_plain_run_prints_one_line_on_stderr_and_leaves_stdout_alone() {
    let out = run_plain_shim();
    let said = String::from_utf8_lossy(&out.stderr);
    assert_eq!(said.lines().count(), 1, "{said}");
    assert!(
        said.starts_with("purlis: curl ran without its vault"),
        "{said}"
    );
    assert!(!String::from_utf8_lossy(&out.stdout).contains("purlis"));
}

#[test]
fn secret_exec_of_a_plain_tool_is_brokered_as_today() {
    let tool = curl_read(PLAIN_CURL);
    let armed = vec![Ready {
        tool: tool.clone(),
        program: PathBuf::from("/usr/bin/curl"),
    }];
    let env = vec!["SENTRY_TOKEN=intake-read-token".to_owned()];
    let asking = super::Asked {
        vault: "sentry",
        env: &env,
        file: &[],
        dotenv: &[],
        program: "curl",
    };
    let ready = super::declared(None, &armed, std::slice::from_ref(&tool), "devops", &asking)
        .expect("runs");
    assert_eq!(
        ready.tool.secret_exec(&ready.program),
        curl_read(WRAPPED_CURL).secret_exec(Path::new("/usr/bin/curl"))
    );
}

#[test]
fn a_tool_without_plain_is_brokered_as_today() {
    let line = "curl with intake-read-token from vault sentry as SENTRY_TOKEN env";
    let unset = curl_read(WRAPPED_CURL);
    let off = curl_read(&WRAPPED_CURL.replace(" } }", ", plain = false } }"));
    assert_eq!(unset.whole(), line);
    assert_eq!(off, unset);
    let text = shim(
        Path::new("/purlis"),
        "devops",
        &Ready {
            tool: unset,
            program: PathBuf::from("/usr/bin/curl"),
        },
    );
    assert!(text.ends_with("'--' '/usr/bin/curl' \"$@\"\n"), "{text}");
}

#[test]
fn an_allow_of_a_wrapped_tool_does_not_cover_the_plain_one() {
    assert_eq!(
        curl_read(PLAIN_CURL).whole(),
        "curl with intake-read-token from vault sentry as SENTRY_TOKEN env, \
         and run by its own name without it"
    );
}

#[test]
fn a_non_boolean_plain_is_refused_when_the_charter_loads() {
    let (tools, refused) = read(&PLAIN_CURL.replace("plain = true", "plain = \"yes\""));
    assert!(tools.is_empty(), "{tools:?}");
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(
        refused[0].contains("plain is not true or false"),
        "{refused:?}"
    );
}

#[test]
fn a_line_that_cannot_run_plain_is_refused_with_plain() {
    for line in [
        r#"tools = { shop = { vault = "qa", browser = "https://shop.example.test/login",
            key = "password", plain = true } }"#,
        r#"tools = { curl = { vault = "v", key = "k", as = "T env",
            host = "github.example.test", plain = true } }"#,
    ] {
        let (tools, refused) = read(line);
        assert!(tools.is_empty(), "{line}: {tools:?}");
        assert!(refused[0].contains("plain"), "{line}: {refused:?}");
    }
}

// ---- part of a tool's values (#6963) ---------------------------------------------------------

/// A call may leave out only a value marked `optional`, and hands at least one.
#[test]
fn a_brokered_run_may_leave_out_only_the_values_marked_optional() {
    let (mut tools, refused) = read(
        r#"tools = { curl = { vault = "logs", values = {
            ADDR = { key = "addr", as = "env" },
            READ = { key = "read", as = "env" },
            WRITE = { key = "write", as = "env", optional = true } } } }"#,
    );
    assert_eq!(refused, Vec::<String>::new());
    let tool = tools.pop().expect("one tool");
    assert_eq!(
        tool.whole(),
        "curl with \"addr\" as ADDR env, \"read\" as READ env and \"write\" as WRITE env \
         (optional) from vault logs"
    );
    let armed = vec![Ready {
        tool,
        program: PathBuf::from("/usr/bin/curl"),
    }];
    let ask = |env: &[&str]| {
        let env: Vec<String> = env.iter().map(|one| (*one).to_owned()).collect();
        let asking = super::Asked {
            vault: "logs",
            env: &env,
            file: &[],
            dotenv: &[],
            program: "curl",
        };
        super::declared(None, &armed, &[], "logs", &asking).map(|_| ())
    };
    assert_eq!(ask(&["ADDR=addr", "READ=read"]), Ok(()));
    assert_eq!(ask(&["ADDR=addr", "READ=read", "WRITE=write"]), Ok(()));
    for short in [&["READ=read"][..], &["ADDR=addr"], &["WRITE=write"], &[]] {
        let why = ask(short).expect_err("a required value is left out");
        assert!(
            why.contains("leaving out only what is marked optional"),
            "{why}"
        );
    }
}

#[test]
fn optional_on_a_tools_only_value_is_refused_when_the_charter_loads_and_says_why() {
    let (tools, refused) = read(
        r#"tools = { curl = { vault = "logs", values = {
            READ = { key = "read", as = "env", optional = true } } } }"#,
    );
    assert!(tools.is_empty(), "{tools:?}");
    assert!(
        refused[0].contains("values.READ.optional is true on the tool's only value")
            && refused[0].contains("leave optional out"),
        "{refused:?}"
    );

    let (tools, refused) = read(
        r#"tools = { curl = { vault = "logs", values = {
            READ = { key = "read", as = "env", optional = false } } } }"#,
    );
    assert_eq!(refused, Vec::<String>::new());
    assert_eq!(
        tools.len(),
        1,
        "optional = false on the only value is what it says"
    );
}

#[test]
fn a_non_boolean_optional_is_refused_when_the_charter_loads() {
    let (tools, refused) = read(
        r#"tools = { curl = { vault = "logs", values = {
            READ = { key = "read", as = "env", optional = "yes" } } } }"#,
    );
    assert!(tools.is_empty(), "{tools:?}");
    assert!(
        refused[0].contains("values.READ.optional is not true or false"),
        "{refused:?}"
    );
}
