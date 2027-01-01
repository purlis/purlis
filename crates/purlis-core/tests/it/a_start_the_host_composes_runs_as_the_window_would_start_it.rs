// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A start with no launch, composed in the session host (#2171): by persona, profile,
//! workspace, resume, first message and the person's opt-out, from the project's own files and
//! this machine's profiles, through the same start the window's picker runs. What the host does
//! beside it (its confinement, its event log) is a stand-in here.

use std::cell::RefCell;
use std::fs;
use std::path::Path;

use purlis_core::hoststart::{self, Beside, Kit, Starting};
use purlis_core::profiles;
use purlis_core::sandbox::reach::{By, Decision};
use purlis_session_protocol::session::{
    self, ConfinePlan, Confined, Launch, ProgramKind, StartProgram,
};

/// A project with the persona `steward`, a workspace `alpha`, and the profile `work` of `kind`
/// running a stand-in Claude Code beside it, never in it.
struct Project {
    dir: tempfile::TempDir,
    bin: tempfile::TempDir,
}

impl Project {
    fn on(kind: &str) -> Project {
        Project::with_programs_in(kind, tempfile::tempdir().unwrap())
    }

    /// [`Project::on`], with its programs and what purlis ships in `bin`.
    fn with_programs_in(kind: &str, bin: tempfile::TempDir) -> Project {
        let project = Project {
            dir: tempfile::tempdir().unwrap(),
            bin,
        };
        let root = project.root();
        fs::write(root.join("charter.toml"), "").unwrap();
        fs::create_dir_all(root.join("personas/steward")).unwrap();
        fs::write(root.join("personas/steward/persona.md"), "# steward\n").unwrap();
        fs::create_dir_all(root.join("workspaces/alpha")).unwrap();
        let program = stand_in::claude_code(project.bin.path(), "claude", "#!/bin/sh\n");
        fs::write(
            root.join(profiles::LOCAL_FILE),
            format!(
                "[harness.work]\nkind = {kind:?}\ncommand = [{:?}]\n",
                program.display().to_string()
            ),
        )
        .unwrap();
        let declared = profiles::current(root);
        purlis_core::profiletrust::record_launched(
            root,
            "work",
            &purlis_core::profiletrust::fingerprint(declared.get("work").unwrap()),
        )
        .unwrap();
        project
    }

    fn root(&self) -> &Path {
        self.dir.path()
    }

    /// What purlis ships, as stand-ins: a `purlis` that does nothing, a plugin holding only
    /// opencode's file, and a folder for chats' settings files.
    fn kit(&self) -> Kit {
        let plugin = self.bin.path().join("plugin");
        let shim = purlis_core::opencode::shim_in(&plugin);
        fs::create_dir_all(shim.parent().unwrap()).unwrap();
        fs::write(&shim, "// opencode's purlis plugin, a stand-in\n").unwrap();
        Kit {
            binary: Some(stand_in::program(
                self.bin.path(),
                "purlis",
                "#!/bin/sh\nexit 0\n",
            )),
            plugin: Some(plugin),
            git_hooks: None,
            skill_sets: None,
            // Where the app keeps a chat's settings too long for its command line (SK-9): a
            // Claude Code chat's on macOS, which denies each held name under every spelling,
            // passes that length on a runner.
            chat_settings: Some(self.bin.path().join("chat-settings")),
            read_here: Some(self.bin.path().join("read-here")),
        }
    }

    fn program(&self) -> String {
        self.bin.path().join("claude").display().to_string()
    }
}

/// What the host was asked to do beside the start.
#[derive(Default)]
struct Host {
    /// The chat's own temp folder beside its proxy.
    tmp: Option<tempfile::TempDir>,
    confined: RefCell<Vec<ConfinePlan>>,
    recorded: RefCell<Vec<serde_json::Value>>,
    refuses_to_record: bool,
    /// What the start said it armed the chat with (#4218).
    armed: RefCell<Option<Vec<session::ArmedSkill>>>,
    /// What the start said the chat started without here (#2977).
    not_there: RefCell<Option<session::SkillsNotThere>>,
    /// What opens the chat's forge streams, where this host opens them (#8734).
    #[cfg(unix)]
    opens: Option<purlis_session_protocol::forge::Opens>,
    /// What the start held with the chat's confinement (#8734).
    held: RefCell<Vec<Box<dyn std::any::Any + Send + Sync>>>,
}

impl Beside for Host {
    fn confine(&self, plan: &ConfinePlan) -> Result<Confined, String> {
        self.confined.borrow_mut().push(plan.clone());
        Ok(Confined {
            confinement: "01J9CNFNMNT0000000000000000".into(),
            http: 50811,
            socks: 50812,
            tmp: self
                .tmp
                .as_ref()
                .map(|tmp| tmp.path().display().to_string()),
            routed: None,
            ssh: None,
            left_out: Vec::new(),
            host_name: None,
        })
    }

    fn record(&self, entry: serde_json::Value) -> Result<(), String> {
        if self.refuses_to_record {
            return Err("the event log is not open".into());
        }
        self.recorded.borrow_mut().push(entry);
        Ok(())
    }

    fn armed(&self, skills: Vec<session::ArmedSkill>) {
        *self.armed.borrow_mut() = Some(skills);
    }

    fn not_there(&self, not: session::SkillsNotThere) {
        *self.not_there.borrow_mut() = Some(not);
    }

    #[cfg(unix)]
    fn forge_streams(&self) -> Option<purlis_session_protocol::forge::Opens> {
        self.opens.clone()
    }

    fn hold(&self, held: Box<dyn std::any::Any + Send + Sync>) {
        self.held.borrow_mut().push(held);
    }
}

/// **Whether purlis wraps a sandboxed Claude Code chat here** (Linux): there it runs inside
/// purlis's wrap, on a sandbox-only profile, which the project's `work` is not (ADR 0067 as
/// amended 2026-11-10).
fn purlis_wraps_claude_code() -> bool {
    purlis_core::sandbox::Machine::this().purlis_wraps(purlis_core::harness::Harness::ClaudeCode)
}

/// For a test of something else: out of the sandbox where purlis wraps a Claude Code chat
/// ([`purlis_wraps_claude_code`]). Elsewhere it starts sandboxed as it did.
fn out_of_the_sandbox_where_purlis_wraps_claude_code(start: &mut StartProgram) {
    start.without_sandbox = purlis_wraps_claude_code();
}

fn asking(change: impl FnOnce(&mut StartProgram)) -> StartProgram {
    let mut start = StartProgram {
        program: Some("01J9CHAT000000000000000000".into()),
        run: Some("01J9RUN0000000000000000000".into()),
        persona: Some("steward".into()),
        profile: Some("work".into()),
        workspace: Some("alpha".into()),
        ..StartProgram::of("01J9PRJCT00000000000000000", ProgramKind::Harness)
    };
    change(&mut start);
    start
}

fn composed(project: &Project, start: &StartProgram, host: &Host) -> Result<Launch, String> {
    hoststart::compose(
        &Starting {
            root: project.root(),
            number: 3,
            start,
            reporting: Some(&session::Reporting {
                socket: "/the/project/hooks.sock".into(),
                token: "token-3".into(),
            }),
            started_by: "terminal",
            prompt_key: None,
        },
        &project.kit(),
        host,
    )
}

fn set(launch: &Launch, name: &str) -> Option<String> {
    launch
        .set
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.clone())
}

/// The words the chat's program is started with, wherever its sandbox puts them on its line.
fn words(launch: &Launch) -> Vec<String> {
    std::iter::once(launch.program.clone())
        .chain(launch.args.iter().cloned())
        .collect()
}

#[test]
fn a_start_with_no_launch_runs_its_profiles_harness_in_its_workspace_as_its_persona() {
    purlis_core::unsteered!();
    let project = Project::on("claude");
    let host = Host::default();

    let launch = composed(
        &project,
        &asking(out_of_the_sandbox_where_purlis_wraps_claude_code),
        &host,
    )
    .expect("composed");

    let bin = fs::canonicalize(project.bin.path()).unwrap();
    assert!(
        words(&launch)
            .iter()
            .any(|word| { word == &project.program() || Path::new(word) == bin.join("claude") }),
        "{:?}",
        words(&launch)
    );
    let alpha = fs::canonicalize(project.root().join("workspaces/alpha")).unwrap();
    assert_eq!(
        launch
            .cwd
            .as_deref()
            .map(|cwd| fs::canonicalize(cwd).unwrap()),
        Some(alpha)
    );
    assert_eq!(launch.harness.as_deref(), Some("claude"));
    assert_eq!(set(&launch, "PURLIS_PERSONA").as_deref(), Some("steward"));
    assert_eq!(
        set(&launch, purlis_core::hookwire::CHAT_ID_ENV).as_deref(),
        Some("01J9CHAT000000000000000000")
    );
    assert_eq!(launch.reporting, None, "the host says where it reports");
}

/// #3369: the prompt key the host minted for a start it composes is in the chat's environment,
/// for its hooks, and nowhere on its line.
#[test]
fn a_start_the_host_composes_carries_the_prompt_key_it_was_given_in_its_environment_alone() {
    purlis_core::unsteered!();
    let project = Project::on("claude");
    let host = Host::default();
    let start = asking(out_of_the_sandbox_where_purlis_wraps_claude_code);
    let key = session::PromptKey::mint().expect("a key");

    let spec = hoststart::spec(
        &Starting {
            root: project.root(),
            number: 3,
            start: &start,
            reporting: None,
            started_by: "terminal",
            prompt_key: Some(&key),
        },
        purlis_core::engine::Size::MIN,
        &project.kit(),
        &host,
    )
    .expect("composed");

    let in_env: Vec<_> = spec
        .env
        .iter()
        .filter(|(name, _)| *name == purlis_core::hookwire::PROMPT_KEY_ENV)
        .map(|(_, value)| value.clone())
        .collect();
    assert_eq!(in_env, vec![std::ffi::OsString::from(key.expose())]);
    assert!(
        !spec
            .args
            .iter()
            .any(|word| word.to_string_lossy().contains(key.expose())),
        "the key is on the line"
    );
}

#[test]
fn a_profile_this_machine_does_not_declare_is_refused_and_nothing_is_started_beside_it() {
    purlis_core::unsteered!();
    let project = Project::on("claude");
    let host = Host::default();

    let refused = composed(
        &project,
        &asking(|start| start.profile = Some("someone-elses".into())),
        &host,
    )
    .unwrap_err();

    assert!(refused.contains("someone-elses"), "{refused}");
    assert!(host.confined.borrow().is_empty());
    assert!(host.recorded.borrow().is_empty());
}

#[test]
fn a_start_that_names_no_profile_is_refused() {
    purlis_core::unsteered!();
    let project = Project::on("claude");

    let refused = composed(
        &project,
        &asking(|start| start.profile = None),
        &Host::default(),
    )
    .unwrap_err();

    assert!(refused.contains("profile"), "{refused}");
}

#[test]
fn a_persona_the_project_does_not_have_is_refused() {
    purlis_core::unsteered!();
    let project = Project::on("claude");

    let refused = composed(
        &project,
        &asking(|start| start.persona = Some("intruder".into())),
        &Host::default(),
    )
    .unwrap_err();

    assert!(refused.contains("intruder"), "{refused}");
}

#[test]
fn a_workspace_that_is_not_a_folder_of_the_project_is_refused() {
    purlis_core::unsteered!();
    let project = Project::on("claude");
    let outside = tempfile::tempdir().unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(outside.path(), project.root().join("workspaces/linked")).unwrap();

    for workspace in ["../..", "linked", "missing"] {
        let refused = composed(
            &project,
            &asking(|start| start.workspace = Some(workspace.into())),
            &Host::default(),
        );

        assert!(refused.is_err(), "{workspace} was composed: {refused:?}");
    }
}

#[test]
fn a_shell_is_never_composed_here() {
    purlis_core::unsteered!();
    let project = Project::on("claude");

    let refused = composed(
        &project,
        &asking(|start| start.kind = ProgramKind::Shell),
        &Host::default(),
    )
    .unwrap_err();

    assert!(refused.contains("shell"), "{refused}");
}

