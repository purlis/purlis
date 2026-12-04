// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;
use purlis_core::harness::Harness;
use purlis_core::skills::{Running, for_use_skill};

fn skill(dir: &std::path::Path, folder: &str, text: &str) {
    std::fs::create_dir_all(dir.join(folder)).unwrap();
    std::fs::write(dir.join(folder).join("SKILL.md"), text).unwrap();
}

#[test]
fn the_window_is_shown_the_chats_skills_with_what_each_takes_and_its_budget() {
    let tmp = tempfile::tempdir().unwrap();
    let built_in = tmp.path().join("plugin/skills");
    let root = tmp.path().join("plane");
    skill(
        &built_in,
        "handoff",
        "---\nname: handoff\ndescription: Hands off.\n---\n",
    );
    skill(
        &root.join("skills"),
        "review",
        "---\nname: review\ndescription: Reviews.\narguments: [pr, focus]\n---\n",
    );
    skill(
        &root.join("skills"),
        "release",
        "---\nname: release\ndescription: Releases.\nargument-hint: <version>\n\
         disable-model-invocation: true\n---\n",
    );
    let skills = for_use_skill(&Running {
        plane: &root,
        workspace: None,
        persona: None,
        harness: Harness::ClaudeCode,
        built_in: Some(&built_in),
        plane_skills: true,
        start: None,
    });

    let shown = shown(Some(&skills));

    assert!(shown.known);
    let names: Vec<&str> = shown.skills.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["handoff", "release", "review"]);
    let release = &shown.skills[1];
    assert!(release.manual);
    assert!(release.takes_arguments, "it says what to pass");
    assert!(!shown.skills[0].takes_arguments);
    assert_eq!(release.hint.as_deref(), Some("<version>"));
    assert_eq!(release.level, Level::Project);
    assert_eq!(release.label, "project");
    assert_eq!(shown.skills[2].arguments, ["pr", "focus"]);
    assert_eq!(
        shown.budget,
        Some(SkillBudget {
            skills: 2,
            // Claude Code's limit counts whole lines: each name, and 23 around it.
            chars: u32::try_from("handoffHands off.".len() + "reviewReviews.".len() + 2 * 23)
                .unwrap(),
            manual: 1,
            most_skills: 60,
            most_chars: 15_000,
            workspace: None,
            warns: None,
            hidden: 0,
            still_over: None,
            pinned_by: Vec::new(),
            pins_together: None,
            drops: None,
            twins: None,
        })
    );
    assert!(shown.skills.iter().all(|one| one.hidden.is_none()));
}

#[test]
fn a_chat_on_no_tool_purlis_knows_is_offered_nothing_and_has_no_budget() {
    let shown = shown(None);
    assert!(!shown.known);
    assert!(shown.skills.is_empty());
    assert_eq!(shown.budget, None);
}

#[test]
fn a_chat_with_no_id_yet_has_nothing_typed_and_says_so() {
    // SK-38: its prompts are digested under its id, so with none no run could ever be matched.
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("plane");
    skill(
        &root.join("skills"),
        "review",
        "---\nname: review\ndescription: Reviews.\n---\n",
    );
    let skills = for_use_skill(&Running {
        plane: &root,
        workspace: None,
        persona: None,
        harness: Harness::Codex,
        built_in: None,
        plane_skills: true,
        start: None,
    });

    let refused = typing_of(&skills, None, "review", &[]).unwrap_err();
    assert_eq!(refused, NOT_STARTED);

    let salt = purlis_core::skillspan::PromptSalt::of_key("01JB00000000000000000000C4").unwrap();
    let typing = typing_of(&skills, Some(&salt), "review", &[]).expect("typed with an id");
    assert_eq!(typing.text, "$review");
}

