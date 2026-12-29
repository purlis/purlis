// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Several named tools for one program** (#6966): a tool's key is its name, and `program`
//! names what it runs. Each name is its own line, Allow and caution, runs by its name with its
//! own values alone, and never shares a credential or a standing Allow with another name.

use std::path::{Path, PathBuf};

use super::super::persona::digest_of;
use super::super::policy::Locks;
use super::{Asked, Handed, Ready, Tool, caution, declared, keyed, resolve_beside, shim};

const HERE: &str = "sandbox.personas.steward";
const FILE: &str = "charter.toml";

fn read(text: &str) -> (Vec<Tool>, Vec<String>) {
    let value: toml::Value = toml::from_str(text).expect("TOML");
    let (tools, refused) = keyed(
        value.get("tools"),
        HERE,
        FILE,
        &["sandbox", "personas", "steward"],
    );
    (tools, refused.into_iter().map(|one| one.why).collect())
}

/// The issue's own pair: a read token and a write token, each on a curl of its own.
const SENTRY: &str = r#"tools = {
    sentry-read = { program = "curl", vault = "sentry", key = "intake-read-token", as = "SENTRY_TOKEN env" },
    sentry-write = { program = "curl", vault = "sentry", key = "intake-triage-token", as = "SENTRY_TOKEN env" } }"#;

fn sentry(name: &str, key: &str) -> Tool {
    Tool {
        program: Some("curl".to_owned()),
        ..Tool::one(name, "sentry", "SENTRY_TOKEN", Handed::Env, key)
    }
}

fn sentry_read() -> Tool {
    sentry("sentry-read", "intake-read-token")
}

fn sentry_write() -> Tool {
    sentry("sentry-write", "intake-triage-token")
}

#[test]
fn two_tools_with_one_program_and_different_credentials_are_read_each_by_its_name() {
    let (tools, refused) = read(SENTRY);
    assert_eq!(refused, Vec::<String>::new());
    assert_eq!(tools, [sentry_read(), sentry_write()]);
    for tool in &tools {
        assert_eq!(tool.program_name(), "curl", "{}", tool.name);
    }
}