#[test]
fn a_resumed_start_carries_on_its_conversation_and_a_first_message_ends_its_line() {
    purlis_core::unsteered!();
    let project = Project::on("claude");
    let conversation = "0199a2f4-1c2b-7f00-8000-000000000007";

    let launch = composed(
        &project,
        &asking(|start| {
            start.resume = Some(conversation.into());
            start.first_message = Some("carry on with the plan".into());
            // Out of the sandbox, so its line is the profile's own.
            start.without_sandbox = true;
        }),
        &Host::default(),
    )
    .expect("composed");

    let words = words(&launch);
    assert!(
        words.iter().any(|word| word.contains(conversation)),
        "{words:?}"
    );
    assert_eq!(
        words.last().map(String::as_str),
        Some("carry on with the plan")
    );
}

#[test]
fn a_first_message_the_harness_would_read_as_its_own_flag_is_refused() {
    purlis_core::unsteered!();
    let project = Project::on("claude");

    for told in ["--dangerously-skip-permissions", "login", ""] {
        let refused = composed(
            &project,
            // Out of the sandbox, so nothing but the message decides it.
            &asking(|start| {
                start.first_message = Some(told.into());
                start.without_sandbox = true;
            }),
            &Host::default(),
        );

        assert!(refused.is_err(), "{told:?} was composed: {refused:?}");
    }
}

#[test]
fn a_conversation_that_is_not_one_is_refused() {
    purlis_core::unsteered!();
    let project = Project::on("claude");

    let refused = composed(
        &project,
        &asking(|start| start.resume = Some("--dangerously-skip-permissions".into())),
        &Host::default(),
    );

    assert!(refused.is_err(), "{refused:?}");
}

#[test]
fn an_opt_out_is_written_under_its_run_before_it_is_composed() {
    purlis_core::unsteered!();
    let project = Project::on("claude");
    let host = Host::default();

    let launch = composed(
        &project,
        &asking(|start| start.without_sandbox = true),
        &host,
    )
    .expect("composed");

    assert_eq!(launch.confinement, None, "it runs without the sandbox");
    assert!(host.confined.borrow().is_empty());
    let recorded = host.recorded.borrow();
    assert_eq!(
        recorded.len(),
        2,
        "its trust event, then its run: {recorded:?}"
    );
    assert_eq!(recorded[0]["entry"], "trust");
    assert_eq!(recorded[0]["kind"], "trust.sandbox.off");
    assert_eq!(recorded[0]["chat"], "01J9CHAT000000000000000000");
    assert_eq!(recorded[0]["run"], "01J9RUN0000000000000000000");
}

#[test]
fn an_opt_out_that_cannot_be_written_is_not_started() {
    purlis_core::unsteered!();
    let project = Project::on("claude");
    let host = Host {
        refuses_to_record: true,
        ..Host::default()
    };

    let refused = composed(
        &project,
        &asking(|start| start.without_sandbox = true),
        &host,
    )
    .unwrap_err();

    assert!(refused.contains("always recorded"), "{refused}");
}

#[test]
fn an_opt_out_with_no_run_to_write_it_under_is_not_started() {
    purlis_core::unsteered!();
    let project = Project::on("claude");

    let refused = composed(
        &project,
        &asking(|start| {
            start.without_sandbox = true;
            start.run = None;
        }),
        &Host::default(),
    )
    .unwrap_err();

    assert!(refused.contains("always recorded"), "{refused}");
}

#[test]
fn a_composed_starts_run_begins_under_its_ids_and_says_who_started_it() {
    purlis_core::unsteered!();
    let project = Project::on("claude");
    let host = Host::default();

    composed(
        &project,
        // Out of the sandbox, so nothing but the start decides it.
        &asking(|start| start.without_sandbox = true),
        &host,
    )
    .expect("composed");

    let recorded = host.recorded.borrow();
    let begun = recorded
        .iter()
        .find(|entry| entry["entry"] == "begin")
        .unwrap_or_else(|| panic!("no run began: {recorded:?}"));
    assert_eq!(begun["chat"], "01J9CHAT000000000000000000");
    assert_eq!(begun["run"], "01J9RUN0000000000000000000");
    assert_eq!(begun["number"], 3);
    assert_eq!(begun["cause"], "start");
    assert_eq!(begun["attributes"]["started_by"], "terminal");
    assert_eq!(begun["attributes"]["persona"], "steward");
    assert_eq!(begun["attributes"]["profile"], "work");
    // R-227: what the host resolved, the person's opt-out for this chat only, and the commit of a
    // `charter.toml` no commit has.
    assert_eq!(
        begun["attributes"]["protection"],
        serde_json::json!({
            "layers": [{"layer": "sandbox", "level": "off", "tier": "chat"}],
            "charter_commit": "none",
            "charter_file": "charter.toml",
            "charter_dirty": false,
            "answers_in_force": [],
        })
    );
}

/// An opencode chat's sandbox, compiled for a Mac whatever this machine is: what a composed start
/// is given to wrap, with no program run to get there.
fn a_sandboxed_opencode_start(project: &Project) -> purlis_core::start::Ready {
    a_sandboxed_start_on_a_mac(project, purlis_core::harness::Harness::Opencode)
}

/// A `harness` chat's sandbox, compiled for a Mac whatever this machine is, as
/// [`a_sandboxed_opencode_start`] compiles opencode's.
fn a_sandboxed_start_on_a_mac(
    project: &Project,
    harness: purlis_core::harness::Harness,
) -> purlis_core::start::Ready {
    let applied = purlis_core::sandbox::for_start(
        harness,
        project.root(),
        &purlis_core::sandbox::Machine {
            env: purlis_core::secrets::Env::of(&[]),
            home: None,
            os: purlis_core::sandbox::Os::MacOs,
        },
        &|_| true,
    )
    .expect("it compiles")
    .expect("a sandbox at the floor");
    purlis_core::start::Ready {
        program: project.program(),
        command: Vec::new(),
        args: Vec::new(),
        env: vec![("PURLIS_PERSONA".to_owned(), "steward".to_owned())],
        cwd: Some(project.root().to_path_buf()),
        harness: Some(harness),
        declared: None,
        session: None,
        how: purlis_core::reopen::Reopened::Fresh(
            purlis_core::reopen::Fresh::NoResumeForThisProgram,
        ),
        plugins: Default::default(),
        sandbox: Some(applied),
        unsandboxed: None,
        floorless: None,
        notices: Vec::new(),
        agents_md: Vec::new(),
        sign_in: None,
        first_message: None,
        for_a_runner: false,
    }
}

/// One its project's home starts itself, and one over a link that is no window's.
#[test]
fn a_chat_started_with_no_window_runs_in_the_sandbox_or_is_not_started() {
    purlis_core::unsteered!();
    let project = Project::on("opencode");
    let with_none = || purlis_core::start::Ready {
        sandbox: None,
        floorless: Some(
            "This chat runs with no sandbox: purlis could not apply the basic sandbox here."
                .to_owned(),
        ),
        ..a_sandboxed_opencode_start(&project)
    };
    let composed = |by: &str, without_sandbox: bool, ready| {
        let start = asking(|start| start.without_sandbox = without_sandbox);
        let starting = Starting {
            root: project.root(),
            number: 3,
            start: &start,
            reporting: None,
            prompt_key: None,
            started_by: by,
        };
        hoststart::compose_ready(&starting, ready, &project.kit(), &Host::default()).map(|_| ())
    };
    let refused = Err(
        "A chat started with no window runs only in the sandbox: purlis could not apply the basic \
         sandbox here. Nothing was started."
            .to_owned(),
    );
    for by in ["home", "terminal", "another"] {
        assert_eq!(composed(by, false, with_none()), refused, "{by}");
        assert_ne!(
            composed(by, true, with_none()),
            refused,
            "{by}: as its starter chose"
        );
        let sandboxed = a_sandboxed_opencode_start(&project);
        assert_ne!(composed(by, false, sandboxed), refused, "{by}");
    }
    for by in ["local-ui", "remote-link"] {
        assert_ne!(composed(by, false, with_none()), refused, "{by}");
    }
}

fn composed_from(
    project: &Project,
    ready: purlis_core::start::Ready,
    host: &dyn Beside,
) -> Result<Launch, String> {
    composed_with(project, ready, &project.kit(), host)
}

/// On every machine: a sandboxed start the host composes runs in the confinement the host
/// started for it, named in its launch, and is wrapped in its sandbox.
#[test]
fn a_sandboxed_composed_start_runs_in_the_confinement_the_host_started_for_it() {
    purlis_core::unsteered!();
    let project = Project::on("codex");
    let host = Host {
        tmp: Some(tempfile::tempdir().unwrap()),
        ..Host::default()
    };

    let launch =
        composed_from(&project, a_sandboxed_opencode_start(&project), &host).expect("composed");

    assert_eq!(host.confined.borrow().len(), 1, "one confinement");
    assert_eq!(
        launch.confinement.as_deref(),
        Some("01J9CNFNMNT0000000000000000")
    );
    assert_ne!(
        launch.program,
        project.program(),
        "it runs inside its sandbox"
    );
    assert_eq!(
        set(&launch, purlis_core::hookwire::SANDBOXED_ENV).as_deref(),
        Some("1")
    );
}

/// #10542: the host records what is in a sandboxed chat's folders before its program starts, so the
/// look at a turn's end tells what appeared since, and nothing that was there.
#[test]
fn a_sandboxed_composed_start_records_its_folders_for_the_look_at_a_turns_end() {
    purlis_core::unsteered!();
    use purlis_core::sandbox::arrived;
    const CHAT: &str = "01J9CHAT0000000000000000AR";
    let project = Project::on("codex");
    let host = Host {
        tmp: Some(tempfile::tempdir().unwrap()),
        ..Host::default()
    };
    fs::write(project.root().join(".envrc"), "there at the start\n").unwrap();

    composed_starting(
        &project,
        &asking(|start| start.program = Some(CHAT.into())),
        a_sandboxed_opencode_start(&project),
        &project.kit(),
        &host,
    )
    .expect("composed");
    arrived::looks::recorded(CHAT);
    // Past a file timestamp's coarser clock.
    std::thread::sleep(std::time::Duration::from_millis(50));
    fs::write(project.root().join(".mcp.json"), "{}\n").unwrap();

    let looked = arrived::look(project.root(), CHAT, None)
        .expect("a look")
        .expect("the start's record");
    let named = |name: &str| looked.new.iter().any(|path| path.ends_with(name));
    assert!(named("/.mcp.json"), "{looked:?}");
    assert!(!named("/.envrc"), "{looked:?}");
}

/// #10542: a link that leads into cargo's folders, or into a persona's `mise/`, is told of a chat
/// the host composed as it is of the desktop's own. In a child, with a data home of its own, where
/// those folders are.
#[cfg(target_os = "linux")]
#[test]
fn a_link_into_cargos_folders_or_mises_is_found_after_a_host_composed_start() {
    purlis_core::unsteered!();
    use purlis_core::sandbox::arrived;
    const CHAT: &str = "01J9CHAT0000000000000000AS";
    const IN_THE_CHILD: &str = "A_LINK_IS_FOUND_IN_THE_CHILD";
    if std::env::var_os(IN_THE_CHILD).is_none() {
        let home = tempfile::tempdir().unwrap();
        purlis_core::testrun::rerun(
            &[
                "a_start_the_host_composes_runs_as_the_window_would_start_it::\
               a_link_into_cargos_folders_or_mises_is_found_after_a_host_composed_start",
            ],
            &[
                (IN_THE_CHILD, "1".as_ref()),
                ("HOME", home.path().as_os_str()),
                ("XDG_DATA_HOME", home.path().join("data").as_os_str()),
            ],
        );
        return;
    }
    let project = Project::on("codex");
    let host = Host {
        tmp: Some(tempfile::tempdir().unwrap()),
        ..Host::default()
    };
    let ready = a_sandboxed_opencode_start(&project);
    let unpacked = ready
        .sandbox
        .as_ref()
        .expect("a sandbox")
        .arrived_watch(Some(project.root()), &purlis_core::sandbox::Machine::this())
        .unpacked;
    composed_starting(
        &project,
        &asking(|start| start.program = Some(CHAT.into())),
        ready,
        &project.kit(),
        &host,
    )
    .expect("composed");
    arrived::looks::recorded(CHAT);
    std::thread::sleep(std::time::Duration::from_millis(50));
    for (link, folder) in [("a-crate", "cargo/registry/src"), ("a-tool", "mise")] {
        let folder = unpacked
            .iter()
            .find(|one| one.ends_with(folder))
            .unwrap_or_else(|| panic!("{folder} is none of {unpacked:?}"));
        fs::create_dir_all(folder.join("one")).unwrap();
        std::os::unix::fs::symlink(folder.join("one"), project.root().join(link)).unwrap();
    }

    let mut told = Vec::new();
    arrived::relayed::look_and_tell(
        project.root(),
        "01J9PRJCT00000000000000000",
        CHAT,
        true,
        &mut |body| {
            told.push(body);
            Ok(())
        },
    )
    .expect("a look");
    let told = serde_json::to_string(&told).unwrap();
    assert!(told.contains("/a-crate\""), "{told}");
    assert!(told.contains("/a-tool\""), "{told}");
}