#[test]
fn the_budget_names_the_workspace_and_the_persona_that_pin_a_skill_sk15d() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("plane");
    std::fs::create_dir_all(root.join("workspaces/ops")).unwrap();
    std::fs::write(
        root.join("workspaces/ops/workspace.json"),
        r#"{"settings": {"skills": {"pinned": ["review"]}}}"#,
    )
    .unwrap();
    skill(
        &root.join("skills"),
        "review",
        "---\nname: review\ndescription: Reviews.\n---\n",
    );
    let skills = for_use_skill(&Running {
        plane: &root,
        workspace: Some("ops"),
        persona: None,
        harness: Harness::ClaudeCode,
        built_in: None,
        plane_skills: true,
        start: None,
    });

    let budget = shown(Some(&skills)).budget.unwrap();

    assert_eq!(
        budget.pinned_by,
        [crate::skillchange::SkillPinner::Workspace {
            name: "ops".to_owned()
        }]
    );
}

/// #3445: a chat whose start the plane's skills did not reach was
/// handed the built-in skills alone, so Use skill… offers those alone.
#[test]
fn a_chat_its_plane_skills_did_not_reach_is_offered_the_built_in_skills_alone() {
    let tmp = tempfile::tempdir().unwrap();
    let built_in = tmp.path().join("plugin/skills");
    let root = tmp.path().join("plane");
    skill(
        &built_in,
        "handoff",
        "---\nname: handoff\ndescription: Hands off.\n---\n",
    );
    skill(
        &root.join("skills"),
        "review",
        "---\nname: review\ndescription: Reviews.\n---\n",
    );
    let skills = for_use_skill(&Running {
        plane: &root,
        workspace: None,
        persona: None,
        harness: Harness::ClaudeCode,
        built_in: Some(&built_in),
        plane_skills: false,
        start: None,
    });

    let shown = shown(Some(&skills));

    let names: Vec<&str> = shown.skills.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["handoff"]);
}

/// #3391: forty pins of the workspace's and thirty of the persona's, each list read alone, are
/// past the 64 a chat reads together: the budget names both and how many each pins.
#[test]
fn the_budget_says_a_workspace_and_a_persona_pin_past_64_together_3391() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("plane");
    std::fs::create_dir_all(root.join("workspaces/ops")).unwrap();
    let names = |from: usize, to: usize| -> Vec<String> {
        (from..to).map(|at| format!("pin-{at:02}")).collect()
    };
    let quoted: Vec<String> = names(0, 40).iter().map(|n| format!("{n:?}")).collect();
    std::fs::write(
        root.join("workspaces/ops/workspace.json"),
        format!(
            r#"{{"settings": {{"skills": {{"pinned": [{}]}}}}}}"#,
            quoted.join(", ")
        ),
    )
    .unwrap();
    std::fs::create_dir_all(root.join("personas/reviewer")).unwrap();
    std::fs::write(
        root.join("personas/reviewer/persona.md"),
        format!(
            "---\nname: reviewer\nrole: Reviews.\npinned-skills: {}\n---\n\nReviews.\n",
            names(40, 70).join(", ")
        ),
    )
    .unwrap();
    let chat = |persona| {
        for_use_skill(&Running {
            plane: &root,
            workspace: Some("ops"),
            persona,
            harness: Harness::ClaudeCode,
            built_in: None,
            plane_skills: true,
            start: None,
        })
    };

    let budget = shown(Some(&chat(Some("reviewer")))).budget.unwrap();

    use crate::skillchange::{SkillPinner, SkillPinsHeld, SkillPinsTogether};
    assert_eq!(
        budget.pins_together,
        Some(SkillPinsTogether {
            held: vec![
                SkillPinsHeld {
                    by: SkillPinner::Workspace {
                        name: "ops".to_owned()
                    },
                    pins: 40
                },
                SkillPinsHeld {
                    by: SkillPinner::Persona {
                        name: "reviewer".to_owned()
                    },
                    pins: 30
                },
            ],
            most: 64,
        })
    );
    // Each pinner alone is accepted.
    for by in [
        purlis_core::skills::PinnedBy::Workspace("ops".to_owned()),
        purlis_core::skills::PinnedBy::Persona("reviewer".to_owned()),
    ] {
        assert_eq!(crate::skillchange::pins_refused(&root, &by), None);
    }
    assert_eq!(shown(Some(&chat(None))).budget.unwrap().pins_together, None);
}