#[test]
fn a_tool_without_program_runs_the_program_of_its_name_and_keeps_its_line_and_allow() {
    let (plain, refused) =
        read(r#"tools = { curl = { vault = "api", as = "API_TOKEN env", key = "api-token" } }"#);
    assert_eq!(refused, Vec::<String>::new());
    let (named_so, refused) = read(
        r#"tools = { curl = { program = "curl", vault = "api", as = "API_TOKEN env", key = "api-token" } }"#,
    );
    assert_eq!(refused, Vec::<String>::new());
    // Naming the program a tool's name already names changes nothing, the Allow included.
    assert_eq!(plain, named_so);
    assert_eq!(plain[0].program, None);
    assert_eq!(plain[0].program_name(), "curl");
    assert_eq!(
        plain[0].whole(),
        "curl with api-token from vault api as API_TOKEN env"
    );
    // The digest an Allow made before `program` was read is bound to (tests.rs pins it too).
    assert_eq!(
        digest_of(&[], &plain, false),
        "2a4a76e02cadfb54839e461f5a7fa833809de99504ec817e9bdc382a318ff7c7"
    );
}

#[test]
fn each_named_tool_is_its_own_line_naming_the_program_it_runs() {
    assert_eq!(
        sentry_read().whole(),
        "sentry-read (runs curl) with intake-read-token from vault sentry as SENTRY_TOKEN env"
    );
    assert_eq!(
        sentry_write().whole(),
        "sentry-write (runs curl) with intake-triage-token from vault sentry as SENTRY_TOKEN env"
    );
    assert_eq!(sentry_read().named(), "sentry-read (runs curl)");
    assert_eq!(
        Tool::one("kubectl", "d", "K", Handed::File, "k").named(),
        "kubectl"
    );
    // Each is a change of its own to what the persona's Allow is bound to.
    let both = digest_of(&[], &[sentry_read(), sentry_write()], false);
    let read_alone = digest_of(&[], &[sentry_read()], false);
    let write_alone = digest_of(&[], &[sentry_write()], false);
    assert_ne!(both, read_alone);
    assert_ne!(both, write_alone);
    assert_ne!(read_alone, write_alone);
    // So is the program a name runs, and the name a program runs under.
    let wget = Tool {
        program: Some("wget".to_owned()),
        ..sentry_read()
    };
    assert_ne!(digest_of(&[], &[wget], false), read_alone);
    let renamed = Tool {
        name: "sentry-get".to_owned(),
        ..sentry_read()
    };
    assert_ne!(digest_of(&[], &[renamed], false), read_alone);
}

#[test]
fn a_program_that_runs_whatever_it_is_told_or_is_no_plain_name_is_refused() {
    for program in [
        "bash",
        "env",
        "python3.12",
        "purlis",
        "/usr/bin/curl",
        "../curl",
        "",
    ] {
        let (tools, refused) = read(&format!(
            r#"tools = {{ fetch = {{ program = "{program}", vault = "api", as = "T env", key = "k" }} }}"#
        ));
        assert!(tools.is_empty(), "{program}: {tools:?}");
        assert_eq!(refused.len(), 1, "{program}: {refused:?}");
        assert!(
            refused[0].starts_with(&format!(
                "{HERE}.tools.fetch in {FILE} runs nothing: program"
            )),
            "{program}: {}",
            refused[0]
        );
    }
    let (tools, refused) =
        read(r#"tools = { fetch = { program = 7, vault = "api", as = "T env", key = "k" } }"#);
    assert!(tools.is_empty());
    assert!(
        refused[0].contains("program is not a program's name"),
        "{refused:?}"
    );
    // The name is still a shim's, first on the chat's PATH: never a shell's, whatever it runs.
    let (tools, refused) =
        read(r#"tools = { sh = { program = "curl", vault = "api", as = "T env", key = "k" } }"#);
    assert!(tools.is_empty());
    assert!(
        refused[0].contains("sh runs whatever it is told"),
        "{refused:?}"
    );
}

#[test]
fn program_is_refused_on_a_line_that_runs_no_program_or_a_forge_s() {
    for line in [
        r#"site = { program = "curl", vault = "web", browser = "https://example.com/login", key = "pass" }"#,
        r#"card = { program = "curl", vault = "web", fill = "https://shop.example.com", key = "card" }"#,
        r#"work = { program = "gh", vault = "web", as = "T env", key = "k" }"#,
        r#"work = { program = "glab", vault = "web", as = "T env", key = "k" }"#,
        r#"work = { program = "curl", vault = "web", as = "T env", key = "k", host = "github.example.com" }"#,
        // A forge's name is its program's: its host, token and guard go by the name.
        r#"gh = { program = "curl", vault = "web", as = "T env", key = "k" }"#,
        r#"GLAB = { program = "curl", vault = "web", as = "T env", key = "k" }"#,
    ] {
        let (tools, refused) = read(&format!("tools = {{ {line} }}"));
        assert!(tools.is_empty(), "{line}: {tools:?}");
        assert_eq!(refused.len(), 1, "{line}: {refused:?}");
    }
}

#[test]
fn two_names_for_one_program_never_share_a_credential() {
    let (tools, refused) = read(
        r#"tools = {
            sentry-a = { program = "curl", vault = "sentry", key = "intake-read-token", as = "A env" },
            sentry-b = { program = "curl", vault = "sentry", key = "intake-read-token", as = "B env" },
            kubectl = { vault = "devops", key = "kubeconfig", as = "KUBECONFIG file" } }"#,
    );
    // Both are left out, and each says which other name holds its key.
    assert_eq!(
        tools
            .iter()
            .map(|tool| tool.name.as_str())
            .collect::<Vec<_>>(),
        ["kubectl"]
    );
    assert_eq!(refused.len(), 2, "{refused:?}");
    assert!(refused[0].contains("tools.sentry-a"), "{refused:?}");
    assert!(refused[0].contains("sentry-b"), "{refused:?}");
    assert!(refused[1].contains("tools.sentry-b"), "{refused:?}");
    assert!(refused[1].contains("sentry-a"), "{refused:?}");
    // A tool named as its program is one of the names for it.
    let (tools, refused) = read(
        r#"tools = {
            curl = { vault = "sentry", key = "intake-read-token", as = "T env" },
            sentry = { program = "curl", vault = "sentry", values = {
                A = { key = "other", as = "env" }, B = { key = "intake-read-token", as = "env" } } } }"#,
    );
    assert!(tools.is_empty(), "{tools:?}");
    assert_eq!(refused.len(), 2, "{refused:?}");
    // The same key of another vault is another credential; another program is another matter.
    let (tools, refused) = read(
        r#"tools = {
            sentry-eu = { program = "curl", vault = "sentry-eu", key = "token", as = "T env" },
            sentry-us = { program = "curl", vault = "sentry-us", key = "token", as = "T env" },
            wget = { vault = "sentry-eu", key = "token", as = "T env" } }"#,
    );
    assert_eq!(refused, Vec::<String>::new());
    assert_eq!(tools.len(), 3);
}