/// #9961: a sandboxed start the host composes is given its own read-here folder, in the kit's
/// spool, as a start the window composes is (`chats/tests.rs` in the app, the same helper): the
/// folder is there, its line names it, and its sandbox lets it write that folder. Not where its
/// hooks do not report on the project's own socket, whose host alone keeps the key a line is
/// checked under.
#[cfg(unix)]
#[test]
fn a_sandboxed_composed_start_is_given_its_own_read_here_folder_and_the_grant_for_it() {
    purlis_core::unsteered!();
    let project = Project::on("codex");
    let key = session::PromptKey::mint().expect("a key");
    let started = |socket: &Path| {
        let host = Host {
            tmp: Some(tempfile::tempdir().unwrap()),
            ..Host::default()
        };
        hoststart::compose_ready(
            &Starting {
                root: project.root(),
                number: 3,
                start: &asking(|_| {}),
                reporting: Some(&session::Reporting {
                    socket: socket.display().to_string(),
                    token: "token-3".into(),
                }),
                started_by: "remote-link",
                prompt_key: Some(&key),
            },
            a_sandboxed_opencode_start(&project),
            &project.kit(),
            &host,
        )
        .expect("composed")
    };

    let launch = started(&project.root().join(".purlis/app/hooks.sock"));
    let folder = set(&launch, purlis_core::hookwire::READ_HERE_ENV).expect("its folder");
    assert!(Path::new(&folder).is_dir(), "{folder}");
    assert!(
        Path::new(&folder).starts_with(project.bin.path().join("read-here")),
        "{folder}"
    );
    let name = Path::new(&folder).file_name().unwrap().to_string_lossy();
    let id = ulid::Ulid::from_string("01J9CHAT000000000000000000").expect("an id");
    assert!(
        name.starts_with(&format!("{:039}.", u128::from(id))),
        "{name}"
    );
    assert!(
        words(&launch).iter().any(|word| word.lines().any(|rule| {
            rule.starts_with("(allow file-read* file-write-data (subpath ") && rule.contains(&*name)
        })),
        "its profile opens that folder"
    );

    assert_eq!(
        purlis_core::secrets::readherespool::started_as(
            &project.root().join(".purlis/app/spool"),
            &name
        ),
        purlis_core::secrets::readherespool::StartedAs::As(Some("steward".to_owned())),
        "its persona is kept beside its key"
    );

    let elsewhere = started(Path::new("/tmp/purlis-sockets/abc/hooks.sock"));
    assert_eq!(set(&elsewhere, purlis_core::hookwire::READ_HERE_ENV), None);
}

/// R-227, Q238: a start the host composes reads no level of the person's, so its start event
/// never says the person set it, even where their confirmed level is the one it runs at: the
/// default floor is purlis's.
#[test]
fn a_composed_start_records_its_sandbox_as_purlis_s_floor_never_the_person_s() {
    purlis_core::unsteered!();
    let project = Project::on("codex");
    // Your floor, as Settings writes it and confirms it.
    let local = project.root().join(profiles::LOCAL_FILE);
    let declared = fs::read_to_string(&local).unwrap();
    fs::write(&local, format!("{declared}[sandbox]\nlevel = \"floor\"\n")).unwrap();
    purlis_core::sandbox::personal::set_by_you(
        project.root(),
        None,
        Some(purlis_core::sandbox::personal::Choice::Floor),
    )
    .expect("your floor, confirmed");
    let host = Host {
        tmp: Some(tempfile::tempdir().unwrap()),
        ..Host::default()
    };

    composed_from(&project, a_sandboxed_opencode_start(&project), &host).expect("composed");

    let recorded = host.recorded.borrow();
    let begun = recorded
        .iter()
        .find(|entry| entry["entry"] == "begin")
        .unwrap_or_else(|| panic!("no run began: {recorded:?}"));
    assert_eq!(
        begun["attributes"]["protection"]["layers"],
        serde_json::json!([{"layer": "sandbox", "level": "floor", "tier": "purlis"}])
    );
}

/// The id [`Host`] gives the confinement it starts.
const ITS_CONFINEMENT: &str = "01J9CNFNMNT0000000000000000";

/// A host whose confinement for the chat allows live what `now` holds, read as it is asked.
struct LiveHost {
    host: Host,
    now: std::sync::Arc<std::sync::Mutex<session::ReachNow>>,
    /// Each confinement it was asked to read.
    read: RefCell<Vec<String>>,
}

impl Beside for LiveHost {
    fn confine(&self, plan: &ConfinePlan) -> Result<Confined, String> {
        self.host.confine(plan)
    }

    fn record(&self, entry: serde_json::Value) -> Result<(), String> {
        self.host.record(entry)
    }

    fn reach_of(&self, confinement: &str) -> Option<purlis_core::hostedchats::Live> {
        self.read.borrow_mut().push(confinement.to_owned());
        let now = std::sync::Arc::clone(&self.now);
        Some(std::sync::Arc::new(move || now.lock().unwrap().clone()))
    }
}

/// What a run of chat 3's tool here decides a connection to `host` on 443 by.
fn its_tool_decides(project: &Project, host: &str) -> Decision {
    purlis_core::hostedchats::asker(project.root(), 3)
        .expect("the host recorded the chat it composed")
        .confines
        .expect("held to its sandbox")
        .decides()
        .decide(host, 443, &[443], &[])
}

/// #3407: a sandboxed chat the host composed runs its tool held to its confinement as it is now:
/// a host the person allowed for the chat since it started is reached by the tool's next run as
/// the chat's Allow, and one taken back again is not. The floor carries every host as Open, so
/// what the Allow changes is the scope the run decides it by.
#[test]
fn a_composed_chats_tool_run_reaches_the_hosts_its_confinement_allows_live() {
    purlis_core::unsteered!();
    let project = Project::on("codex");
    let host = LiveHost {
        host: Host {
            tmp: Some(tempfile::tempdir().unwrap()),
            ..Host::default()
        },
        now: std::sync::Arc::default(),
        read: RefCell::default(),
    };

    composed_from(&project, a_sandboxed_opencode_start(&project), &host).expect("composed");

    assert_eq!(
        *host.read.borrow(),
        [ITS_CONFINEMENT],
        "its own confinement"
    );
    let host_name = "pypi.example.com";
    assert_eq!(its_tool_decides(&project, host_name), Decision::Open);
    host.now.lock().unwrap().allowed_live = vec![session::Listed {
        host: host_name.into(),
        layer: session::Layer::Chat,
    }];
    assert_eq!(
        its_tool_decides(&project, host_name),
        Decision::Allowed(By::Chat)
    );
    host.now.lock().unwrap().allowed_live.clear();
    assert_eq!(its_tool_decides(&project, host_name), Decision::Open);
}

/// What a host that could not start a chat's confinement does.
struct NoConfinement;

impl Beside for NoConfinement {
    fn confine(&self, _plan: &ConfinePlan) -> Result<Confined, String> {
        Err("its confinement was not started".into())
    }

    fn record(&self, _entry: serde_json::Value) -> Result<(), String> {
        Ok(())
    }
}

/// On every machine: a sandboxed start whose confinement the host could not start is not
/// composed at all, never composed to run without its proxy.
#[test]
fn a_sandboxed_composed_start_without_its_confinement_is_not_started() {
    purlis_core::unsteered!();
    let project = Project::on("codex");

    let refused = composed_from(
        &project,
        a_sandboxed_opencode_start(&project),
        &NoConfinement,
    )
    .unwrap_err();

    assert!(
        refused.contains("its confinement was not started"),
        "{refused}"
    );
}

/// Where this machine sandboxes a chat, the host starts its confinement, as the program's own,
/// with the floor's reach, and the chat is wrapped in it.
#[cfg(target_os = "macos")]
#[test]
fn a_sandboxed_start_runs_in_the_confinement_the_host_started_for_it() {
    purlis_core::unsteered!();
    let project = Project::on("claude");
    let host = Host::default();

    let launch = composed(&project, &asking(|_| {}), &host).expect("composed");

    assert_eq!(host.confined.borrow().len(), 1, "one confinement");
    // Its reach: a project that has not turned the sandbox on runs at the floor (#2081), whose
    // proxy carries every host and lists none.
    assert!(host.confined.borrow()[0].anything, "its reach");
    assert!(
        host.confined.borrow()[0].listed.is_empty(),
        "the floor lists no host"
    );
    assert_eq!(
        launch.confinement.as_deref(),
        Some("01J9CNFNMNT0000000000000000")
    );
    assert_eq!(
        set(&launch, purlis_core::hookwire::SANDBOXED_ENV).as_deref(),
        Some("1")
    );
}

/// On every machine: at the floor, the plugin and the git hooks a composed chat is armed with
/// are never written by it: its sandbox, on its line, holds both.
#[test]
fn a_composed_chat_at_the_floor_never_writes_the_plugin_or_git_hooks_it_is_armed_with() {
    purlis_core::unsteered!();
    let project = Project::on("codex");
    let data = tempfile::tempdir().unwrap();
    let git_hooks = data.path().canonicalize().unwrap().join("git-hooks");
    fs::create_dir_all(&git_hooks).unwrap();
    let kit = Kit {
        git_hooks: Some(purlis_core::githooks::GitHooks::at(&git_hooks)),
        ..project.kit()
    };
    let plugin = kit.plugin.clone().unwrap().canonicalize().unwrap();
    let host = Host {
        tmp: Some(tempfile::tempdir().unwrap()),
        ..Host::default()
    };

    let launch = composed_with(&project, a_sandboxed_opencode_start(&project), &kit, &host)
        .expect("composed");

    let line = words(&launch).join(" ");
    for folder in [&plugin, &git_hooks] {
        let rule = format!(
            "(deny file-write* file-link (subpath \"{}\"))",
            folder.display()
        );
        assert!(line.contains(&rule), "{rule} not in {line}");
    }
}

/// On every machine: a composed chat whose plugin lies where it would write is refused, and
/// the refusal says what to do. Nothing is started beside it.
#[test]
fn a_composed_chat_whose_plugin_it_could_write_is_refused() {
    purlis_core::unsteered!();
    let project = Project::on("codex");
    let plugin = project.root().join("tools/plugin");
    fs::create_dir_all(&plugin).unwrap();
    let kit = Kit {
        plugin: Some(plugin),
        ..project.kit()
    };
    let host = Host::default();

    let refused =
        composed_with(&project, a_sandboxed_opencode_start(&project), &kit, &host).unwrap_err();

    assert!(
        refused.contains("Install purlis outside the project and outside what a chat may write"),
        "{refused}"
    );
    assert!(
        host.confined.borrow().is_empty(),
        "nothing started beside it"
    );
}

fn composed_with(
    project: &Project,
    ready: purlis_core::start::Ready,
    kit: &Kit,
    host: &dyn Beside,
) -> Result<Launch, String> {
    composed_starting(project, &asking(|_| {}), ready, kit, host)
}

