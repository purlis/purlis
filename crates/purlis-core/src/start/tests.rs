// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;
use crate::sandbox::Os;

#[test]
fn a_path_the_profile_declared_is_the_path_the_chat_gets_whole() {
    // The escape hatch charter-app#136 was asked to keep: the operator's own line wins,
    // and charter appends nothing to it.
    let declared = vec![
        ("FOO".to_owned(), "bar".to_owned()),
        ("PATH".to_owned(), "/only/this".to_owned()),
    ];
    assert_eq!(
        with_chat_path(declared.clone(), Some(Path::new("/app/charter"))),
        declared
    );
}

#[cfg(unix)]
#[test]
fn a_chat_with_no_declared_path_is_given_one_starting_in_charters_own_directory() {
    let env = with_chat_path(
        vec![("CHARTER_ROOT".to_owned(), "/plane".to_owned())],
        Some(Path::new("/app/bundle/charter")),
    );
    let path = env
        .iter()
        .find(|(name, _)| name == "PATH")
        .map(|(_, value)| value.as_str())
        .expect("a PATH was added");
    assert!(path.starts_with("/app/bundle:"), "{path}");
    assert!(path.contains("/usr/local/bin"), "{path}");
    let mut sorted = env.clone();
    sorted.sort();
    assert_eq!(env, sorted, "the same chat is the same launch");
}

#[cfg(unix)]
#[test]
fn a_persona_s_tools_go_first_in_front_of_charters_own_directory_and_a_declared_path() {
    let tools = (
        crate::sandbox::tools::FIRST_ON_PATH.to_owned(),
        "/p/.purlis/app/tools/devops/bin".to_owned(),
    );
    let path_of = |env: &[(String, String)]| {
        assert!(
            !env.iter()
                .any(|(name, _)| name == crate::sandbox::tools::FIRST_ON_PATH),
            "the hand-over never reaches the chat"
        );
        env.iter()
            .find(|(name, _)| name == "PATH")
            .map(|(_, value)| value.clone())
            .expect("a PATH")
    };
    let given = with_chat_path(vec![tools.clone()], Some(Path::new("/app/bundle/charter")));
    assert!(
        path_of(&given).starts_with("/p/.purlis/app/tools/devops/bin:/app/bundle:"),
        "{given:?}"
    );
    let declared = with_chat_path(
        vec![tools, ("PATH".to_owned(), "/only/this".to_owned())],
        Some(Path::new("/app/charter")),
    );
    assert_eq!(
        path_of(&declared),
        "/p/.purlis/app/tools/devops/bin:/only/this"
    );
}

#[test]
fn a_sandboxed_codex_chat_starts_only_on_a_sandbox_only_profile_and_says_the_way_out() {
    // #2037, ruled 2026-10-15.
    let refused = profile_refusal(Some(Harness::Codex), "codex", false, true, false, Os::Linux)
        .expect("refused");
    assert!(
        refused.contains("Make or choose a sandbox-only Codex profile"),
        "{refused}"
    );
    assert!(
        refused.contains(&crate::profilestore::sandbox_only::ask(Harness::Codex)),
        "{refused}"
    );
    assert_eq!(
        profile_refusal(
            Some(Harness::Codex),
            "codex-sandbox",
            true,
            true,
            false,
            Os::Linux
        ),
        None
    );
    // Without the sandbox, a Codex chat runs on the person's own profiles as before.
    assert_eq!(
        profile_refusal(
            Some(Harness::Codex),
            "codex",
            false,
            false,
            false,
            Os::Linux
        ),
        None
    );
    // opencode is not held to it, nor Claude Code off Linux.
    assert_eq!(
        profile_refusal(
            Some(Harness::Opencode),
            "opencode",
            false,
            true,
            false,
            Os::Linux
        ),
        None
    );
    assert_eq!(
        profile_refusal(
            Some(Harness::ClaudeCode),
            "claude",
            false,
            true,
            false,
            Os::MacOs
        ),
        None
    );
}

#[test]
fn on_linux_a_sandboxed_claude_code_chat_starts_only_on_a_sandbox_only_profile_and_says_the_way_out()
 {
    // ADR 0067 as amended 2026-11-10: on a person's own Linux machine a sandboxed Claude Code
    // chat runs inside purlis's own wrap, on a profile for sandboxed chats only, as Codex does.
    let refused = profile_refusal(
        Some(Harness::ClaudeCode),
        "claude",
        false,
        true,
        false,
        Os::Linux,
    )
    .expect("refused");
    assert!(refused.contains("on Linux"), "{refused}");
    assert!(
        refused.contains("Make or choose a sandbox-only Claude Code profile"),
        "{refused}"
    );
    assert!(
        refused.contains(&crate::profilestore::sandbox_only::ask(Harness::ClaudeCode)),
        "{refused}"
    );
    assert_eq!(
        profile_refusal(
            Some(Harness::ClaudeCode),
            "claude-sandbox",
            true,
            true,
            false,
            Os::Linux
        ),
        None
    );
    // Without the sandbox it starts on the person's own profiles as before.
    assert_eq!(
        profile_refusal(
            Some(Harness::ClaudeCode),
            "claude",
            false,
            false,
            false,
            Os::Linux
        ),
        None
    );
}