fn armed() -> Vec<Ready> {
    [sentry_read(), sentry_write()]
        .into_iter()
        .map(|tool| Ready {
            tool,
            program: PathBuf::from("/usr/bin/curl"),
        })
        .collect()
}

fn run<'a>(armed: &'a [Ready], program: &str, env: &[&str]) -> Result<&'a Ready, String> {
    let env: Vec<String> = env.iter().map(|one| (*one).to_owned()).collect();
    declared(
        None,
        armed,
        &[sentry_read(), sentry_write()],
        "steward",
        &Asked {
            vault: "sentry",
            env: &env,
            file: &[],
            dotenv: &[],
            program,
        },
    )
}

const READ: &str = "SENTRY_TOKEN=intake-read-token";
const WRITE: &str = "SENTRY_TOKEN=intake-triage-token";

#[test]
fn a_chat_runs_a_named_tool_by_its_name_with_its_own_values_alone() {
    let armed = armed();
    assert_eq!(
        run(&armed, "sentry-read", &[READ]).map(|one| &one.tool),
        Ok(&sentry_read())
    );
    assert_eq!(
        run(&armed, "sentry-write", &[WRITE]).map(|one| &one.tool),
        Ok(&sentry_write())
    );
    assert_eq!(
        run(&armed, "sentry-read", &[READ]).map(|one| &one.program),
        Ok(&PathBuf::from("/usr/bin/curl"))
    );
    // The other name's credential is never handed to a run of this one.
    let why = run(&armed, "sentry-read", &[WRITE]).expect_err("not its value");
    assert!(
        why.contains(
            "sentry-read is steward's tool sentry-read (runs curl) with intake-read-token"
        ),
        "{why}"
    );
    assert!(
        why.contains(
            "`purlis secret exec sentry --env SENTRY_TOKEN=intake-read-token -- sentry-read`"
        ),
        "{why}"
    );
    run(&armed, "sentry-write", &[READ]).expect_err("not its value");
    run(&armed, "sentry-read", &[READ, WRITE]).expect_err("not both");
}

#[test]
fn a_named_tool_s_shim_reaches_it_by_its_program_s_path_with_its_own_values() {
    let armed = armed();
    assert_eq!(
        run(&armed, "/usr/bin/curl", &[READ]).map(|one| one.tool.name.as_str()),
        Ok("sentry-read")
    );
    assert_eq!(
        run(&armed, "/usr/bin/curl", &[WRITE]).map(|one| one.tool.name.as_str()),
        Ok("sentry-write")
    );
    run(&armed, "/usr/bin/curl", &[READ, WRITE]).expect_err("no tool hands both");
    run(&armed, "/usr/bin/curl", &[]).expect_err("no value");
}