/// [`composed_with`], for `start`.
fn composed_starting(
    project: &Project,
    start: &StartProgram,
    ready: purlis_core::start::Ready,
    kit: &Kit,
    host: &dyn Beside,
) -> Result<Launch, String> {
    hoststart::compose_ready(
        &Starting {
            root: project.root(),
            number: 3,
            start,
            reporting: None,
            started_by: "remote-link",
            prompt_key: None,
        },
        ready,
        kit,
        host,
    )
}

/// **#9608: a start that names a branch folder runs in it**, checked out on its branch where
/// this machine does not hold it yet.
#[test]
fn a_start_that_names_a_branch_folder_runs_in_it_on_its_branch() {
    purlis_core::unsteered!();
    let project = Project::on("claude");
    let clone = project.root().join("workspaces/alpha/web");
    fs::create_dir_all(&clone).unwrap();
    let git = |args: &[&str]| {
        let done = purlis_core::forklock::output(
            std::process::Command::new("git")
                .arg("-C")
                .arg(&clone)
                .args([
                    "-c",
                    "user.name=Test",
                    "-c",
                    "user.email=test@example.invalid",
                ])
                .args(["-c", "commit.gpgsign=false"])
                .args(args),
        )
        .expect("git runs");
        assert!(done.status.success(), "git {args:?}: {done:?}");
    };
    git(&["init", "-q", "-b", "main", "."]);
    git(&["commit", "-q", "--allow-empty", "-m", "one"]);
    git(&["branch", "task-1"]);
    // Where it stands is what is looked at, not the sandbox around it.
    let start = asking(|start| {
        start.without_sandbox = true;
        start.branch_folder = Some(session::BranchFolder {
            repo: "web".into(),
            piece: "task-1".into(),
            branch: "task-1".into(),
            name: None,
            email: None,
            origin: None,
            base: None,
        });
    });
    let host = Host {
        tmp: Some(tempfile::tempdir().unwrap()),
        ..Host::default()
    };

    let launch = composed(&project, &start, &host).expect("composed");

    let tree = project
        .root()
        .join("workspaces/alpha/.worktrees/web/task-1");
    assert_eq!(launch.cwd.as_deref(), tree.to_str());
    assert!(tree.join(".git").exists());
}

/// A start on a runner, carrying its forge route on the desktop (#8734).
#[cfg(unix)]
fn on_a_runner_with_its_forge_route() -> StartProgram {
    use purlis_session_protocol::forge::{Forwarded, Repo, RepoKind};
    asking(|start| {
        start.forge = Some(Forwarded {
            sentinel: "purlis-sentinel-of-the-run".into(),
            ca: "-----BEGIN CERTIFICATE-----\nMIIB\n-----END CERTIFICATE-----\n".into(),
            hosts: vec!["github.com".into()],
            repos: vec![Repo {
                host: "github.com".into(),
                owner: "purlis".into(),
                name: "purlis".into(),
                kind: RepoKind::GitHub,
            }],
        });
    })
}

/// **#8734: a chat on a runner whose host opens no forge streams is wired to no route**, and
/// keeps what it had: its confinement plans no forge door, and nothing is held with it.
#[cfg(unix)]
#[test]
fn a_runner_chat_whose_host_opens_no_forge_streams_is_wired_to_no_route() {
    purlis_core::unsteered!();
    let project = Project::on("codex");
    let host = Host {
        tmp: Some(tempfile::tempdir().unwrap()),
        ..Host::default()
    };

    composed_starting(
        &project,
        &on_a_runner_with_its_forge_route(),
        a_sandboxed_opencode_start(&project),
        &project.kit(),
        &host,
    )
    .expect("composed");

    assert_eq!(host.confined.borrow().len(), 1, "one confinement");
    assert_eq!(host.confined.borrow()[0].forge, None);
    assert!(host.held.borrow().is_empty());
}

/// **#8734: a chat on a runner whose host opens forge streams is wired to doors of its own**,
/// held with its confinement: its proxy hands the route's hosts to a loopback door with the
/// run's hand-off, as a desktop chat's proxy hands them to the desktop's. Binds its doors, so
/// it runs where a test may bind.
#[cfg(unix)]
#[test]
fn a_runner_chat_whose_host_opens_forge_streams_is_wired_to_doors_held_with_its_confinement() {
    purlis_core::unsteered!();
    let project = Project::on("codex");
    let opens: purlis_session_protocol::forge::Opens = std::sync::Arc::new(|_| {
        let (near, _far) = std::os::unix::net::UnixStream::pair()?;
        Ok(near)
    });
    let host = Host {
        tmp: Some(tempfile::tempdir().unwrap()),
        opens: Some(opens),
        ..Host::default()
    };

    composed_starting(
        &project,
        &on_a_runner_with_its_forge_route(),
        a_sandboxed_opencode_start(&project),
        &project.kit(),
        &host,
    )
    .expect("composed");

    let forge = host.confined.borrow()[0]
        .forge
        .clone()
        .expect("its proxy hands its forge hosts to its doors");
    assert_eq!(forge.hosts, ["github.com"]);
    assert!(forge.door.is_loopback());
    assert!(!forge.handoff.is_empty());
    its_doors_and_its_wiring_are_held_with_it(&project, &host);
}

/// Its wiring too since #10465: it is in the project for as long as the host holds it.
#[cfg(unix)]
fn its_doors_and_its_wiring_are_held_with_it(project: &Project, host: &Host) {
    let wired = || {
        std::fs::read_dir(purlis_core::forgewire::wire_folder(project.root()))
            .map_or(0, Iterator::count)
    };
    assert_eq!(host.held.borrow().len(), 2, "its doors and its wiring");
    if cfg!(feature = "forge-wiring") {
        assert_eq!(wired(), 1);
    }
    host.held.borrow_mut().clear();
    assert_eq!(wired(), 0);
}

/// **#10019: a runner chat wired to its doors starts with the route its host's git reads**: the
/// host runs the chat's `purlis worktree update` only through the route it reads from the
/// environment the chat started with (#9923), so a chat started without it has every update
/// refused as having no route.
#[cfg(all(unix, feature = "forge-wiring"))]
#[test]
fn a_runner_chat_wired_to_its_doors_starts_with_the_route_its_hosts_git_reads() {
    purlis_core::unsteered!();
    let project = Project::on("codex");
    let opens: purlis_session_protocol::forge::Opens = std::sync::Arc::new(|_| {
        let (near, _far) = std::os::unix::net::UnixStream::pair()?;
        Ok(near)
    });
    let host = Host {
        tmp: Some(tempfile::tempdir().unwrap()),
        opens: Some(opens),
        ..Host::default()
    };

    let launch = composed_starting(
        &project,
        &on_a_runner_with_its_forge_route(),
        a_sandboxed_opencode_start(&project),
        &project.kit(),
        &host,
    )
    .expect("composed");

    let route = purlis_core::forgewire::this_chats_git_route(
        &|name: &str| set(&launch, name),
        Path::new("/usr/local/bin/purlis"),
    );
    assert!(
        matches!(route, Some(Ok(_))),
        "{route:?} in {:?}",
        launch.set
    );
}

/// #2636: the line a sandboxed Claude Code start is composed with is read as Claude Code's own
/// sandbox, by the line alone, with no confinement counted.
#[test]
fn a_composed_claude_code_line_is_read_as_running_in_its_own_sandbox() {
    purlis_core::unsteered!();
    // Claude Code's own sandbox runs a sandboxed Claude Code chat on macOS. On Linux every one
    // runs inside purlis's wrap, on a sandbox-only profile ([`purlis_wraps_claude_code`]).
    if purlis_wraps_claude_code() {
        return;
    }
    let project = Project::on("claude");
    let host = Host::default();

    let launch = composed(&project, &asking(|_| {}), &host).expect("composed");

    let os = purlis_core::sandbox::Os::this();
    let args: Vec<std::ffi::OsString> = launch.args.iter().map(Into::into).collect();
    assert_eq!(
        purlis_core::sandbox::ran::applied_to(launch.program.as_ref(), &args, false, os),
        session::RunSandbox::By(os.backend_word().expect("a backend here").to_owned()),
        "{:?}",
        words(&launch)
    );
}

/// A skill folder `name` in `dir`, as a plane holds one.
fn skill_in(dir: &Path, name: &str) {
    fs::create_dir_all(dir.join(name)).unwrap();
    fs::write(
        dir.join(name).join("SKILL.md"),
        format!("---\nname: {name}\ndescription: Does {name}.\n---\n\nbody\n"),
    )
    .unwrap();
}

/// **SK-15h, #4218: a chat the host composes tells its host the skills it armed it with**, by
/// name and level alone, and only where its desktop's word lets the plane's skills reach it.
#[test]
fn a_composed_chat_tells_its_host_the_names_and_levels_of_the_skills_it_armed_it_with() {
    purlis_core::unsteered!();
    let project = Project::on("claude");
    skill_in(&project.root().join("skills"), "deploy");
    let armed = |on: bool| {
        let host = Host::default();
        let start = asking(|start| {
            start.plane_skills = Some(on);
            start.without_sandbox = true;
            start.workspace = None;
        });
        hoststart::compose(
            &Starting {
                root: project.root(),
                number: 3,
                start: &start,
                reporting: None,
                started_by: "remote-link",
                prompt_key: None,
            },
            &project.kit(),
            &host,
        )
        .expect("composed");
        host.armed.take().expect("its start said what it armed")
    };

    assert_eq!(
        armed(true),
        [session::ArmedSkill {
            name: "deploy".into(),
            level: "project".into(),
        }]
    );
    assert_eq!(armed(false), [], "the plane's skills do not reach it");
}

/// **SK-5d, #2977: a chat the host composes tells its host the skills its persona names that
/// the host's machine does not have**, by the same reading of its harness's skills a chat on the
/// desktop gets (`skills_at`), and only where its desktop's word lets the plane's skills reach
/// it. A persona whose skills are all there says nothing.
#[test]
fn a_composed_chat_tells_its_host_the_skills_its_persona_names_that_are_not_there() {
    purlis_core::unsteered!();
    let project = Project::on("claude");
    let not_there = |on: bool| {
        let host = Host::default();
        let start = asking(|start| {
            start.plane_skills = Some(on);
            start.without_sandbox = true;
            start.workspace = None;
        });
        hoststart::compose(
            &Starting {
                root: project.root(),
                number: 3,
                start: &start,
                reporting: None,
                started_by: "remote-link",
                prompt_key: None,
            },
            &project.kit(),
            &host,
        )
        .expect("composed, without what is not there");
        host.not_there.take()
    };
    assert_eq!(not_there(true), None, "its persona names no skill");

    fs::write(
        project.root().join("personas/steward/persona.md"),
        "---\nrole: Ops\nskills: nowhere-plugin:never-installed\n---\n# steward\n",
    )
    .unwrap();

    assert_eq!(
        not_there(true),
        Some(session::SkillsNotThere {
            missing: vec!["nowhere-plugin:never-installed".into()],
            ..Default::default()
        })
    );
    assert_eq!(not_there(false), None, "the plane's skills do not reach it");
}

/// **#6078: a composed chat tells its host every skill it starts without there, as a chat on
/// this machine says them**: another workspace's skill its persona names that the project does
/// not have (SK-5b), and a plane skill that could not be loaded there, with its level and why
/// (SK-8), besides the installed ones it lacks.
#[test]
fn a_composed_chat_tells_its_host_the_skills_that_could_not_be_loaded_and_another_workspaces_it_lacks()
 {
    purlis_core::unsteered!();
    let project = Project::on("claude");
    fs::write(
        project.root().join("personas/steward/persona.md"),
        "---\nrole: Ops\nskills: workspaces/ghost:x\n---\n# steward\n",
    )
    .unwrap();
    let half_made = project.root().join("skills/half-made");
    fs::create_dir_all(&half_made).unwrap();
    fs::write(half_made.join("SKILL.md"), "no frontmatter here\n").unwrap();
    let host = Host::default();
    let start = asking(|start| {
        start.plane_skills = Some(true);
        start.without_sandbox = true;
        start.workspace = None;
    });
    hoststart::compose(
        &Starting {
            root: project.root(),
            number: 3,
            start: &start,
            reporting: None,
            started_by: "remote-link",
            prompt_key: None,
        },
        &project.kit(),
        &host,
    )
    .expect("composed, without what is not there");

    let said = host.not_there.take().expect("it says what it lacks");
    assert_eq!(said.no_workspace, ["workspaces/ghost:x"]);
    assert!(said.not_in_its_workspace.is_empty(), "{said:?}");
    let [broken] = said.broken.as_slice() else {
        panic!("one skill could not be loaded: {said:?}");
    };
    assert_eq!(
        (broken.name.as_str(), broken.level.as_str(), broken.local),
        ("half-made", "project", false)
    );
    assert!(!broken.why.trim().is_empty(), "it says why");
}

