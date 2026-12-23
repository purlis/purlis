// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A declared tool that is not armed in a chat (#8669): the refusal of a `secret exec` of it
//! names the one condition that fails on this machine, and the press or setting that fixes it,
//! never the whole list of them.

use std::path::{Path, PathBuf};

use super::super::persona::digest_of;
use super::super::policy::{Locks, set_for_this_test};
use super::{Asked, SEARCH_HERE, TEMPS_HERE, Tool, declared};

const ONLY_TOOLS: &str = "[sandbox]\nmode = \"on\"\negress = []\n\n[sandbox.personas.devops]\n\
                          tools = { kubectl = { vault = \"devops\", as = \"KUBECONFIG file\", \
                          key = \"kubeconfig\" } }\n";

/// A project at `root` that declares devops's `kubectl`, a machine whose search path is
/// `search` alone, and the locks `locks`: the tool as the project lists it.
struct Here {
    _dir: tempfile::TempDir,
    root: PathBuf,
    machine: PathBuf,
}

impl Here {
    fn new(locks: Locks) -> Self {
        let dir = tempfile::tempdir().expect("a folder");
        let root = dir.path().join("project");
        let machine = dir.path().join("machine");
        std::fs::create_dir_all(&root).expect("dir");
        std::fs::create_dir_all(&machine).expect("dir");
        std::fs::write(crate::names::manifest(&root), ONLY_TOOLS).expect("written");
        set_for_this_test(locks);
        TEMPS_HERE.with(|temps| *temps.borrow_mut() = Some(Vec::new()));
        SEARCH_HERE.with(|dirs| *dirs.borrow_mut() = Some(vec![machine.clone()]));
        Self {
            _dir: dir,
            root,
            machine,
        }
    }

    fn listed(&self) -> Vec<Tool> {
        let said = super::super::Plane::read(&self.root).said();
        said.policy.expect("on").personas["devops"].tools.clone()
    }

    /// The person here presses Allow on devops's hosts and tools as listed now.
    fn allow(&self) {
        super::super::local::allow_persona_hosts(
            &self.root,
            "devops",
            &digest_of(&[], &self.listed(), false),
        )
        .expect("kept");
    }

    /// The refusal a `secret exec` of `kubectl` gets in a chat whose start armed nothing.
    fn refusal(&self) -> String {
        let file = vec!["KUBECONFIG=kubeconfig".to_owned()];
        let asked = Asked {
            vault: "devops",
            env: &[],
            file: &file,
            dotenv: &[],
            program: "kubectl",
        };
        declared(Some(&self.root), &[], &self.listed(), "devops", &asked).expect_err("not armed")
    }
}

impl Drop for Here {
    fn drop(&mut self) {
        set_for_this_test(Locks::none());
        TEMPS_HERE.with(|temps| *temps.borrow_mut() = None);
        SEARCH_HERE.with(|dirs| *dirs.borrow_mut() = None);
    }
}

fn program(dir: &Path, name: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(dir).expect("dir");
    let path = dir.join(name);
    std::fs::write(&path, "#!/bin/sh\n").expect("written");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).expect("mode");
    path
}

/// What a refusal that names one condition must not say: the list of all three.
fn names_no_other_condition(why: &str) {
    assert!(!why.contains("it runs only once"), "{why}");
}

#[test]
fn a_tool_never_allowed_here_says_its_allow_is_a_press_apart_from_the_vault_s() {
    let here = Here::new(Locks::none());
    program(&here.machine, "kubectl");
    let why = here.refusal();
    assert!(
        why.contains("kubectl is devops's tool, and it is not armed in this chat"),
        "{why}"
    );
    assert!(
        why.contains(
            "devops's tool kubectl is declared, and only this machine's Allow of that line is left"
        ),
        "{why}"
    );
    assert!(why.contains("apart from any vault's"), "{why}");
    assert!(
        why.contains("the persona's row in Asks, under the ✋ in the purlis window"),
        "{why}"
    );
    assert!(why.contains("start the chat again"), "{why}");
    assert!(!why.contains("policy"), "{why}");
    assert!(!why.contains("was found"), "{why}");
    names_no_other_condition(&why);
}

/// An Allow kept before lines had states (#10138), of a list without the tool: the line waits,
/// and is said to in the same fixed words.
#[test]
fn a_tool_allowed_before_its_list_changed_says_its_line_waits_for_the_allow() {
    let here = Here::new(Locks::none());
    program(&here.machine, "kubectl");
    super::super::local::allow_persona_hosts(&here.root, "devops", &digest_of(&[], &[], false))
        .expect("kept");
    let why = here.refusal();
    assert!(
        why.contains("only this machine's Allow of that line is left"),
        "{why}"
    );
    assert!(why.contains("Settings › Sandbox"), "{why}");
    names_no_other_condition(&why);
}