#[test]
fn the_program_s_bare_name_is_no_named_tool_and_says_which_names_run_it() {
    let armed = armed();
    let why = run(&armed, "curl", &[READ]).expect_err("curl is no tool's name");
    assert!(why.contains("sentry-read"), "{why}");
    assert!(why.contains("sentry-write"), "{why}");
    assert!(why.contains("by its name"), "{why}");
    assert!(!why.contains("Declare it"), "{why}");
}

#[test]
fn a_program_a_named_tool_runs_is_declared_and_its_args_hold_for_any_grant() {
    let listed = [sentry_read()];
    assert!(super::is_declared(&[], &listed, "curl"));
    assert!(super::is_declared(&[], &listed, "/usr/bin/curl"));
    assert!(super::is_declared(&[], &listed, "sentry-read"));
    assert!(!super::is_declared(&[], &listed, "wget"));
    assert!(!super::limits_its_arguments(&listed, "curl"));
    let narrowed = [Tool {
        args: Some(vec!["-sS".to_owned()]),
        ..sentry_read()
    }];
    assert!(super::limits_its_arguments(&narrowed, "curl"));
    assert!(super::limits_its_arguments(&narrowed, "sentry-read"));
}

#[test]
fn a_named_tool_s_shim_is_named_after_it_and_runs_its_program() {
    let base = tempfile::tempdir().expect("a folder").keep();
    let root = base.join("project");
    let system = base.join("system");
    std::fs::create_dir_all(&system).expect("dir");
    let curl = system.join("curl");
    std::fs::write(&curl, "#!/bin/sh\n").expect("written");
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&curl, std::fs::Permissions::from_mode(0o755)).expect("mode");
    }
    let resolved = resolve_beside(
        &root,
        "steward",
        &[sentry_read(), sentry_write()],
        &Locks::none(),
        std::slice::from_ref(&system),
        &[],
        &[],
    )
    .expect("tools");
    assert_eq!(resolved.left, Vec::<String>::new());
    assert_eq!(resolved.ready.len(), 2);
    // As its links resolve: the temporary folder may itself be a link (macOS's `/var`).
    let real = resolved.ready[0].program.clone();
    assert_eq!(real.file_name(), curl.file_name());
    let written = resolved
        .write(Path::new("/x/purlis"))
        .expect("written")
        .expect("two ready");
    for (name, key) in [
        ("sentry-read", "intake-read-token"),
        ("sentry-write", "intake-triage-token"),
    ] {
        let text = std::fs::read_to_string(written.bin.join(name)).expect("its shim");
        assert!(text.contains(&format!("'SENTRY_TOKEN={key}'")), "{text}");
        assert!(text.contains(&format!("'{}'", real.display())), "{text}");
        // Its program starts under its own name, never the tool's.
        assert!(!text.contains("argv0"), "{text}");
    }
    assert!(
        !written.bin.join("curl").exists(),
        "no shim of the program's name"
    );
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn a_named_tool_starts_its_program_under_the_program_s_name_never_its_own() {
    let text = shim(
        Path::new("/purlis"),
        "devops",
        &Ready {
            tool: Tool {
                program: Some("unxz".to_owned()),
                ..Tool::one("logs-unpack", "devops", "T", Handed::Env, "TOKEN")
            },
            program: PathBuf::from("/opt/homebrew/Cellar/xz/5.8.4/bin/xz"),
        },
    );
    assert!(text.contains("'--argv0' 'unxz'"), "{text}");
    assert!(!text.contains("'logs-unpack' '--'"), "{text}");
}

#[test]
fn a_named_tool_s_caution_is_judged_by_its_program_and_names_both() {
    assert_eq!(
        caution(&sentry_read(), &[]).as_deref(),
        Some(
            "sentry-read (runs curl) can show the values it is handed in the chat's output; \
             allow it only for a persona you trust with them."
        )
    );
    let unpack = Tool {
        program: Some("kubectl".to_owned()),
        ..Tool::one("cluster", "devops", "K", Handed::File, "k")
    };
    assert_eq!(caution(&unpack, &[]), None);
}