/// The listing limit a composed Claude Code chat is handed in its `--settings`, read from the
/// file those settings go through where they are too long for a word of its line.
fn listing_limit_of(launch: &Launch) -> usize {
    let args = words(launch);
    let at = args
        .iter()
        .position(|word| word == "--settings")
        .expect("Claude Code is handed its settings");
    let word = &args[at + 1];
    let text = if word.starts_with('{') {
        word.clone()
    } else {
        fs::read_to_string(word).expect("its settings file")
    };
    let settings: serde_json::Value = serde_json::from_str(&text).expect("JSON");
    settings["env"]["SLASH_COMMAND_TOOL_CHAR_BUDGET"]
        .as_str()
        .expect("a listing limit")
        .parse()
        .expect("a number")
}

/// **#5842: a chat the plane's skills do not reach still gets a limit that holds its own
/// catalogue.** The person's own skills share Claude Code's listing with purlis's built-in ones
/// whether or not the plane's are handed, so the limit counts them either way.
#[test]
fn a_chat_the_planes_skills_do_not_reach_is_handed_a_limit_that_holds_the_persons_own_skills() {
    purlis_core::unsteered!();
    let project = Project::on("claude");
    // The person's own Claude Code skills, in the config folder the profile points it at: 30
    // descriptions, each past what Claude Code lists of one, so past its 40,000 floor together.
    let config = tempfile::tempdir().unwrap();
    for at in 0..30 {
        let folder = config.path().join("skills").join(format!("mine-{at:02}"));
        fs::create_dir_all(&folder).unwrap();
        fs::write(
            folder.join("SKILL.md"),
            format!(
                "---\nname: mine-{at:02}\ndescription: {}\n---\n\nbody\n",
                "d".repeat(2_000)
            ),
        )
        .unwrap();
    }
    let root = project.root();
    fs::write(
        root.join(profiles::LOCAL_FILE),
        format!(
            "[harness.work]\nkind = \"claude\"\ncommand = [{:?}]\nenv = {{ CLAUDE_CONFIG_DIR = {:?} }}\n",
            project.program(),
            config.path().display().to_string()
        ),
    )
    .unwrap();
    let declared = profiles::current(root);
    purlis_core::profiletrust::record_launched(
        root,
        "work",
        &purlis_core::profiletrust::fingerprint(declared.get("work").unwrap()),
    )
    .unwrap();
    let limit = |on: bool| {
        let start = asking(|start| {
            start.plane_skills = Some(on);
            start.without_sandbox = true;
        });
        listing_limit_of(&composed(&project, &start, &Host::default()).expect("composed"))
    };

    // Each description as Claude Code lists it, cut at 1,536, with its name and its line.
    let own = 30 * (1_536 + "mine-00".len() + 23);
    let off = limit(false);
    assert!(
        off > own + 6_848,
        "the limit {off} holds the person's {own} and Claude Code's own entries"
    );
    assert_eq!(
        off,
        limit(true),
        "the plane holds no skills, so reaching it changes nothing"
    );
}

/// **#3097 (SK-41): a sandboxed Claude Code start notes the levels there as it is composed**, so
/// a workspace made while it runs hands no chat its skills, on every system, whatever its own
/// sandbox makes of the pattern that holds a later level (ADR 0099 as amended 2026-11-09). A
/// workspace there at its start still reaches chats.
#[test]
fn a_sandboxed_claude_code_start_leaves_a_workspace_made_while_it_runs_out_of_every_chat() {
    purlis_core::unsteered!();
    let project = Project::on("claude");
    let root = project.root();
    // The person has accepted the folders there (the Skill studio's Needs you), as on any
    // project purlis kept state for before.
    if let Some((_, folders)) = purlis_core::skills::levels::to_confirm(root) {
        purlis_core::skills::levels::confirm(root, &folders).expect("accepted");
    }
    let start = asking(|start| {
        start.number = Some(3);
        start.plane_skills = Some(true);
    });

    // Its desktop's word on the plane's skills is read from a link's start (#3084).
    let starting = Starting {
        root,
        number: 3,
        start: &start,
        reporting: None,
        started_by: "remote-link",
        prompt_key: None,
    };
    // Where purlis wraps a sandboxed Claude Code chat, it runs only on a sandbox-only profile
    // ([`purlis_wraps_claude_code`]), so the start composed there is one compiled for a Mac.
    let (launch, os) = if purlis_wraps_claude_code() {
        let ready = a_sandboxed_start_on_a_mac(&project, purlis_core::harness::Harness::ClaudeCode);
        (
            hoststart::compose_ready(&starting, ready, &project.kit(), &Host::default()),
            purlis_core::sandbox::Os::MacOs,
        )
    } else {
        (
            hoststart::compose(&starting, &project.kit(), &Host::default()),
            purlis_core::sandbox::Os::this(),
        )
    };
    let launch = launch.expect("composed");

    let args: Vec<std::ffi::OsString> = launch.args.iter().map(Into::into).collect();
    assert!(
        matches!(
            purlis_core::sandbox::ran::applied_to(launch.program.as_ref(), &args, false, os),
            session::RunSandbox::By(_)
        ),
        "a sandboxed start: {:?}",
        words(&launch)
    );
    fs::create_dir_all(root.join("workspaces/later")).unwrap();
    let made = purlis_core::skills::levels::made_since(root);
    let why = made(&root.join("workspaces/later")).expect("made while the chat runs");
    assert!(why.contains("chat 3"), "{why}");
    assert_eq!(
        made(&root.join("workspaces/alpha")),
        None,
        "there at its start"
    );
}

/// A Probe on a runner, carrying its forge route on the desktop, that pushes from `clone`.
#[cfg(unix)]
fn a_probe_of(clone: Option<&str>) -> StartProgram {
    let mut start = on_a_runner_with_its_forge_route();
    start.kind = ProgramKind::Probe;
    start.probe_clone = clone.map(str::to_owned);
    start
}

/// A host whose forge streams go nowhere: a stand-in for the link to the desktop.
#[cfg(unix)]
fn a_host_that_opens_forge_streams() -> Host {
    let opens: purlis_session_protocol::forge::Opens = std::sync::Arc::new(|_| {
        let (near, _far) = std::os::unix::net::UnixStream::pair()?;
        Ok(near)
    });
    Host {
        tmp: Some(tempfile::tempdir().unwrap()),
        opens: Some(opens),
        ..Host::default()
    }
}

/// `clone`, made a folder of `project`'s workspace.
#[cfg(unix)]
fn a_clone_in(project: &Project, clone: &str) -> std::path::PathBuf {
    let path = project.root().join(clone);
    std::fs::create_dir_all(&path).unwrap();
    path
}

/// [`composed_starting`] for a Probe, in an opencode sandbox compiled for a Mac.
#[cfg(unix)]
fn a_probe_composed(
    project: &Project,
    start: &StartProgram,
    host: &Host,
) -> Result<Launch, String> {
    composed_starting(
        project,
        start,
        a_sandboxed_opencode_start(project),
        &project.kit(),
        host,
    )
}

/// **#8288: a Probe runs its fixed script inside the sandbox of the profile its start names**,
/// wired to doors of its own held with its confinement, as a runner chat's are. The clone and the
/// repository its route records reach the script through its environment and never its words,
/// and nothing of a harness is armed: its line is the wrap, then the shell and the script, and
/// nothing else. Binds its doors, so it runs where a test may bind.
#[cfg(unix)]
#[test]
fn a_probe_runs_its_script_in_its_profiles_sandbox_wired_to_doors_held_with_its_confinement() {
    purlis_core::unsteered!();
    let project = Project::on("codex");
    let host = a_host_that_opens_forge_streams();
    let clone = a_clone_in(&project, "clones/purlis");

    let launch =
        a_probe_composed(&project, &a_probe_of(Some("clones/purlis")), &host).expect("composed");

    let words = words(&launch);
    let shell = words
        .iter()
        .position(|word| word == "/bin/sh")
        .expect("it runs the shell");
    assert_eq!(
        words[shell..shell + 2],
        ["/bin/sh", "-c"],
        "the shell and its script end its line: {words:?}"
    );
    assert_eq!(
        words.len(),
        shell + 3,
        "the script ends its line: {words:?}"
    );
    assert_ne!(launch.program, "/bin/sh", "it runs inside its sandbox");
    assert_eq!(
        set(&launch, "PURLIS_PROBE_CLONE").as_deref(),
        Some(clone.canonicalize().unwrap().to_str().unwrap())
    );
    assert_eq!(
        set(&launch, "PURLIS_PROBE_REMOTE").as_deref(),
        Some("https://github.com/purlis/purlis.git"),
        "the one repository its route records"
    );
    assert_eq!(launch.harness, None, "no harness is armed");
    assert_eq!(
        launch.confinement.as_deref(),
        Some("01J9CNFNMNT0000000000000000")
    );
    let forge = host.confined.borrow()[0]
        .forge
        .clone()
        .expect("its proxy hands its forge hosts to its doors");
    assert_eq!(forge.hosts, ["github.com"]);
    its_doors_and_its_wiring_are_held_with_it(&project, &host);
    assert!(
        host.armed.borrow().is_none() && host.not_there.borrow().is_none(),
        "no skills are armed or missed"
    );
}

/// What a Probe that is refused leaves: nothing started beside it, and nothing held.
#[cfg(unix)]
fn refused_with_nothing_beside(composed: Result<Launch, String>, host: &Host) -> String {
    let why = composed.expect_err("refused");
    assert!(host.confined.borrow().is_empty(), "no confinement: {why}");
    assert!(host.held.borrow().is_empty(), "nothing held: {why}");
    why
}

/// **#8288: a Probe with no sandbox is refused**, never run on the runner's own forge
/// connections: it would prove the runner's token, not the desktop's sign-in.
#[cfg(unix)]
#[test]
fn a_probe_whose_profile_runs_without_the_sandbox_is_refused() {
    purlis_core::unsteered!();
    let project = Project::on("codex");
    let host = a_host_that_opens_forge_streams();
    let mut ready = a_sandboxed_opencode_start(&project);
    ready.sandbox = None;

    let why = refused_with_nothing_beside(
        composed_starting(
            &project,
            &a_probe_of(Some("purlis")),
            ready,
            &project.kit(),
            &host,
        ),
        &host,
    );

    assert_eq!(why, hoststart::PROBE_NOT_SANDBOXED);
}

/// **#8288: a Probe is refused in Claude Code's own sandbox**, which holds Claude Code alone and
/// would hold no shell started under it.
#[cfg(unix)]
#[test]
fn a_probe_in_claude_codes_own_sandbox_is_refused() {
    purlis_core::unsteered!();
    let project = Project::on("claude");
    let host = a_host_that_opens_forge_streams();
    let ready = a_sandboxed_start_on_a_mac(&project, purlis_core::harness::Harness::ClaudeCode);
    assert!(
        matches!(
            ready
                .sandbox
                .as_ref()
                .map(purlis_core::sandbox::Applied::form),
            Some(purlis_core::sandbox::Form::ClaudeCode(_))
        ),
        "Claude Code's own sandbox, on a Mac"
    );

    let why = refused_with_nothing_beside(
        composed_starting(
            &project,
            &a_probe_of(Some("purlis")),
            ready,
            &project.kit(),
            &host,
        ),
        &host,
    );

    assert_eq!(why, hoststart::PROBE_NOT_WRAPPED);
}