#[test]
fn a_tool_policy_forbids_says_so_and_who_set_it_and_nothing_else() {
    let here = Here::new(Locks::parse(
        r#"{"sandbox": {"persona-tools": false}}"#,
        Path::new("/etc/purlis/policy.json"),
    ));
    program(&here.machine, "kubectl");
    here.allow();
    let why = here.refusal();
    assert!(why.contains("policy forbids a persona's tools"), "{why}");
    assert!(why.contains("Locked by policy"), "{why}");
    assert!(!why.contains("Allow of that line"), "{why}");
    names_no_other_condition(&why);
}

#[test]
fn a_tool_whose_program_is_nowhere_says_which_folders_were_searched() {
    let here = Here::new(Locks::none());
    here.allow();
    let why = here.refusal();
    assert!(
        why.contains(&format!(
            "no program named kubectl was found on this machine: the folders searched were {}",
            here.machine.display()
        )),
        "{why}"
    );
    assert!(!why.contains("Allow of that line"), "{why}");
    names_no_other_condition(&why);
}

#[test]
fn a_tool_found_only_where_a_chat_writes_says_where_and_to_move_it() {
    let here = Here::new(Locks::none());
    let inside = here.root.join("bin");
    let planted = program(&inside, "kubectl");
    SEARCH_HERE.with(|dirs| *dirs.borrow_mut() = Some(vec![inside.clone()]));
    here.allow();
    let why = here.refusal();
    assert!(
        why.contains(&format!(
            "kubectl was found only at {}, in a folder a chat may write",
            planted.display()
        )),
        "{why}"
    );
    assert!(why.contains("Move it to a folder no chat writes"), "{why}");
    names_no_other_condition(&why);
}

#[test]
fn a_tool_whose_conditions_all_hold_now_says_only_a_new_start_arms_it() {
    let here = Here::new(Locks::none());
    program(&here.machine, "kubectl");
    here.allow();
    let why = here.refusal();
    assert!(why.contains("it started before kubectl could be"), "{why}");
    assert!(why.contains("Start the chat again"), "{why}");
}

#[test]
fn a_runner_s_refusal_still_names_every_condition_since_its_allow_is_its_desktop_s() {
    let here = Here::new(Locks::none());
    let file = vec!["KUBECONFIG=kubeconfig".to_owned()];
    let asked = Asked {
        vault: "devops",
        env: &[],
        file: &file,
        dotenv: &[],
        program: "kubectl",
    };
    let why = declared(None, &[], &here.listed(), "devops", &asked).expect_err("not armed");
    assert!(
        why.contains("it runs only once devops's hosts and tools"),
        "{why}"
    );
}

/// #10239: a runner whose kept answers could not be read takes no desktop's Allow of a line with no
/// answer there. Its refusal says so, and what the person can do, since their desktop shows the
/// line allowed. Its log names the file.
#[test]
fn a_runner_that_could_not_read_its_answers_says_so_in_its_refusal() {
    let here = Here::new(Locks::none());
    let file = vec!["KUBECONFIG=kubeconfig".to_owned()];
    let asked = Asked {
        vault: "devops",
        env: &[],
        file: &file,
        dotenv: &[],
        program: "kubectl",
    };
    let refused = || {
        super::declared_on_a_runner(&here.root, &[], &here.listed(), "devops", &asked)
            .expect_err("not armed")
    };
    assert!(!refused().contains("could not be read"), "{}", refused());

    here.allow();
    let kept = super::super::local::path(&here.root);
    std::fs::write(&kept, "damaged").expect("damaged");
    for when in ["as it was found", "once set aside"] {
        let why = refused();
        assert!(why.contains("could not be read"), "{when}: {why}");
        assert!(
            why.contains("Settings › Sandbox on that machine"),
            "{when}: {why}"
        );
        super::super::local::count(&here.root, super::super::local::Started::Sandboxed)
            .expect("counted");
    }
    let logged = super::super::persona::word_not_taken(&here.root, "devops", &["kubectl"]);
    assert!(logged.contains(&kept.display().to_string()), "{logged}");
    assert!(logged.contains("kubectl"), "{logged}");

    // A line refused there is that, not a lost answer.
    let shown = super::super::persona::shown(&here.root).remove(0);
    super::super::persona::keep_line(
        &here.root,
        &shown,
        "kubectl",
        &shown.lines[0].digest,
        super::super::persona::Press::Refuse,
    )
    .expect("kept");
    assert!(!refused().contains("could not be read"), "{}", refused());
}

/// A vault's Allow arms no tool: the tools declared with the vault wait until this machine
/// allows the persona's hosts and tools, and only those declared with that vault.
#[test]
fn the_tools_declared_with_a_vault_wait_until_this_machine_allows_them() {
    let here = Here::new(Locks::none());
    program(&here.machine, "kubectl");
    let waiting = |vault| crate::secrets::brokered::tools_waiting_with(&here.root, "devops", vault);
    assert_eq!(waiting("devops"), ["kubectl"]);
    assert_eq!(waiting("other"), Vec::<String>::new());
    here.allow();
    assert_eq!(waiting("devops"), Vec::<String>::new());
}