#[test]
fn a_standing_allow_on_a_pool_is_never_inherited_by_another_name_or_program() {
    use crate::poollogins::{Bound, OptIns, ToolStanding, ToolUse, declaration_digest};
    let project = tempfile::tempdir().expect("a folder");
    let then = Bound {
        pool: "ci".into(),
        definition: "d1".into(),
        image: "i1".into(),
        runner: "01JB0RUNNER0000000000000000".into(),
        runner_key: "ab".repeat(32),
        runner_image: "i1".into(),
        pod: String::new(),
        engine: "this machine's Docker (/var/run/docker.sock)".into(),
        marked: false,
    };
    let digests: Vec<String> = [sentry_read(), sentry_write()]
        .iter()
        .map(declaration_digest)
        .collect();
    let used = |tool: &'static str, declared: &str| -> (String, String) {
        (tool.to_owned(), declared.to_owned())
    };
    let opt_ins = OptIns::default();
    let read = used("sentry-read", &digests[0]);
    let use_of = |(tool, declared): &(String, String)| -> ToolStanding {
        opt_ins.tool_standing(
            &ToolUse {
                project: project.path(),
                persona: "steward",
                tool,
                vault: "sentry",
                declared,
            },
            &then,
        )
    };
    let _held_for_this_run = opt_ins.allow_tool(
        &ToolUse {
            project: project.path(),
            persona: "steward",
            tool: &read.0,
            vault: "sentry",
            declared: &read.1,
        },
        then.clone(),
        7,
    );
    assert_eq!(use_of(&read), ToolStanding::Allowed { at: 7 });
    // The other name for the same program asks.
    assert_eq!(
        use_of(&used("sentry-write", &digests[1])),
        ToolStanding::Unasked
    );
    // A line renamed to take this name's place is no Allow of it: a rename of sentry-write to
    // sentry-read, or a change of the program it runs, changes what its Allow was bound to.
    let renamed = Tool {
        name: "sentry-read".to_owned(),
        ..sentry_write()
    };
    let reprogrammed = Tool {
        program: Some("wget".to_owned()),
        ..sentry_read()
    };
    let named_as_its_program = Tool {
        program: None,
        name: "curl".to_owned(),
        ..sentry_read()
    };
    for (tool, changed) in [
        (renamed, true),
        (reprogrammed, true),
        (named_as_its_program, false),
    ] {
        let standing = use_of(&(tool.name.clone(), declaration_digest(&tool)));
        if changed {
            assert!(
                matches!(&standing, ToolStanding::Changed { changed, .. } if !changed.is_empty()),
                "{}: {standing:?}",
                tool.whole()
            );
        } else {
            assert_eq!(standing, ToolStanding::Unasked, "{}", tool.whole());
        }
    }
}

#[test]
fn a_program_spelled_in_another_case_is_the_same_program_and_shares_no_credential() {
    let (tools, refused) = read(
        r#"tools = {
            ro = { program = "curl", vault = "s", key = "tok", as = "T env", args = ["-sS"] },
            rw = { program = "Curl", vault = "s", key = "tok", as = "T env" } }"#,
    );
    assert!(tools.is_empty(), "{tools:?}");
    assert_eq!(refused.len(), 2, "{refused:?}");
}

/// A program file in a folder of its own under `base`, and the folder.
fn program_in(base: &Path, name: &str) -> (PathBuf, PathBuf) {
    use std::os::unix::fs::PermissionsExt;
    let system = base.join("system");
    std::fs::create_dir_all(&system).expect("dir");
    let program = system.join(name);
    std::fs::write(&program, "#!/bin/sh\n").expect("written");
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).expect("mode");
    (system, program)
}

fn holding(name: &str, program: &str, key: &str) -> Tool {
    Tool {
        program: Some(program.to_owned()),
        ..Tool::one(name, "s", "T", Handed::Env, key)
    }
}