/// **#8288: a Probe whose start carried no forge route is refused**: there is no sign-in of the
/// desktop's to prove.
#[cfg(unix)]
#[test]
fn a_probe_with_no_forge_route_is_refused() {
    purlis_core::unsteered!();
    let project = Project::on("codex");
    let host = a_host_that_opens_forge_streams();
    let mut start = a_probe_of(Some("purlis"));
    start.forge = None;

    let why = refused_with_nothing_beside(a_probe_composed(&project, &start, &host), &host);

    assert_eq!(why, hoststart::PROBE_NO_ROUTE);
}

/// **#8288: a Probe on a host that opens no forge streams is refused**: its route could reach no
/// desktop.
#[cfg(unix)]
#[test]
fn a_probe_whose_host_opens_no_forge_streams_is_refused() {
    purlis_core::unsteered!();
    let project = Project::on("codex");
    let host = Host {
        tmp: Some(tempfile::tempdir().unwrap()),
        ..Host::default()
    };

    let why = refused_with_nothing_beside(
        a_probe_composed(&project, &a_probe_of(Some("purlis")), &host),
        &host,
    );

    assert_eq!(why, hoststart::PROBE_NO_STREAMS);
}

/// **#8288: a Probe whose doors do not open is refused**, where a runner chat keeps the token
/// connections it had: a Probe on those would prove the runner's token. A repo the wiring cannot
/// name stops its doors before any opens.
#[cfg(unix)]
#[test]
fn a_probe_whose_doors_do_not_open_is_refused_and_keeps_no_connection_of_the_runners() {
    purlis_core::unsteered!();
    let project = Project::on("codex");
    let host = a_host_that_opens_forge_streams();
    a_clone_in(&project, "purlis");
    let mut start = a_probe_of(Some("purlis"));
    if let Some(forge) = start.forge.as_mut() {
        forge.repos[0].owner = "../elsewhere".into();
    }

    let why = refused_with_nothing_beside(a_probe_composed(&project, &start, &host), &host);

    assert!(
        why.starts_with(hoststart::PROBE_DOORS_DID_NOT_OPEN),
        "{why}"
    );
}

/// **#8288: a Probe that names no clone is refused**: there is nothing to push from.
#[cfg(unix)]
#[test]
fn a_probe_that_names_no_clone_is_refused() {
    purlis_core::unsteered!();
    let project = Project::on("codex");
    let host = a_host_that_opens_forge_streams();

    let why =
        refused_with_nothing_beside(a_probe_composed(&project, &a_probe_of(None), &host), &host);

    assert_eq!(why, hoststart::PROBE_NO_CLONE);
}

/// **#8288: a Probe whose clone is not below its workspace is refused**: absolute, climbing out,
/// empty, or a link inside it that resolves outside it, or to the workspace itself.
#[cfg(unix)]
#[test]
fn a_probe_whose_clone_escapes_its_workspace_is_refused() {
    purlis_core::unsteered!();
    let project = Project::on("codex");
    let elsewhere = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(elsewhere.path(), project.root().join("linked-out")).unwrap();
    std::os::unix::fs::symlink(project.root(), project.root().join("linked-here")).unwrap();
    a_clone_in(&project, "clones");
    std::os::unix::fs::symlink(elsewhere.path(), project.root().join("clones/purlis")).unwrap();
    for clone in [
        "/etc",
        "../purlis",
        "clones/../../purlis",
        "",
        "./purlis",
        "linked-out",
        "linked-here",
        "clones/purlis",
    ] {
        let host = a_host_that_opens_forge_streams();

        let why = refused_with_nothing_beside(
            a_probe_composed(&project, &a_probe_of(Some(clone)), &host),
            &host,
        );

        assert_eq!(why, hoststart::PROBE_CLONE_OUTSIDE, "{clone:?}");
    }
}

/// **#8288: a Probe whose clone is not there is refused**: there is nothing to push from.
#[cfg(unix)]
#[test]
fn a_probe_whose_clone_is_not_there_is_refused() {
    purlis_core::unsteered!();
    let project = Project::on("codex");
    let host = a_host_that_opens_forge_streams();

    let why = refused_with_nothing_beside(
        a_probe_composed(&project, &a_probe_of(Some("not-cloned")), &host),
        &host,
    );

    assert_eq!(why, hoststart::PROBE_CLONE_NOT_THERE);
}

/// **#8288: a Probe whose route records no repository, or several, is refused**: it pushes to the
/// one its route records, so its exit says which it proved.
#[cfg(unix)]
#[test]
fn a_probe_whose_route_records_not_one_repository_is_refused() {
    purlis_core::unsteered!();
    let project = Project::on("codex");
    a_clone_in(&project, "purlis");
    for repos in [0, 2] {
        let host = a_host_that_opens_forge_streams();
        let mut start = a_probe_of(Some("purlis"));
        if let Some(forge) = start.forge.as_mut() {
            let one = forge.repos[0].clone();
            forge.repos = vec![one; repos];
        }

        let why = refused_with_nothing_beside(a_probe_composed(&project, &start, &host), &host);

        assert_eq!(why, hoststart::PROBE_NOT_ONE_REPO, "{repos} repositories");
    }
}

/// `git` with `args` in `dir`, which must pass, with nothing of this machine's settings.
#[cfg(unix)]
fn git_in(dir: &std::path::Path, args: &[&str]) {
    let done = purlis_core::forklock::output(
        std::process::Command::new("git")
            .current_dir(dir)
            .args(args)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null"),
    )
    .unwrap();
    assert!(done.status.success(), "git {args:?}: {done:?}");
}