/// #4218 (SK-15h): a runner's chat is offered the skills its runner said it armed it with, by
/// name and level, with no budget, which this window does not know; one whose runner said none
/// (a runner before 1.77) is offered nothing and told why, never shown an empty set.
#[test]
fn a_runners_chat_is_offered_what_its_runner_said_or_told_its_runner_said_nothing_4218() {
    let said =
        crate::chats::RunnersWord::Said(vec![purlis_session_protocol::session::ArmedSkill {
            name: "deploy".into(),
            level: "project".into(),
        }]);

    let shown = from_its_runner(&said, Some(Harness::ClaudeCode), Some("alpha"));

    assert!(shown.known);
    let skills: Vec<(&str, &str)> = shown
        .skills
        .iter()
        .map(|one| (one.name.as_str(), one.label.as_str()))
        .collect();
    assert_eq!(skills, [("deploy", "project")]);
    assert_eq!(shown.budget, None);

    let not_said = from_its_runner(
        &crate::chats::RunnersWord::NotSaid,
        Some(Harness::ClaudeCode),
        None,
    );
    assert!(!not_said.known);
    assert!(not_said.skills.is_empty());
    assert_eq!(
        not_said.none_because.as_deref(),
        Some(NOT_SAID_BY_ITS_RUNNER)
    );
}

/// #6196: a session that is not among the core's open chats (its chat restarted, ended, or was
/// replaced on resume) is told that it isn't running, by Use skill…'s refusal and by the list it
/// offers, each in words true where they are said, never that it runs no tool purlis knows: it
/// ran one, and its run is what ended.
#[test]
fn a_chat_no_longer_open_is_told_it_is_not_running_never_that_it_runs_no_tool_6196() {
    let dir = tempfile::tempdir().expect("a directory");
    let root = dir.path().join("project");
    std::fs::create_dir_all(&root).expect("the project");
    std::fs::write(purlis_core::names::manifest(&root), "schema = 1\n").expect("its file");
    let planes = crate::planes::Planes::telling(
        std::sync::Arc::new(|_| {}),
        crate::Shipped::default(),
        None,
    );
    let held = planes.held(&planes.open(&root)).expect("held");
    let ended = 4;
    assert!(
        held.chats().skills_of(ended).is_none(),
        "no chat {ended} is open"
    );

    let refused = skill_used(&held, ended, "review", &[], &|_| Ok(())).unwrap_err();
    assert_eq!(refused, NOT_RUNNING);

    let shown = skills_shown(&held, ended);
    assert!(!shown.known);
    // Nothing is picked yet where the list says it: it says nothing of what was typed.
    assert_eq!(shown.none_because.as_deref(), Some(NOT_RUNNING_LISTED));
}

/// #2786: the window reads every open chat's set in one ask, `chats_skills`, as each would be
/// read alone: each session asked answered in the order asked, by what `chat_skills` says of it.
#[test]
fn the_open_chats_skills_are_read_in_one_ask_each_as_it_would_be_read_alone_2786() {
    let dir = tempfile::tempdir().expect("a directory");
    let root = dir.path().join("project");
    std::fs::create_dir_all(&root).expect("the project");
    std::fs::write(purlis_core::names::manifest(&root), "schema = 1\n").expect("its file");
    let planes = crate::planes::Planes::telling(
        std::sync::Arc::new(|_| {}),
        crate::Shipped::default(),
        None,
    );
    let held = planes.held(&planes.open(&root)).expect("held");

    let each = skills_of_each(&held, &[7, 3, 5]);

    assert_eq!(
        each.iter().map(|one| one.session).collect::<Vec<_>>(),
        [7, 3, 5]
    );
    for one in &each {
        assert_eq!(one.skills, skills_shown(&held, one.session));
    }
    assert!(skills_of_each(&held, &[]).is_empty());
}