#[test]
fn two_names_whose_programs_are_one_file_through_a_link_are_neither_armed() {
    let base = tempfile::tempdir().expect("a folder").keep();
    let (system, curl) = program_in(&base, "curl");
    std::os::unix::fs::symlink(&curl, system.join("kurl")).expect("a link");
    let tools = [
        holding("ro", "curl", "tok"),
        holding("rw", "kurl", "tok"),
        holding("other", "kurl", "another-key"),
    ];
    let resolved = resolve_beside(
        &base.join("project"),
        "steward",
        &tools,
        &Locks::none(),
        std::slice::from_ref(&system),
        &[],
        &[],
    )
    .expect("tools");
    let ready: Vec<&str> = resolved
        .ready
        .iter()
        .map(|one| one.tool.name.as_str())
        .collect();
    // Neither is taken by the order it is written in; a key of its own is another credential.
    assert_eq!(ready, ["other"], "{:?}", resolved.left);
    assert_eq!(resolved.left.len(), 2, "{:?}", resolved.left);
    assert!(
        resolved.left[0].starts_with("steward's tool ro runs nothing: rw runs the same program"),
        "{:?}",
        resolved.left
    );
    assert!(
        resolved.left[1].starts_with("steward's tool rw runs nothing: ro runs the same program"),
        "{:?}",
        resolved.left
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// A run from vault `s` handing `env`, of `program`.
fn asked<'a>(env: &'a [String], program: &'a str) -> Asked<'a> {
    Asked {
        vault: "s",
        env,
        file: &[],
        dotenv: &[],
        program,
    }
}

#[test]
fn a_run_that_several_armed_names_would_take_runs_none_of_them() {
    let armed: Vec<Ready> = [holding("ro", "curl", "tok"), holding("rw", "curl", "tok")]
        .into_iter()
        .map(|tool| Ready {
            tool,
            program: PathBuf::from("/usr/bin/curl"),
        })
        .collect();
    let env = ["T=tok".to_owned()];
    let listed: Vec<Tool> = armed.iter().map(|one| one.tool.clone()).collect();
    let why = declared(
        None,
        &armed,
        &listed,
        "steward",
        &asked(&env, "/usr/bin/curl"),
    )
    .expect_err("never the first by its order");
    assert!(why.contains("ro and rw"), "{why}");
    assert!(why.contains("nothing ran"), "{why}");
    // By its name, the run is that name's.
    assert_eq!(
        declared(None, &armed, &listed, "steward", &asked(&env, "rw"))
            .map(|one| one.tool.name.as_str()),
        Ok("rw")
    );
}

#[test]
fn a_named_tool_found_to_run_whatever_it_is_told_names_that_program() {
    let base = tempfile::tempdir().expect("a folder").keep();
    let (system, _) = program_in(&base, "bash");
    std::os::unix::fs::symlink(system.join("bash"), system.join("curl")).expect("a link");
    let why = super::refused_program(&sentry_read(), &system.join("curl")).expect("refused");
    assert!(why.starts_with("bash runs whatever it is told"), "{why}");
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn on_a_runner_a_named_tool_s_absent_program_is_named_and_never_looked_for_by_the_name() {
    let base = tempfile::tempdir().expect("a folder").keep();
    let empty = base.join("empty");
    std::fs::create_dir_all(&empty).expect("dir");
    let mut resolved = resolve_beside(
        &base.join("project"),
        "steward",
        &[sentry_read()],
        &Locks::none(),
        std::slice::from_ref(&empty),
        &[],
        &[],
    )
    .expect("tools");
    assert_eq!(resolved.absent, ["sentry-read"]);
    // Nobody allowed it either: an unnamed tool's shim would pass on to a later program.
    resolved.unallowed = resolved.absent.clone();
    resolved.refuse_what_is_absent(Some("team/runner"));
    let (name, said) = &resolved.refusing[0];
    assert_eq!(name, "sentry-read");
    assert!(
        said.starts_with(
            "sentry-read (runs curl) is steward's tool, and this pool's image, team/runner, has \
             no curl, so nothing ran. Add curl to the pool's image"
        ),
        "{said}"
    );
    assert!(said.contains("allowed on the desktop"), "{said}");
    let written = resolved
        .write(Path::new("/x/purlis"))
        .expect("written")
        .expect("one refusing");
    let shim = std::fs::read_to_string(written.bin.join("sentry-read")).expect("its shim");
    assert!(!shim.contains("PATH"), "{shim}");
    assert!(shim.contains("exit 127"), "{shim}");
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn two_tool_names_that_differ_only_in_case_are_both_refused() {
    // #9986: their shims would be one file on a volume that ignores case, as macOS's does.
    let (tools, refused) = read(
        r#"tools = {
            Curl = { vault = "sentry", key = "read", as = "T env" },
            curl = { vault = "devops", key = "write", as = "T env" },
            sentry-read = { program = "curl", vault = "sentry", key = "other", as = "T env" } }"#,
    );
    assert_eq!(
        tools
            .iter()
            .map(|tool| tool.name.as_str())
            .collect::<Vec<_>>(),
        ["sentry-read"]
    );
    assert_eq!(refused.len(), 2, "{refused:?}");
    for (name, other) in [("Curl", "curl"), ("curl", "Curl")] {
        assert!(
            refused.iter().any(|why| {
                why.contains(&format!("tools.{name} in charter.toml runs nothing"))
                    && why.contains(&format!("differs only in case from {other},"))
            }),
            "{name}: {refused:?}"
        );
    }
    // Named tools too, whatever program each runs.
    let (tools, refused) = read(
        r#"tools = {
            Sentry-Read = { program = "curl", vault = "sentry", key = "read", as = "T env" },
            sentry-read = { program = "wget", vault = "devops", key = "read", as = "T env" } }"#,
    );
    assert!(tools.is_empty(), "{tools:?}");
    assert_eq!(refused.len(), 2, "{refused:?}");
    // A name refused for its own fault writes no shim, so the other is read.
    let (tools, refused) = read(
        r#"tools = {
            Curl = { vault = "sentry", key = "read" },
            curl = { vault = "devops", key = "write", as = "T env" } }"#,
    );
    assert_eq!(tools.len(), 1, "{refused:?}");
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(refused[0].contains("does not say as what"), "{refused:?}");
}

#[test]
fn a_named_tool_that_takes_the_name_of_a_program_purlis_knows_says_so_beside_its_allow() {
    // #9986: `git (runs curl)` stays a tool, and its Allow says what `git` now runs.
    let (tools, refused) = read(
        r#"tools = { git = { program = "curl", vault = "sentry", key = "read", as = "T env" } }"#,
    );
    assert_eq!(refused, Vec::<String>::new());
    assert_eq!(tools.len(), 1, "not refused: the person declared it");
    assert_eq!(
        caution(&tools[0], &[]).as_deref(),
        Some(
            "git (runs curl) can show the values it is handed in the chat's output; allow it only \
             for a persona you trust with them. git (runs curl) takes the name of the program \
             git, so git in this persona's chats runs curl instead; allow it only if you meant \
             that."
        )
    );
    // A name purlis knows over a program it says nothing of: that sentence alone.
    for name in ["npm", "npx", "cargo", "make", "NPM"] {
        let tool = Tool {
            program: Some("kubectl".to_owned()),
            ..Tool::one(name, "devops", "K", Handed::File, "k")
        };
        assert_eq!(
            caution(&tool, &[]),
            Some(format!(
                "{name} (runs kubectl) takes the name of the program {name}, so {name} in this \
                 persona's chats runs kubectl instead; allow it only if you meant that."
            )),
            "{name}"
        );
    }
    // A name of its own, a name that is only a form of a known one, or its own program: nothing.
    for (name, program) in [
        ("cluster", Some("kubectl")),
        ("logs-make", Some("kubectl")),
        ("git2", Some("kubectl")),
        ("npm", Some("NPM")),
        ("npm", None),
    ] {
        let tool = Tool {
            program: program.map(str::to_owned),
            ..Tool::one(name, "devops", "K", Handed::File, "k")
        };
        assert_eq!(caution(&tool, &[]), None, "{name} runs {program:?}");
    }
}