/// **#8288: a Probe pushes to the repository its route records, whatever its clone says**: the
/// clone's own remote, settings and hooks play no part, and its hook never runs. The probe
/// ignores every git config but its own. The same script passes where the repository it is given
/// takes the push. Binds its doors, so it runs where a test may bind.
#[cfg(unix)]
#[test]
fn a_probes_push_goes_to_its_routes_repository_whatever_its_clone_says() {
    purlis_core::unsteered!();
    let project = Project::on("codex");
    let host = a_host_that_opens_forge_streams();
    let clone = a_clone_in(&project, "purlis");
    let elsewhere = tempfile::tempdir().unwrap();
    let local = elsewhere.path().join("local.git");
    std::fs::create_dir(&local).unwrap();
    git_in(&local, &["init", "--quiet", "--bare"]);
    git_in(&clone, &["init", "--quiet"]);
    git_in(
        &clone,
        &[
            "-c",
            "user.name=purlis",
            "-c",
            "user.email=purlis@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "--quiet",
            "--allow-empty",
            "-m",
            "a commit",
        ],
    );
    let local_url = local.to_str().unwrap();
    let unreachable = "https://127.0.0.1:9/purlis/purlis.git";
    git_in(&clone, &["remote", "add", "origin", local_url]);
    for rewrite in ["insteadOf", "pushInsteadOf"] {
        git_in(
            &clone,
            &["config", &format!("url.{local_url}.{rewrite}"), unreachable],
        );
    }
    let hook_ran = elsewhere.path().join("hook-ran");
    let hook = clone.join(".git/hooks/pre-push");
    std::fs::write(
        &hook,
        format!("#!/bin/sh\ntouch '{}'\nexit 0\n", hook_ran.display()),
    )
    .unwrap();
    std::fs::set_permissions(&hook, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let bin = elsewhere.path().join("bin");
    std::fs::create_dir(&bin).unwrap();
    std::fs::write(bin.join("gh"), "#!/bin/sh\nexit 0\n").unwrap();
    std::fs::set_permissions(
        bin.join("gh"),
        std::os::unix::fs::PermissionsExt::from_mode(0o755),
    )
    .unwrap();
    // The probe ignores every git config but its own: a user's config and a template are in
    // place here, and neither may change what it reads.
    let home = elsewhere.path().join("home");
    std::fs::create_dir(&home).unwrap();
    // A template that git copies into every repository it makes, a `config` included.
    let template = elsewhere.path().join("template");
    std::fs::create_dir(&template).unwrap();
    std::fs::write(
        template.join("config"),
        format!("[url \"{local_url}\"]\n\tinsteadOf = {unreachable}\n"),
    )
    .unwrap();
    std::fs::write(
        home.join(".gitconfig"),
        format!(
            "[url \"{local_url}\"]\n\tinsteadOf = {unreachable}\n\tpushInsteadOf = {unreachable}\n\
             [init]\n\ttemplateDir = {}\n",
            template.display()
        ),
    )
    .unwrap();
    let launch = a_probe_composed(&project, &a_probe_of(Some("purlis")), &host).expect("composed");
    let script = words(&launch).last().cloned().expect("its script");
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
    let tmp = elsewhere.path().join("tmp");
    std::fs::create_dir(&tmp).unwrap();
    let run = |remote: &str, tmpdir: &std::path::Path| {
        purlis_core::forklock::status(
            std::process::Command::new("/bin/sh")
                .args(["-c", &script])
                .env_clear()
                .env("PATH", &path)
                // Its own git config is the only isolation: nothing here sets one.
                .env("HOME", &home)
                .env("GIT_TEMPLATE_DIR", &template)
                .env("TMPDIR", tmpdir)
                .env("GIT_TERMINAL_PROMPT", "0")
                .env(
                    "PURLIS_PROBE_CLONE",
                    set(&launch, "PURLIS_PROBE_CLONE").unwrap(),
                )
                .env("PURLIS_PROBE_REMOTE", remote),
        )
        .unwrap()
        .code()
    };

    assert_eq!(
        run(unreachable, &tmp),
        Some(purlis_session_protocol::probe::PUSH_FAILED),
        "its clone's remote does not take the push, and it ignores every git config but its own"
    );
    assert_eq!(
        run(local_url, &tmp),
        Some(purlis_session_protocol::probe::PASSED),
        "the repository it is given does"
    );
    assert!(!hook_ran.exists(), "its clone's hook never ran");
    assert_eq!(
        std::fs::read_dir(&tmp).unwrap().count(),
        0,
        "its temporary repository is gone after a pass and after a failure"
    );
    // A run that cannot make that repository says so, in a code of its own, and is no failure of
    // the forge.
    assert_eq!(
        run(local_url, &elsewhere.path().join("no-such-folder")),
        Some(purlis_session_protocol::probe::NOT_SET_UP),
        "a check that could not be set up is not a failed push"
    );
}

/// **#8288: a start that is not a Probe and names a Probe's clone is refused**, composed or by
/// the window's own launch.
#[test]
fn a_start_that_is_not_a_probe_naming_a_clone_is_refused() {
    purlis_core::unsteered!();
    let project = Project::on("codex");
    let host = Host::default();
    let composed_harness = asking(|start| start.probe_clone = Some("purlis".into()));
    let mut shell = asking(|start| start.probe_clone = Some("purlis".into()));
    shell.kind = ProgramKind::Shell;
    shell.launch = Some(a_shells_launch(&[]));

    for start in [composed_harness, shell] {
        let why = spec_of(&project, &start, &host).expect_err("refused");
        assert_eq!(why, hoststart::NOT_A_PROBE_WITH_A_CLONE, "{:?}", start.kind);
    }
    assert!(host.confined.borrow().is_empty());
}

/// **#8288: a Probe by the window's own launch is refused**: the runner composes a Probe, and
/// never starts one by another's words, which no sandbox of its making would hold.
#[test]
fn a_probe_by_a_launch_of_its_own_is_refused() {
    purlis_core::unsteered!();
    let project = Project::on("codex");
    let host = Host::default();
    let mut start = asking(|start| start.probe_clone = Some("purlis".into()));
    start.kind = ProgramKind::Probe;
    start.launch = Some(a_shells_launch(&["-c", "exit 0"]));

    let why = spec_of(&project, &start, &host).expect_err("refused");

    assert_eq!(why, hoststart::NO_PROBE_BY_ITS_WORDS);
}

/// Set on the run of a test that has a config home of its own.
#[cfg(unix)]
const ITS_OWN_CONFIG: &str = "STARTS_FORGET_FORGE_TOKENS_HOME";

/// Whether this is the run of `test` that has a config home of its own; where it is not, that run
/// is made here.
#[cfg(unix)]
fn has_a_config_home_of_its_own(test: &str) -> bool {
    if std::env::var_os(ITS_OWN_CONFIG).is_some() {
        return true;
    }
    let home = tempfile::tempdir().unwrap();
    let test = format!("a_start_the_host_composes_runs_as_the_window_would_start_it::{test}");
    purlis_core::testrun::rerun_steered(
        &[&test],
        &[
            (purlis_core::machine::HOME_VAR, home.path().as_os_str()),
            (ITS_OWN_CONFIG, home.path().as_os_str()),
        ],
    );
    false
}

/// How many forge tokens this machine still holds of the one it is given, after `starts`.
#[cfg(unix)]
fn forge_tokens_left_after(
    starts: impl FnOnce() -> Result<purlis_core::session::Spec, String>,
) -> usize {
    use purlis_core::forge::hostroute::credential::{self, Given, HostRepo, Token};

    let config = purlis_core::machine::config_root().unwrap();
    fs::create_dir_all(&config).unwrap();
    // What the last such start left, after which the machine takes no token.
    let _ = fs::remove_file(credential::path(&config).with_file_name(credential::RAN_UNHELD));
    let given = Given {
        project: "01JGFJJZ000000000000000000".to_owned(),
        kind: "github".to_owned(),
        host: "github.com".to_owned(),
        // Of a fine-grained token's shape, and worth nothing.
        token: Token::new(format!("{}{}", "github_pat_", "a".repeat(82))),
        repos: vec![HostRepo {
            path: "acme/app".to_owned(),
            repo_id: 7,
            default_branch: "main".to_owned(),
            node_id: None,
        }],
    };
    credential::set(&config, given).unwrap();
    starts().expect("it starts");
    credential::status(&config).unwrap().len()
}

/// #10267: a program that could read this machine's forge tokens starts after they are gone.
#[cfg(unix)]
#[test]
fn a_launch_by_its_words_outside_the_sandbox_forgets_the_machines_forge_tokens() {
    purlis_core::unsteered!();
    if !has_a_config_home_of_its_own(
        "a_launch_by_its_words_outside_the_sandbox_forgets_the_machines_forge_tokens",
    ) {
        return;
    }
    let root = tempfile::tempdir().unwrap();
    let left_after = |kind, args: &[&str]| {
        let mut start = asking(|start| start.launch = Some(a_shells_launch(args)));
        start.kind = kind;
        forge_tokens_left_after(|| {
            hoststart::spec(
                &Starting {
                    root: root.path(),
                    number: 3,
                    start: &start,
                    reporting: None,
                    started_by: "terminal",
                    prompt_key: None,
                },
                purlis_core::engine::Size::MIN,
                &Kit::default(),
                &Host::default(),
            )
        })
    };

    // The person's own terminal, which they open.
    assert_eq!(left_after(ProgramKind::Shell, &["-l"]), 1);
    assert_eq!(left_after(ProgramKind::Harness, &["-l"]), 0);
    assert_eq!(
        left_after(
            ProgramKind::Harness,
            &[purlis_linux_sandbox::COMMAND, "--", "claude"]
        ),
        0,
        "another program's word that it is purlis's sandbox is not taken"
    );
}

/// #10267: as a launch by its words does.
#[cfg(unix)]
#[test]
fn a_start_the_host_composes_outside_the_sandbox_forgets_the_machines_forge_tokens() {
    purlis_core::unsteered!();
    if !has_a_config_home_of_its_own(
        "a_start_the_host_composes_outside_the_sandbox_forgets_the_machines_forge_tokens",
    ) {
        return;
    }
    let project = Project::on("claude");
    let start = asking(|start| start.without_sandbox = true);

    let left = forge_tokens_left_after(|| spec_of(&project, &start, &Host::default()));

    assert_eq!(left, 0);
}

/// The window's own launch of `/bin/sh` with `args`, and nothing else.
fn a_shells_launch(args: &[&str]) -> Launch {
    Launch {
        program: "/bin/sh".into(),
        args: args.iter().map(|arg| (*arg).to_owned()).collect(),
        cwd: None,
        set: Vec::new(),
        strip: Vec::new(),
        pass: Vec::new(),
        declared: Vec::new(),
        harness: None,
        git_hooks: None,
        reporting: None,
        confinement: None,
        prompt_key: None,
        pools_held: None,
    }
}

/// [`hoststart::spec`] for `start`, from this machine's window.
fn spec_of(
    project: &Project,
    start: &StartProgram,
    host: &Host,
) -> Result<purlis_core::session::Spec, String> {
    hoststart::spec(
        &Starting {
            root: project.root(),
            number: 3,
            start,
            reporting: None,
            started_by: "terminal",
            prompt_key: None,
        },
        purlis_core::engine::Size::MIN,
        &project.kit(),
        host,
    )
}

/// A native host (#10270): a Linux machine whose `PATH` is `bin` and whose data home is `data`.
#[cfg(target_os = "linux")]
struct NativeHost {
    host: Host,
    machine: purlis_core::sandbox::Machine,
    base: tempfile::TempDir,
}

#[cfg(target_os = "linux")]
impl Beside for NativeHost {
    fn confine(&self, plan: &ConfinePlan) -> Result<Confined, String> {
        self.host.confine(plan)
    }

    fn record(&self, entry: serde_json::Value) -> Result<(), String> {
        self.host.record(entry)
    }

    fn native_host(&self) -> Option<purlis_core::sandbox::Machine> {
        Some(self.machine.clone())
    }
}

#[cfg(target_os = "linux")]
impl NativeHost {
    fn new() -> NativeHost {
        // Outside every temp folder, as a machine's programs are: a chat in the full sandbox
        // writes those, and is handed no mise from one.
        let base = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
        let at = |name: &str| {
            let dir = base.path().join(name);
            fs::create_dir_all(&dir).unwrap();
            dir.canonicalize().unwrap()
        };
        let (bin, data, home) = (at("bin"), at("data"), at("home"));
        // What a umask may leave its group is not a folder a mise is taken from.
        fs::set_permissions(&bin, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        NativeHost {
            machine: purlis_core::sandbox::Machine {
                env: purlis_core::secrets::Env::of(&[
                    ("PATH", &bin.display().to_string()),
                    (purlis_core::datahome::HOME_VAR, &data.display().to_string()),
                ]),
                home: Some(home),
                os: purlis_core::sandbox::Os::Linux,
            },
            host: Host {
                tmp: Some(tempfile::tempdir().unwrap()),
                ..Host::default()
            },
            base,
        }
    }

    /// A project whose programs are outside every temp folder: a chat in the full sandbox writes
    /// those, and purlis starts none whose own program it could write.
    fn project() -> Project {
        let bin = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
        Project::with_programs_in("codex", bin)
    }

    fn has_mise(&self) {
        stand_in::program(&self.base.path().join("bin"), "mise", "#!/bin/sh\n");
    }

    /// A chat in the full sandbox, with Package registries on, composed on this host.
    fn starts_a_chat(&self, project: &Project, beside: &dyn Beside) -> Launch {
        fs::write(
            project.root().join("charter.toml"),
            "[sandbox]\nmode = \"on\"\negress = [\"model-providers\", \"toolchains\"]\n",
        )
        .unwrap();
        let decided = purlis_core::sandbox::decide(
            purlis_core::harness::Harness::Opencode,
            project.root(),
            &self.machine,
            &|_| true,
            None,
            None,
        )
        .expect("decided")
        .expect("a sandbox in force");
        let purlis_core::sandbox::Decided::Sandboxed(mut applied) = decided else {
            panic!("not sandboxed: {decided:?}");
        };
        applied.wrap_with(project.kit().binary.unwrap());
        let ready = purlis_core::start::Ready {
            sandbox: Some(*applied),
            ..a_sandboxed_opencode_start(project)
        };
        composed_from(project, ready, beside).expect("composed")
    }
}

/// Where on the chat's `PATH` the first folder holding the program `name` is.
#[cfg(target_os = "linux")]
fn on_its_path(launch: &Launch, name: &str) -> std::path::PathBuf {
    std::env::split_paths(&set(launch, "PATH").expect("a PATH"))
        .find(|dir| dir.join(name).is_file())
        .unwrap_or_else(|| panic!("no {name} on {:?}", set(launch, "PATH")))
}

/// #10270: a composed chat on a native host finds its project's declared tools before the
/// machine's own, and is pointed at the project's own folder for what is installed.
#[cfg(target_os = "linux")]
#[test]
fn a_chat_on_a_native_host_finds_its_projects_declared_tools_before_the_machines() {
    purlis_core::unsteered!();
    let project = NativeHost::project();
    let native = NativeHost::new();
    native.has_mise();
    fs::write(project.root().join("mise.toml"), "[tools]\nnode = \"24\"\n").unwrap();

    let launch = native.starts_a_chat(&project, &native);

    let homes = native.base.path().join("data/cache-homes");
    let homes = homes.canonicalize().expect("made before the chat starts");
    let node = on_its_path(&launch, "node");
    assert!(node.starts_with(&homes), "{}", node.display());
    // mise's variables are the stand-in's own, never the whole chat's.
    assert_eq!(set(&launch, "MISE_DATA_DIR"), None);
    let node = fs::read_to_string(node.join("node")).unwrap();
    let data = node
        .lines()
        .find_map(|line| line.strip_prefix("MISE_DATA_DIR='"))
        .and_then(|line| line.strip_suffix('\''))
        .expect("mise's folder");
    assert!(Path::new(data).starts_with(&homes), "{data}");
    let mise = Path::new(data).parent().unwrap().display().to_string();
    assert!(
        words(&launch)
            .join(" ")
            .contains(&format!("(subpath \"{mise}\")")),
        "its sandbox lets it write {mise}"
    );
}

/// #10270: with nothing declared, and on a runner that is no native host, a chat is started as
/// it was before.
#[cfg(target_os = "linux")]
#[test]
fn a_chat_whose_project_declares_no_tools_or_on_no_native_host_starts_as_before() {
    purlis_core::unsteered!();
    let project = NativeHost::project();
    let native = NativeHost::new();
    native.has_mise();
    let before = native.starts_a_chat(&project, &native.host);

    assert_eq!(native.starts_a_chat(&project, &native), before);

    fs::write(project.root().join("mise.toml"), "[tools]\nnode = \"24\"\n").unwrap();
    assert_eq!(native.starts_a_chat(&project, &native.host), before);
}

/// #10270: a native host with no mise starts the chat on its own tools, and says so where one is
/// run.
#[cfg(target_os = "linux")]
#[test]
fn a_chat_on_a_native_host_with_no_mise_is_told_and_uses_the_hosts_own_tools() {
    purlis_core::unsteered!();
    let project = NativeHost::project();
    let native = NativeHost::new();
    fs::write(project.root().join("mise.toml"), "[tools]\nnode = \"24\"\n").unwrap();

    let launch = native.starts_a_chat(&project, &native);

    assert_eq!(set(&launch, "MISE_DATA_DIR"), None);
    let node = fs::read_to_string(on_its_path(&launch, "node").join("node")).unwrap();
    assert!(node.contains("no mise"), "{node}");
}

/// The value of the key the profile `work` hands its program at its project's home.
const THE_KEY: &str = "the-homes-key-for-this-test";

/// A host that is the home of the project (#10618), beside what [`Host`] does, for as many of the
/// times it is asked as its second says.
struct Home(Host, std::cell::Cell<usize>);

impl Home {
    fn new() -> Home {
        Home(a_host_that_confines(), std::cell::Cell::new(usize::MAX))
    }
}

/// A host that gives a sandboxed chat its proxy and its own temp folder.
fn a_host_that_confines() -> Host {
    Host {
        tmp: Some(tempfile::tempdir().unwrap()),
        ..Host::default()
    }
}

impl Beside for Home {
    fn confine(&self, plan: &ConfinePlan) -> Result<Confined, String> {
        self.0.confine(plan)
    }
    fn record(&self, entry: serde_json::Value) -> Result<(), String> {
        self.0.record(entry)
    }
    fn is_its_home(&self) -> bool {
        let left = self.1.get();
        self.1.set(left.saturating_sub(1));
        left > 0
    }
}

/// A sandboxed start on a profile that signs in with the key `keys/work`, which a vault on this
/// machine holds for `steward`.
fn a_start_on_a_key(project: &Project) -> purlis_core::start::Ready {
    let ctx = purlis_core::secrets::Ctx::new(project.root(), purlis_core::secrets::Env::of(&[]));
    let file = ctx.vaults_dir().join("keys.json");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, serde_json::json!({ "work": THE_KEY }).to_string()).unwrap();
    fs::create_dir_all(ctx.local_registry().parent().unwrap()).unwrap();
    fs::write(
        ctx.local_registry(),
        serde_json::json!({"vaults": {"keys": {
            "provider": "plain-file",
            "persona": "steward",
            "config": {"file": file.to_string_lossy()},
        }}})
        .to_string(),
    )
    .unwrap();
    signing_in_with(a_sandboxed_opencode_start(project), "vault:keys/work")
}

fn signing_in_with(ready: purlis_core::start::Ready, reference: &str) -> purlis_core::start::Ready {
    purlis_core::start::Ready {
        sign_in: Some(purlis_core::profilesignin::AtStart {
            kind: purlis_core::harness_declaration::SignInKind::ApiKey,
            billed_to: "work".to_owned(),
            credentials: vec![(
                "OPENAI_API_KEY".to_owned(),
                purlis_core::profilesignin::Reference::parse(reference).unwrap(),
            )],
        }),
        ..ready
    }
}

fn spec_on_a_key(
    project: &Project,
    start: &StartProgram,
    ready: purlis_core::start::Ready,
    kit: &Kit,
    host: &dyn Beside,
) -> Result<purlis_core::session::Spec, String> {
    hoststart::spec_ready(
        &Starting {
            root: project.root(),
            number: 3,
            start,
            reporting: None,
            started_by: "remote-link",
            prompt_key: None,
        },
        ready,
        purlis_core::engine::Size::MIN,
        kit,
        host,
    )
}

/// Every file under `folder`, but the vault's own, with what is in it.
fn written_under(folder: &Path) -> String {
    let mut all = String::new();
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            all.push_str(&written_under(&path));
        } else if !path.ends_with("keys.json") {
            all.push_str(&String::from_utf8_lossy(
                &fs::read(&path).unwrap_or_default(),
            ));
            all.push('\n');
        }
    }
    all
}