#[test]
fn a_sandbox_only_profile_never_starts_a_chat_without_the_sandbox() {
    let refused = profile_refusal(
        Some(Harness::Codex),
        "codex-sandbox",
        true,
        false,
        false,
        Os::Linux,
    )
    .expect("refused");
    assert!(refused.contains("for sandboxed chats only"), "{refused}");
    assert!(refused.contains("Start it sandboxed"), "{refused}");
}

#[test]
fn on_a_runner_a_claude_code_chat_starts_only_wrapped_and_says_so() {
    // #4083, ruled 2026-10-30: a Claude Code profile on a runner is for wrapped chats only, as
    // a sandboxed Codex chat's is (D-88q), so no unsandboxed chat loads what a wrapped one wrote.
    let refused = profile_refusal(
        Some(Harness::ClaudeCode),
        "claude",
        false,
        false,
        true,
        Os::Linux,
    )
    .expect("refused");
    assert!(refused.contains("on a runner"), "{refused}");
    assert!(
        refused.contains("only inside purlis's sandbox"),
        "{refused}"
    );
    assert!(refused.contains("nothing was started"), "{refused}");
    // Sandboxed, it starts; a profile for sandboxed chats only changes nothing there.
    assert_eq!(
        profile_refusal(
            Some(Harness::ClaudeCode),
            "claude",
            false,
            true,
            true,
            Os::Linux
        ),
        None
    );
    // On a person's own machine it starts without the sandbox as before.
    assert_eq!(
        profile_refusal(
            Some(Harness::ClaudeCode),
            "claude",
            false,
            false,
            false,
            Os::Linux
        ),
        None
    );
}

#[test]
fn on_a_runner_no_chat_of_any_harness_starts_without_the_sandbox() {
    // Ruled 2026-11-08: every harness on a runner, a declared one with no adapter too, starts
    // inside purlis's sandbox or not at all. The runner's mark stays as a backstop.
    for (harness, name) in [
        (Some(Harness::Codex), "codex"),
        (Some(Harness::Opencode), "opencode"),
        (Some(Harness::ClaudeCode), "claude"),
    ] {
        let refused =
            profile_refusal(harness, name, false, false, true, Os::Linux).expect("refused");
        assert!(refused.contains("on a runner"), "{refused}");
        assert!(refused.contains("nothing was started"), "{refused}");
        assert!(refused.contains("Start it sandboxed"), "{refused}");
        assert_eq!(
            profile_refusal(harness, name, false, false, false, Os::Linux),
            None
        );
    }
    // A sandboxed Codex chat keeps its own rule there; a sandboxed opencode chat starts.
    assert_eq!(
        profile_refusal(
            Some(Harness::Opencode),
            "opencode",
            false,
            true,
            true,
            Os::Linux
        ),
        None
    );
    // A declared harness has no adapter, so no sandbox: it never starts on a runner, and the
    // refusal says where it can run instead of asking for a sandbox it cannot have.
    let declared = profile_refusal(None, "aider", false, false, true, Os::Linux).expect("refused");
    assert!(declared.contains("on a runner"), "{declared}");
    assert!(declared.contains("cannot sandbox"), "{declared}");
    assert!(!declared.contains("Start it sandboxed"), "{declared}");
    assert_eq!(
        profile_refusal(None, "aider", false, false, false, Os::Linux),
        None
    );
}

/// A start that runs `harness`, as far as its first message goes.
fn a_start_of(harness: Option<Harness>) -> Ready {
    Ready {
        program: "the-harness".into(),
        command: Vec::new(),
        args: vec!["--session-id".into(), "one".into()],
        env: Vec::new(),
        cwd: None,
        harness,
        declared: None,
        session: None,
        how: Reopened::Fresh(crate::reopen::Fresh::NoConversationRecorded),
        plugins: Default::default(),
        sandbox: None,
        unsandboxed: None,
        floorless: None,
        notices: Vec::new(),
        agents_md: Vec::new(),
        sign_in: None,
        first_message: None,
        for_a_runner: false,
    }
}

#[test]
fn every_harness_purlis_starts_takes_its_first_message_on_its_command_line() {
    // So a home, which types nothing blind, can hand one to each of them (#10618).
    for harness in Harness::ALL {
        let told = a_start_of(Some(harness))
            .told("Look at the failing test")
            .unwrap_or_else(|_| panic!("{} has no route for one", harness.name()));
        assert_eq!(told.args[..2], ["--session-id", "one"]);
        assert_eq!(
            told.args.last().map(String::as_str),
            Some("Look at the failing test"),
            "last on its line"
        );
        assert_eq!(
            told.first_message.as_deref(),
            Some("Look at the failing test")
        );
    }
}

#[test]
fn a_start_with_no_route_for_a_first_message_is_given_back_as_it_was() {
    let start = a_start_of(None);
    assert_eq!(start.clone().told("Look at it"), Err(start));
}