/// Whether purlis noted that it read a profile's key for a start in the project.
fn a_key_was_read(project: &Project) -> bool {
    written_under(project.root()).contains(purlis_core::profilesignin::PROFILE_SIGN_IN)
}

/// **#10618: a chat its project's home starts is handed its profile's key**, in its program's
/// environment alone: nothing its start writes, tells its host or leaves to be kept holds the
/// value, and a screen of it is masked from before its program exists.
#[test]
fn a_home_hands_a_chats_program_its_profiles_key_and_keeps_it_nowhere() {
    purlis_core::unsteered!();
    let project = Project::on("codex");
    let home = Home::new();

    let spec = spec_on_a_key(
        &project,
        &asking(|_| {}),
        a_start_on_a_key(&project),
        &project.kit(),
        &home,
    )
    .expect("composed");

    let its = |env: &[(std::ffi::OsString, std::ffi::OsString)]| {
        env.iter().filter(|(_, value)| value == THE_KEY).count()
    };
    assert_eq!(its(&spec.env), 1, "its program has it");
    assert_eq!(its(spec.env_to_keep()), 0, "what is kept of it has not");
    assert!(!format!("{spec:?}").contains(THE_KEY), "nor what shows it");
    let recorded = serde_json::to_string(&*home.0.recorded.borrow()).unwrap();
    assert!(!recorded.is_empty() && !recorded.contains(THE_KEY));
    for folder in [project.root(), project.bin.path()] {
        assert!(!written_under(folder).contains(THE_KEY), "a file holds it");
    }
    assert_eq!(
        purlis_core::secrets::handedto::masked_for(project.root(), 3, &format!("key {THE_KEY}"))
            .as_deref(),
        Some("key ‹secret: work›"),
    );
}

/// A host that is not the project's home reads no key for a start, as before (#2036), and says
/// where it is read.
#[test]
fn a_host_that_is_not_the_home_starts_no_chat_on_a_key_and_reads_none() {
    purlis_core::unsteered!();
    let project = Project::on("codex");
    let host = a_host_that_confines();

    let refused = spec_on_a_key(
        &project,
        &asking(|_| {}),
        a_start_on_a_key(&project),
        &project.kit(),
        &host,
    )
    .unwrap_err();

    assert_eq!(refused, hoststart::NOT_HANDED);
    assert!(!a_key_was_read(&project));
    assert!(host.recorded.borrow().is_empty());
}

/// The key is read last: a start anything else refuses reads none.
#[test]
fn a_start_a_home_refuses_for_another_reason_reads_no_key() {
    purlis_core::unsteered!();
    let project = Project::on("codex");
    let plugin = project.root().join("tools/plugin");
    fs::create_dir_all(&plugin).unwrap();
    let kit = Kit {
        plugin: Some(plugin),
        ..project.kit()
    };

    let refused = spec_on_a_key(
        &project,
        &asking(|_| {}),
        a_start_on_a_key(&project),
        &kit,
        &Home::new(),
    )
    .unwrap_err();

    assert!(
        refused.contains("Install purlis outside the project"),
        "{refused}"
    );
    assert!(!a_key_was_read(&project));
}

/// #10618: a host that is the home as the start begins and no more, or that cannot tell, by the time
/// the key would be read, reads none.
#[test]
fn a_host_that_is_the_home_no_more_as_the_key_would_be_read_reads_none() {
    purlis_core::unsteered!();
    let project = Project::on("codex");
    let home = Home(a_host_that_confines(), std::cell::Cell::new(1));

    let refused = spec_on_a_key(
        &project,
        &asking(|_| {}),
        a_start_on_a_key(&project),
        &project.kit(),
        &home,
    )
    .unwrap_err();

    assert_eq!(refused, hoststart::NOT_HANDED);
    assert_eq!(
        home.0.confined.borrow().len(),
        1,
        "the premise: it came that far"
    );
    assert!(!a_key_was_read(&project));
}

/// A key kept in a keyring that cannot be read, as on a server with no desktop session, starts
/// nothing. What the keyring said is this machine's to log: who asked is told which key.
#[test]
fn a_key_in_a_keyring_that_cannot_be_read_starts_nothing_and_its_words_stay_here() {
    purlis_core::unsteered!();
    use purlis_core::secrets::{Ctx, Env, keyring};
    let project = Project::on("codex");
    let ready = a_start_on_a_key(&project);
    let ctx = Ctx::new(project.root(), Env::of(&[]));
    fs::write(
        ctx.local_registry(),
        serde_json::json!({"vaults": {"ring": {
            "provider": "keyring", "persona": "steward", "config": {},
        }}})
        .to_string(),
    )
    .unwrap();
    let stub = ctx.state.join(keyring::STUB_FILE);
    fs::create_dir_all(stub.parent().unwrap()).unwrap();
    fs::write(&stub, "no keyring").unwrap();

    let refused = spec_on_a_key(
        &project,
        &asking(|_| {}),
        signing_in_with(ready, "vault:ring/work"),
        &project.kit(),
        &Home::new(),
    )
    .unwrap_err();

    assert!(
        refused.contains("OPENAI_API_KEY ('work' in vault 'ring')"),
        "{refused}"
    );
    assert!(!refused.contains("keyring"), "its own words: {refused}");
}

/// A harness with no way to take a first message is not started with one, nor without it.
#[test]
fn a_first_message_for_a_harness_with_no_route_is_refused() {
    purlis_core::unsteered!();
    let project = Project::on("codex");
    let no_route = purlis_core::start::Ready {
        harness: None,
        ..a_sandboxed_opencode_start(&project)
    };

    let refused = hoststart::told_first(no_route, Some("carry on")).expect_err("refused");

    assert!(refused.contains("takes no first message"), "{refused}");
}

/// A start whose program did not start is known to the masks no more, and what the chat's earlier
/// run was handed still is, as its next start may draw it.
#[test]
fn what_a_start_was_handed_is_forgotten_where_it_did_not_start() {
    purlis_core::unsteered!();
    let project = Project::on("codex");
    let composed = |run: &str| {
        let start = asking(|start| {
            start.number = Some(3);
            start.run = Some(run.into());
        });
        let ready = a_start_on_a_key(&project);
        spec_on_a_key(&project, &start, ready, &project.kit(), &Home::new()).expect("composed");
        start
    };
    let drawn = || purlis_core::secrets::handedto::masked_for(project.root(), 3, THE_KEY);
    let first = composed("01J9RUN0000000000000000000");
    let next = composed("01J9RUN0000000000000000001");

    hoststart::did_not_start(project.root(), 3, &next);
    assert_eq!(drawn().as_deref(), Some("‹secret: work›"));

    hoststart::did_not_start(project.root(), 3, &first);
    assert_eq!(drawn().as_deref(), Some(THE_KEY));
}

/// A chat started again under its number while its earlier run was ending: that run's end leaves
/// what the new one was handed known to the masks.
#[test]
fn the_end_of_a_chats_earlier_run_leaves_the_key_of_its_next_one_masked() {
    purlis_core::unsteered!();
    use purlis_core::secrets::handedto;
    let project = Project::on("codex");
    let runs = ["01J9RUN0000000000000000000", "01J9RUN0000000000000000001"];
    for run in runs {
        let start = asking(|start| {
            start.number = Some(3);
            start.run = Some(run.into());
        });
        let ready = a_start_on_a_key(&project);
        spec_on_a_key(&project, &start, ready, &project.kit(), &Home::new()).expect("composed");
    }
    let over = |run| {
        handedto::forget_run(project.root(), 3, "01J9CHAT000000000000000000", Some(run));
        handedto::masked_for(project.root(), 3, THE_KEY)
    };

    assert_eq!(over(runs[0]).as_deref(), Some("‹secret: work›"));
    assert_eq!(over(runs[1]).as_deref(), Some(THE_KEY));
}

/// A key that cannot be read starts nothing, and the refusal names the profile and the key.
#[test]
fn a_home_that_cannot_read_a_profiles_key_starts_nothing_and_names_both() {
    purlis_core::unsteered!();
    let project = Project::on("codex");
    let home = Home::new();
    let ready = signing_in_with(a_start_on_a_key(&project), "vault:keys/elsewhere");

    let refused =
        spec_on_a_key(&project, &asking(|_| {}), ready, &project.kit(), &home).unwrap_err();

    for named in ["'work'", "'elsewhere'", "'keys'"] {
        assert!(refused.contains(named), "{named}: {refused}");
    }
    let recorded = serde_json::to_string(&*home.0.recorded.borrow()).unwrap();
    assert!(
        !recorded.contains("run.started"),
        "no run began: {recorded}"
    );
}

/// A start that fails once its key is read says and leaves nothing of the value: here a chat with
/// no id, whose key could not be named to mask it.
#[test]
fn a_start_that_fails_after_its_key_is_read_leaves_nothing_of_it() {
    purlis_core::unsteered!();
    let project = Project::on("codex");
    let home = Home::new();

    let refused = spec_on_a_key(
        &project,
        &asking(|start| start.program = None),
        a_start_on_a_key(&project),
        &project.kit(),
        &home,
    )
    .unwrap_err();

    assert!(a_key_was_read(&project), "the premise: it was read");
    assert!(!refused.contains(THE_KEY), "{refused}");
    let recorded = serde_json::to_string(&*home.0.recorded.borrow()).unwrap();
    assert!(!recorded.contains(THE_KEY), "{recorded}");
    for folder in [project.root(), project.bin.path()] {
        assert!(!written_under(folder).contains(THE_KEY), "a file holds it");
    }
}
