// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Every command that writes a Project or Workspace setting asks for the calling window, and
//! no other command that names a project is left unlisted (#10003).

/// **Every command that writes a Project or Workspace setting** (#10003), with the source file
/// it is defined in: each takes the calling window and asks
/// [`written_from`](super::written_from) first, and none is served over the session link
/// (`purlis_session_protocol::ui::window_only`). The tests below
/// fail when one of them lacks the check, and when a command of the app that names a project
/// is neither here nor in [`NOT_SETTINGS_WRITES`].
const WINDOW_CHECKED_WRITES: &[(&str, &str)] = &[
    ("settings.rs", "save_project_settings"),
    ("settings.rs", "move_project_settings"),
    ("settings.rs", "add_project_forge"),
    ("settings.rs", "remove_project_forge"),
    ("settings.rs", "add_project_profile"),
    ("settings.rs", "remove_project_profile"),
    ("settings.rs", "rename_project_profile"),
    ("settings.rs", "add_sandbox_host"),
    ("settings.rs", "remove_sandbox_host"),
    ("settings.rs", "confirm_sandbox_host"),
    ("settings.rs", "save_workspace_settings"),
    ("sandboxing.rs", "revoke_sandbox_grant"),
    ("personas.rs", "persona_set_profile"),
    ("extensions.rs", "theme_choose"),
    ("extensions.rs", "theme_levels_adopt"),
    ("themegallery.rs", "theme_choose_option"),
    ("dockerpools.rs", "set_project_chats_run_on"),
    ("dockerpools.rs", "set_chats_run_on"),
    ("dockerpools.rs", "follow_project_chats_run_on"),
    ("dockerpools.rs", "set_send_leaves_out"),
    ("dockerpools.rs", "set_send_from_forge"),
    ("saving.rs", "choose_plane_mode"),
    ("hibernation.rs", "set_hibernate_after"),
    ("chatcard.rs", "set_task_screens"),
    ("sandboxing.rs", "list_grantable_folder"),
    ("sandboxing.rs", "unlist_grantable_folder"),
    ("yoursandbox.rs", "confirm_sandbox_level"),
];

/// The source of a file [`WINDOW_CHECKED_WRITES`] names.
fn source_of(file: &str) -> &'static str {
    match file {
        "settings.rs" => include_str!("../../settings.rs"),
        "sandboxing.rs" => include_str!("../../sandboxing.rs"),
        "personas.rs" => include_str!("../../personas.rs"),
        "extensions.rs" => include_str!("../../extensions.rs"),
        "themegallery.rs" => include_str!("../../themegallery.rs"),
        "dockerpools.rs" => include_str!("../../dockerpools.rs"),
        "saving.rs" => include_str!("../../saving.rs"),
        "hibernation.rs" => include_str!("../../hibernation.rs"),
        "chatcard.rs" => include_str!("../../chatcard.rs"),
        "yoursandbox.rs" => include_str!("../../yoursandbox.rs"),
        other => panic!("the table names {other}, which this test does not read"),
    }
}

/// The text of command `name` in `source`, from its `fn` line to its closing brace.
fn command_text<'a>(source: &'a str, name: &str) -> &'a str {
    let start = source
        .find(&format!("pub async fn {name}("))
        .or_else(|| source.find(&format!("pub fn {name}(")))
        .or_else(|| source.find(&format!("pub(crate) async fn {name}(")))
        .unwrap_or_else(|| panic!("no command {name} found"));
    let rest = &source[start..];
    let end = rest.find("\n}\n").unwrap_or(rest.len());
    &rest[..end]
}

/// Every command declared in `source`, by name, with its parameter list.
fn commands_in(source: &str) -> Vec<(&str, &str)> {
    source
        // Spelled in two halves, so this line is no marker of its own.
        .split(concat!("#[tauri::", "command]"))
        .skip(1)
        .filter_map(|after| {
            let at = after.find("fn ")? + 3;
            let rest = &after[at..];
            let name = &rest[..rest.find('(')?];
            let params = &rest[..rest.find(") ->").or_else(|| rest.find(")\n"))?];
            Some((name, params))
        })
        .collect()
}

/// #10003: a Project or Workspace settings write that does not take the calling window, or
/// takes it and never asks the window check, is caught here.
#[test]
fn every_project_and_workspace_settings_write_takes_the_calling_window_and_checks_it() {
    let unchecked: Vec<&str> = WINDOW_CHECKED_WRITES
        .iter()
        .filter(|(file, name)| {
            let text = command_text(source_of(file), name);
            !(text.contains("window: tauri::Window")
                && text.contains("settings::written_from(&window, "))
        })
        .map(|(_, name)| *name)
        .collect();
    assert!(
        unchecked.is_empty(),
        "these settings writes skip the window check: {unchecked:?}"
    );
}

/// #10003: none of them is served over the session link either.
#[test]
fn every_project_and_workspace_settings_write_is_refused_over_the_session_link() {
    let served: Vec<&str> = WINDOW_CHECKED_WRITES
        .iter()
        .map(|(_, name)| *name)
        .filter(|name| !purlis_session_protocol::ui::window_only(name))
        .collect();
    assert!(
        served.is_empty(),
        "these settings writes are served over the session link: {served:?}"
    );
}

/// **Every app command that names a project and is no Project or Workspace settings write**
/// (#10003), by the source file it is in (from `src/`), with why. With
/// [`WINDOW_CHECKED_WRITES`] it accounts for every command here that takes a `PlaneId`, so a
/// new one is either checked or named here with its reason.
const NOT_SETTINGS_WRITES: &[(&str, &str, &[&str])] = &[
    (
        "activity.rs",
        "reads, and writes nothing",
        &["activity", "activity_chat"],
    ),
    (
        "agentidentity.rs",
        "an agent identity on this machine, not a setting",
        &["agent_identities", "agent_identity_remove"],
    ),
    (
        "alerts.rs",
        "puts away a Notice",
        &["put_away_left_messages", "put_away_arrived_files"],
    ),
    (
        "artifact_search.rs",
        "a workspace's artifacts",
        &["artifact_search"],
    ),
    (
        "artifactdiscuss.rs",
        "a workspace's artifacts",
        &["artifact_discuss"],
    ),
    (
        "artifacts.rs",
        "a workspace's artifacts and their pins",
        &[
            "artifact_pins",
            "artifact_about",
            "artifact_repin",
            "artifact_unpin",
            "artifact_open",
            "artifact_pin_ask",
            "artifact_pin",
            "artifact_reorder",
            "artifact_preview_open",
        ],
    ),
    (
        "asking.rs",
        "the person's answer to an ask: a consent, not a setting",
        &[
            "pending_asks",
            "asks_waiting",
            "answer_ask",
            "forget_sandbox_block",
            "persona_allow_not_now",
        ],
    ),
    ("asknotify.rs", "the window's own state", &["inbox_shown"]),
    ("askplaces.rs", "reads, and writes nothing", &["ask_places"]),
    (
        "askrules.rs",
        "the person's answer to an ask: a consent, not a setting",
        &["ask_answered", "rule_made", "end_cool_off"],
    ),
    (
        "autosave.rs",
        "fetches the project's remote",
        &["plane_fetch"],
    ),
    (
        "awayrunners.rs",
        "reads, and writes nothing",
        &["runners_away"],
    ),
    ("blockedsave.rs", "opens a file", &["open_blocked_file"]),
    ("blockways.rs", "tells a chat", &["tell_chat_blocked"]),
    (
        "browserproof.rs",
        "a chat's browser",
        &[
            "browser_proof_requests",
            "show_browser_proof",
            "attach_browser_proof",
        ],
    ),
    (
        "browsers.rs",
        "a chat's browser",
        &["open_browser", "go_browser", "hand_browser_to_chat"],
    ),
    (
        "buildslots.rs",
        "reads, and writes nothing",
        &["build_slots"],
    ),
    (
        "changes.rs",
        "a cross-repo change's forge acts",
        &[
            "change_push_question",
            "change_push",
            "change_land_question",
            "change_land",
        ],
    ),
    (
        "chatbrowsers.rs",
        "a chat's browser and its site asks",
        &[
            "chat_browser_timeline",
            "chat_browser_timeline_shot",
            "chat_browsers",
            "browser_viewed",
            "browsers_taken_back",
            "allow_chat_browser",
            "keep_chat_browser_off",
            "answer_pool_login",
            "allow_browser_sites",
            "allow_person_browser_sites",
            "keep_browser_sites_blocked",
            "browsers_at_quit",
            "put_away_browsers_at_quit",
            "pin_chat_browser",
        ],
    ),
    (
        "chatcard.rs",
        "reads, and writes nothing",
        &[
            "closed_chats",
            "chat_by_number",
            "chat_by_id",
            "chat_screen",
            "task_screens",
        ],
    ),
    (
        "chatlog.rs",
        "reads, and writes nothing",
        &["chat_log", "chat_blocks"],
    ),
    (
        "chatpush.rs",
        "the person's answer to an ask: a consent, not a setting",
        &["allow_chat_push", "keep_chat_push_blocked"],
    ),
    (
        "clonevouch.rs",
        "trusts a clone",
        &["clones_to_vouch", "vouch_clone"],
    ),
    ("clusterpools.rs", "a pool's runners", &["runner_stage"]),
    (
        "createproject.rs",
        "makes or publishes a project",
        &["project_lives_here", "publish_project"],
    ),
    (
        "curation.rs",
        "curates a chat",
        &["curation_offers", "curate"],
    ),
    (
        "dispatchaway.rs",
        "the person's answer to an ask: a consent, not a setting",
        &[
            "dispatch_away",
            "allow_dispatch_away",
            "never_dispatch_away",
            "dismiss_dispatch_away",
        ],
    ),
    (
        "dispatched.rs",
        "a dispatched task",
        &[
            "task_question",
            "task_question_answered",
            "answer_task_question",
        ],
    ),
    (
        "dispatches.rs",
        "a dispatched task",
        &[
            "dispatches",
            "dispatch_worktree_loss",
            "dispatch_worktree_discard",
        ],
    ),
    (
        "dispatchgrants.rs",
        "dispatch grants: consents the Inbox answers for every project, left out on purpose",
        &[
            "dispatch_grants_needed",
            "allow_dispatch",
            "keep_dispatch_blocked",
            "never_dispatch",
            "dispatch_standing",
            "lift_dispatch_never",
            "allow_dispatch_to_any",
            "revoke_dispatch_to_any",
            "decline_project_dispatch",
            "accept_project_dispatch",
            "give_back_dispatch",
            "remove_dormant_dispatch",
            "allow_dispatch_anywhere",
            "set_dispatch_workspace",
            "accept_project_dispatch_in",
            "decline_project_dispatch_in",
            "add_dispatch_grant",
            "dispatch_grants",
            "revoke_dispatch_grant",
            "dispatch_arrival",
            "answer_dispatch_arrival",
            "dispatch_gone_told",
        ],
    ),
    (
        "dispatchlimits.rs",
        "reads, and writes nothing",
        &["dispatch_limits"],
    ),
    (
        "dispatchunattended.rs",
        "a dispatched task",
        &["chat_attended"],
    ),
    (
        "dockerpools.rs",
        "a settings read",
        &[
            "start_runs_on",
            "chats_run_on",
            "send_leaves_out",
            "send_from_forge",
            "project_chats_run_on",
        ],
    ),
    (
        "doctor.rs",
        "the plane doctor",
        &[
            "plane_doctor",
            "plane_doctor_fix",
            "plane_doctor_move_into_repos",
            "plane_doctor_move_into_repos_plan",
            "plane_doctor_fix_identity",
            "plane_doctor_identity",
        ],
    ),
    ("extensions.rs", "opens a file", &["open_extension_record"]),
    (
        "extensions.rs",
        "reads, and writes nothing",
        &[
            "project_extensions",
            "extensions_on",
            "extension_facts",
            "project_theme",
            "project_theme_drawn",
            "project_icons_drawn",
        ],
    ),
    ("findfiles.rs", "the window's search", &["find_files_end"]),
    (
        "finished.rs",
        "finished tasks",
        &["finished_tasks", "clear_finished_tasks"],
    ),
    (
        "finishedturns.rs",
        "reads, and writes nothing",
        &["finished_turns"],
    ),
    (
        "firstrun.rs",
        "first-run acts in a shell or in memory",
        &["type_installer", "repo_instructions", "import_instructions"],
    ),
    (
        "firsttask.rs",
        "a first task",
        &["first_task_run", "first_task_started"],
    ),
    (
        "freshkept.rs",
        "a pool's runners",
        &[
            "fresh_runners_kept",
            "fetch_fresh_runner_again",
            "discard_fresh_runner",
        ],
    ),
    (
        "gitlabaccess.rs",
        "forge access on this machine",
        &["gitlab_access_list", "gitlab_access_remove"],
    ),
    (
        "handoff.rs",
        "a chat's own acts",
        &[
            "ask_persona_offer",
            "ask_persona_chat",
            "persona_chats_of",
            "close_chat_stopping",
        ],
    ),
    (
        "harnessdecls.rs",
        "reads, or opens a declaration file",
        &["project_harness_declarations", "open_harness_declaration"],
    ),
    (
        "heldacts.rs",
        "the person's answer to an ask: a consent, not a setting",
        &["held_acts_waiting", "press_held_act", "dont_held_act"],
    ),
    (
        "hibernation.rs",
        "a chat's own acts, or a read",
        &[
            "hibernated_chats",
            "chat_hibernated",
            "hibernated_chat_screen",
            "hibernate_after",
            "hibernate_chat",
        ],
    ),
    (
        "hostlost.rs",
        "a chat lost with its host",
        &["chat_lost_with_the_host", "put_away_lost_chat"],
    ),
    (
        "humanedits.rs",
        "a chat's own acts",
        &["discard_hunk", "undo_turn"],
    ),
    (
        "inboxupdates.rs",
        "the Inbox's own state",
        &[
            "inbox_updates",
            "note_inbox_updates",
            "settle_inbox_updates",
            "snooze_inbox_asks",
            "wake_inbox_asks",
            "inbox_seen",
            "see_inbox",
            "inbox_first_open",
            "set_aside_inbox_findings",
        ],
    ),
    ("kubectl.rs", "a chat's own acts", &["point_kubectl"]),
    (
        "layout.rs",
        "the window's layout on this machine",
        &["window_layout", "reopened_layout"],
    ),
    (
        "lib.rs",
        "chats, sessions, the sidebar and this machine's pins",
        &[
            "close_plane",
            "plane_sidebar",
            "workspace_panels",
            "plane_root_panels",
            "session_record",
            "resume_session",
            "reopen_finished_task",
            "reopen_closed_chat",
            "resume_ended_chat",
            "workspace_repos",
            "start_options",
            "start_options_first",
            "start_details",
            "harness_cards",
            "approve_profile",
            "start_chat",
            "start_chat_on_item",
            "cancel_chat_start",
            "open_session",
            "open_one_job_shell",
            "open_shell_in_branch",
            "close_session",
            "ignore_needs_you",
            "task_failure_seen",
            "opened_chats",
            "chats_that_would_not_start",
            "end_task_that_did_not_start",
            "retry_chat_that_did_not_start",
            "forget_chat_that_did_not_start",
            "start_chat_fresh",
            "ask_chat_restart",
            "what_a_restart_ends",
            "restart_chat",
            "move_chat",
            "move_chat_now",
            "chat_moves",
            "put_away_chat_move",
            "chat_move_signed_in",
            "chats_on_older_sandbox",
            "chats_level_why",
            "chats_pass_on",
            "answer_pass_on",
            "cancel_pass_on_task",
            "restart_chat_without_sandbox",
            "chats_plane_updated",
            "plane_pins",
            "pin_project",
            "pin_workspace",
            "arrange_workspace_pins",
            "open_chat_tab",
            "close_chat_tab",
            "chat_order",
            "rename_chat",
            "chat_states",
            "chat_skill_runs",
            "chat_doings",
            "send_input",
            "send_input_bytes",
            "resize_session",
            "watch_session",
            "session_drawn",
            "unwatch_session",
            "running_sessions",
        ],
    ),
    (
        "live.rs",
        "a LIVE workspace's readers",
        &[
            "workspace_live_preview",
            "workspace_live",
            "plane_remote_readers",
        ],
    ),
    (
        "lockpress.rs",
        "accepts a lock's gap: a consent, left out on purpose",
        &["lock_gap_accept"],
    ),
    (
        "lockpress.rs",
        "withdraws a lock's acceptance: a consent",
        &["lock_gap_withdraw", "lock_acceptances_withdraw_all"],
    ),
    ("lockshown.rs", "reads, and writes nothing", &["lock_shown"]),
    (
        "lockwarning.rs",
        "reads, and writes nothing",
        &["lock_warning_shown"],
    ),
    (
        "loginasks.rs",
        "the person's answer to an ask: a consent, not a setting",
        &["answer_browser_login"],
    ),
    (
        "machineprofiles.rs",
        "a harness profile on this machine",
        &[
            "type_profile_sign_in",
            "type_profile_sign_out",
            "dismiss_sign_in",
            "make_sandbox_only_profile",
            "dismiss_sandbox_only",
        ],
    ),
    (
        "mcpfailed.rs",
        "puts away a Notice",
        &["mcp_failures", "put_away_mcp_failure"],
    ),
    (
        "memories.rs",
        "memory",
        &[
            "memory_read",
            "memory_edit",
            "memory_archive",
            "memory_unarchive",
            "memory_archived",
            "memory_create",
            "memory_move",
            "memory_scopes",
        ],
    ),
    (
        "mergeholds.rs",
        "the person's answer to an ask: a consent, not a setting",
        &[
            "reread_held_merge",
            "view_held_merge",
            "merge_held_request",
            "dont_merge_held_request",
            "queued_merges_unread",
            "stop_waiting_for_queued_merge",
        ],
    ),
    (
        "network.rs",
        "the person's answer to an ask: a consent, not a setting",
        &[
            "sandbox_network",
            "chat_network",
            "sandbox_kept_blocked",
            "allow_blocked_host",
            "allow_next_time",
        ],
    ),
    (
        "oldplugins.rs",
        "a harness's old plugins",
        &["remove_old_harness_plugins", "dismiss_old_harness_plugins"],
    ),
    (
        "onelogin.rs",
        "trusts a clone",
        &["forge_trust_clone_repo", "forge_unconfirmed_clones"],
    ),
    (
        "opener.rs",
        "opens or reviews a project",
        &["retry_project", "review_plane"],
    ),
    (
        "pausing.rs",
        "the person's answer to an ask: a consent, not a setting",
        &["answer_pause"],
    ),
    (
        "personas.rs",
        "a persona's own definition, or a read",
        &[
            "persona_create",
            "persona_remove",
            "persona_marks",
            "persona_mark_set",
            "persona_edit",
            "persona_profile",
        ],
    ),
    (
        "piecefiles.rs",
        "files and branches",
        &[
            "piece_file",
            "branch_tree",
            "branch_status",
            "repos_changed",
            "branch_ahead_behind",
            "what_changed",
            "turn_changed",
            "plane_tree",
            "plane_file",
            "workspace_tree",
            "workspace_file",
            "open_in_your_editor",
            "open_their_agents_md",
            "move_their_agents_md_aside",
            "copy_branch_path",
            "reveal_branch_path",
        ],
    ),
    (
        "piecefiles.rs",
        "Files tree act, follow-up #10038",
        &["workspace_save_with_the_project"],
    ),
    ("pin.rs", "a workspace's pins", &["plane_pin"]),
    (
        "pinproposals.rs",
        "a workspace's pins",
        &["proposed_pin", "pin_proposed"],
    ),
    (
        "policypress.rs",
        "the policy press, sealed on this machine: a consent, not a setting",
        &[
            "policy_log",
            "project_policy_state",
            "accept_project_policy",
            "accept_project_policy_with_new_key",
            "keep_project_nevers",
            "seal_unvouched_project_nevers",
        ],
    ),
    (
        "poolsetuptab.rs",
        "a pool's setup",
        &[
            "pool_setup",
            "pool_setup_try_now",
            "pool_setup_check_again",
            "pool_setup_get_help",
            "pool_setup_ask_admin",
            "pool_setup_tls_files",
            "pool_setup_connect",
            "pool_setup_trust",
            "pool_setup_trust_and_create",
            "pool_setup_check_and_trust_again",
            "pool_setup_trust_again",
            "pool_setup_sizes",
            "pool_setup_code_size",
            "pool_setup_try",
            "pool_setup_in_the_picker",
        ],
    ),
    (
        "pooltools.rs",
        "the person's answer to an ask: a consent, not a setting",
        &["answer_pool_tool", "always_allow_pool_tool"],
    ),
    (
        "prerequisites.rs",
        "a prerequisite's list and its answer, kept in memory",
        &["project_prerequisites", "defer_project_prerequisite"],
    ),
    (
        "proposals.rs",
        "the person's answer to an ask: a consent, not a setting",
        &[
            "proposed_change",
            "apply_proposed_change",
            "dismiss_proposed_change",
            "secret_need_personas",
            "remember_secret_need",
        ],
    ),
    (
        "questiontrail.rs",
        "reads, and writes nothing",
        &["question_trail"],
    ),
    (
        "readiness.rs",
        "reads, and writes nothing",
        &["plane_readiness"],
    ),
    (
        "readonly.rs",
        "reads, and writes nothing",
        &["project_read_only"],
    ),
    (
        "reconnecting.rs",
        "a runner's link",
        &["runner_links_down", "runner_link_now", "chats_reconnecting"],
    ),
    (
        "references.rs",
        "a chat's own acts",
        &[
            "reference_into_chat",
            "references_into_chat",
            "start_chat_here",
        ],
    ),
    (
        "regenerate.rs",
        "a workspace's artifacts",
        &[
            "artifact_regenerate_about",
            "artifact_regenerate_approve",
            "artifact_regenerate",
        ],
    ),
    (
        "remotequestion.rs",
        "the remote question's presses, then a save",
        &["confirm_remote", "keep_recorded_remote"],
    ),
    (
        "removalasks.rs",
        "the person's answer to an ask: a consent, not a setting",
        &["keep_asked_workspace"],
    ),
    (
        "reportdrafts.rs",
        "reads, and writes nothing",
        &["report_drafts", "members_may_always_send"],
    ),
    (
        "reposacts.rs",
        "a repo's forge and git acts",
        &[
            "repo_folder_push",
            "repo_clone_pull",
            "repo_folder_wire_again",
            "repo_check_page",
            "repo_branch_merge_when_checks_pass",
            "repo_branch_change",
        ],
    ),
    (
        "reposmodel.rs",
        "reads, and writes nothing",
        &["repos_model", "folder_why_kept"],
    ),
    (
        "routergrade.rs",
        "Skill studio",
        &[
            "router_grade_running",
            "router_grade_plan",
            "router_grade_set_cap",
            "router_grade_start",
            "router_grade_scorecard",
            "router_grade_chat",
        ],
    ),
    (
        "runnerdispatches.rs",
        "the person's answer to an ask: a consent, not a setting",
        &[
            "runner_dispatch",
            "approve_runner_dispatch",
            "approve_runner_dispatch_keeping",
            "refuse_runner_dispatch",
        ],
    ),
    (
        "runnerwrites.rs",
        "the person's answer to an ask: a consent, not a setting",
        &["apply_runner_write", "runner_write", "dismiss_runner_write"],
    ),
    (
        "sandboxchoose.rs",
        "the person's answer to an ask: a consent, not a setting",
        &[
            "sandbox_block_choices",
            "choose_sandbox_block_target",
            "take_up_sandbox_block",
        ],
    ),
    (
        "sandboxing.rs",
        "the sandbox's asks and Notices, or a read",
        &[
            "answer_team_sandbox_off",
            "sandbox_state",
            "answer_sandbox_offer",
            "persona_grants_held",
            "allow_persona_grants",
            "acknowledge_project_hosts",
            "acknowledge_project_browser_sites",
            "acknowledge_project_presets",
            "decline_project_expects",
            "allow_persona_hosts",
            "allow_sandbox_block",
            "allow_sandbox_port",
            "keep_sandbox_block",
            "owed_restarts",
            "sandbox_grants",
            "grantable_folders",
        ],
    ),
    (
        "sandboxing.rs",
        "Allow on what a project expects: a consent, left out on purpose",
        &["allow_project_expects"],
    ),
    (
        "savefix.rs",
        "saves and syncs the project, not its settings",
        &["fix_save_request", "resolve_save_in_a_chat"],
    ),
    (
        "saving.rs",
        "saves and syncs the project, not its settings",
        &[
            "plane_saving",
            "save_plane",
            "update_project",
            "settle_save_conflict",
            "merge_save_request",
            "look_at_save_request",
            "workspace_saving",
            "save_repo",
        ],
    ),
    (
        "searchfiles.rs",
        "the window's search",
        &["search_files_end"],
    ),
    (
        "secretasks.rs",
        "the person's answer to an ask: a consent, not a setting",
        &[
            "answer_secret_ask",
            "link_secret_ask",
            "answer_run_grant",
            "secret_ask_entries",
            "run_ask_entries",
        ],
    ),
    (
        "secretfills.rs",
        "the person's answer to an ask: a consent, not a setting",
        &["answer_secret_fill"],
    ),
    ("setaside.rs", "reveals a folder", &["folder_reveal"]),
    (
        "settings.rs",
        "a settings read",
        &[
            "project_settings",
            "project_saving_in_force",
            "workspace_settings",
        ],
    ),
    (
        "signingsetup.rs",
        "commit signing on this machine",
        &[
            "signing_waiting",
            "signing_sign_and_retry",
            "signing_forget",
        ],
    ),
    (
        "silence.rs",
        "a quiet task",
        &["task_quiet", "put_away_task_quiet"],
    ),
    (
        "skillchange.rs",
        "Skill studio",
        &[
            "skill_templates",
            "skill_lint",
            "skill_new",
            "skill_copy",
            "skill_text",
            "skill_save",
            "skill_hint_write",
            "skill_trigger_tests_start",
            "skill_rename",
            "skill_move",
            "skill_users",
            "skill_delete",
            "skill_deletes_cut_short",
            "skills_deleted",
            "skill_deleted_text",
            "skill_restore",
            "skill_turn",
            "skill_routers",
            "skill_budget_preview",
            "skill_router_reads_prompts",
        ],
    ),
    (
        "skillchange.rs",
        "Skill studio act, not a Settings page, follow-up #10038",
        &[
            "skill_grant",
            "skill_pin",
            "skill_router_choose",
            "skill_budget_set",
        ],
    ),
    (
        "skilldrafts.rs",
        "Skill studio",
        &[
            "studio_chats_closed",
            "skill_drafts",
            "skill_draft_accept",
            "skill_level_accept",
            "skill_levels_confirm",
            "skill_draft_reject",
            "skill_draft_chat",
            "skill_trigger_tests_chat",
            "skill_outcome_evals_chat",
            "skill_checks_chat",
            "skill_improve_chat",
            "skill_draft_try",
            "skill_draft_redo_in",
            "skill_draft_redo",
        ],
    ),
    (
        "skillfiles.rs",
        "Skill studio",
        &["skill_files", "skill_file", "skill_folder_open"],
    ),
    (
        "skillgrade.rs",
        "Skill studio",
        &[
            "skill_grade_plan",
            "skill_grade_start",
            "skill_grade_set_cap",
            "skill_grade_stop",
            "skill_grade_running",
            "skill_grades",
            "skill_grade_scorecard",
            "skill_grade_chat",
        ],
    ),
    (
        "skillhistory.rs",
        "Skill studio",
        &[
            "skill_details",
            "skill_diff",
            "skill_revert_widens",
            "skill_revert",
            "skill_lifecycle",
            "skill_owners",
        ],
    ),
    (
        "skillpublish.rs",
        "Skill studio",
        &[
            "skill_publish_review",
            "skill_publish",
            "skill_export_review",
            "skill_set_export_review",
            "skill_set_export",
            "skill_export",
        ],
    ),
    (
        "skillset.rs",
        "Skill studio",
        &[
            "skill_source_installed",
            "skill_set_review",
            "skill_set_delete",
            "skill_set_restore",
            "skill_set_turn",
            "skill_set_pin",
            "skill_set_lifecycle",
            "skill_set_move",
            "skill_set_delete_now",
            "skill_set_update",
            "skill_set_update_undo",
        ],
    ),
    (
        "skillsources.rs",
        "Skill studio",
        &[
            "skill_sources",
            "skill_sources_checked",
            "skill_sources_offered",
            "skill_source_add",
            "skill_source_remove",
            "skill_source_confirm",
            "skill_source_browse",
            "skill_install_review",
            "skill_install_set_review",
            "skill_install_widenings",
            "skill_install",
            "skill_updates",
            "skill_update_review",
            "skill_update",
        ],
    ),
    (
        "skillstudio.rs",
        "Skill studio",
        &[
            "skill_stats",
            "skill_runs",
            "skill_uses",
            "skill_panels",
            "skill_studio",
            "skill_persona_skills",
            "skill_share",
            "persona_skill",
            "chat_skills_missing",
            "chat_branch_folder_skills",
            "put_away_chat_skills_missing",
            "skill_studio_switch",
        ],
    ),
    (
        "smartclose.rs",
        "a chat's own acts",
        &[
            "smart_close_offer",
            "smart_close",
            "cancel_smart_close",
            "smart_closing",
        ],
    ),
    (
        "staleclones.rs",
        "fixes a clone",
        &["stale_clones", "fix_stale_clone"],
    ),
    (
        "stopping.rs",
        "stops chats and tasks",
        &[
            "task_ending",
            "end_task",
            "all_tasks_ending",
            "stop_all_tasks",
            "stop_chat",
            "stopping_chats",
        ],
    ),
    (
        "stuck.rs",
        "a chat's own acts",
        &["chats_noticed", "stuck_fine"],
    ),
    (
        "tabwindows.rs",
        "the window's tabs",
        &[
            "move_to_window",
            "press_elsewhere",
            "pane_used",
            "tab_windows_back",
        ],
    ),
    (
        "taskblocks.rs",
        "the person's answer to an ask: a consent, not a setting",
        &[
            "allow_sandbox_block_for_tasks",
            "keep_sandbox_block_for_tasks",
        ],
    ),
    ("taskbrief.rs", "a dispatched task", &["task_brief"]),
    (
        "taskchanges.rs",
        "a task's branch",
        &[
            "task_changes",
            "task_branch_merge_question",
            "task_branch_merge",
            "task_branch_delete",
            "tasks_sharing_a_folder",
            "task_folder_shared",
        ],
    ),
    ("tasksused.rs", "reads, and writes nothing", &["tasks_used"]),
    (
        "themedrafts.rs",
        "theme drafts write theme folders, left out on purpose",
        &[
            "theme_drafts_of_chat",
            "hand_drafts_close_to_the_window",
            "theme_draft_keep",
            "theme_draft_revert",
            "theme_drafts_revert_here",
            "theme_move_to_project",
            "theme_copy_to_machine",
        ],
    ),
    (
        "todos.rs",
        "todos",
        &[
            "todo_read",
            "todo_add",
            "todo_done",
            "todo_reopen",
            "todo_forget_done",
            "todo_forget",
        ],
    ),
    ("usage.rs", "reads, and writes nothing", &["chat_usage"]),
    (
        "useskill.rs",
        "a chat's own acts",
        &["chat_skills", "use_skill"],
    ),
    (
        "vaultroute.rs",
        "the person's answer to an ask: a consent, not a setting",
        &[
            "vault_refusals",
            "allow_refused_vault",
            "keep_vault_blocked",
            "put_away_refused_vault",
        ],
    ),
    (
        "vaults.rs",
        "vaults and secrets",
        &[
            "vault_list",
            "vault_open",
            "vault_refresh",
            "vault_create",
            "vault_remove",
            "vault_secret_add",
            "vault_secret_set",
            "vault_secret_rename",
            "vault_secret_delete",
            "vault_secret_mark_no_seed",
            "vault_secret_unmark_no_seed",
            "vault_secret_reveal",
            "vault_identity_put",
            "vault_identity_remove_left",
            "vault_identity_move",
            "vault_setup_accounts",
            "vault_setup_begin",
            "vault_setup_test",
            "vault_setup_create",
            "vault_setup_change",
            "vault_secret_copy",
        ],
    ),
    (
        "views.rs",
        "the window's views on this machine",
        &[
            "open_view",
            "run_action",
            "reopened_views",
            "worked_here",
            "window_views",
            "reopened_focuses",
            "window_focus",
        ],
    ),
    (
        "windowprefs.rs",
        "the window's Notices on this machine",
        &["set_dismissed"],
    ),
    (
        "windows.rs",
        "which window shows a project",
        &["move_projects", "show_window_holding"],
    ),
    (
        "workitem.rs",
        "work items",
        &["work_item", "save_work_item"],
    ),
    (
        "worklinks.rs",
        "work items",
        &["chat_work_link", "chat_work_unlink", "chat_work_item"],
    ),
    ("workmodel.rs", "reads, and writes nothing", &["work_model"]),
    (
        "workspaces.rs",
        "a workspace's own life and repos",
        &[
            "workspace_create",
            "workspace_vision",
            "workspace_focused",
            "workspace_at_risk",
            "workspace_remove",
            "workspace_rename",
            "workspace_starts_fresh",
            "reachable_repos",
            "take_repos",
            "clone_repo",
            "cancel_clone_repo",
            "drop_repo",
            "drop_repo_membership",
        ],
    ),
    (
        "workspacewrites.rs",
        "the Files tree",
        &[
            "workspace_files_new_file",
            "workspace_files_new_folder",
            "workspace_files_rename",
            "workspace_files_trash",
            "workspace_files_import",
            "workspace_files_import_dropped",
        ],
    ),
    (
        "worktrees.rs",
        "branch folders",
        &[
            "worktree_of_chat",
            "worktree_list",
            "worktree_states",
            "worktree_remove",
            "worktree_done",
            "worktree_add",
            "worktree_merge",
        ],
    ),
    (
        "yoursandbox.rs",
        "a read, or a vault's move",
        &[
            "plain_file_vaults",
            "move_vault_to_keychain",
            "sandbox_levels_waiting",
        ],
    ),
    (
        "artifacts/history.rs",
        "a workspace's artifacts",
        &[
            "artifact_history",
            "artifact_open_as_of",
            "artifact_compare",
        ],
    ),
    (
        "skillgrade/after_edit.rs",
        "Skill studio",
        &[
            "skill_grade_after_edit",
            "skill_grade_after_edit_on",
            "skill_grade_after_edit_off",
        ],
    ),
    (
        "skillgrade/batch.rs",
        "Skill studio",
        &[
            "skill_grades_plan",
            "skill_grades_resume_plan",
            "skill_grades_start",
            "skill_grades_stop",
            "skill_grades_running",
        ],
    ),
    (
        "skillgrade/drafted.rs",
        "Skill studio",
        &[
            "skill_draft_grade",
            "skill_draft_grade_plan",
            "skill_draft_grade_set_cap",
            "skill_draft_grade_start",
        ],
    ),
    (
        "skillgrade/resumed.rs",
        "Skill studio",
        &["skill_grade_resume_plan", "skill_grade_resume"],
    ),
    (
        "skillsources/extension.rs",
        "Skill studio",
        &[
            "skill_extension_sources",
            "skill_extension_source_browse",
            "skill_extension_install_review",
            "skill_extension_install_set_review",
            "skill_extension_install",
            "skill_extension_update_review",
            "skill_extension_update",
        ],
    ),
    (
        "skillsources/policy.rs",
        "Skill studio",
        &["skill_policy", "skill_acts"],
    ),
];

/// Every command in this crate's sources that takes a `PlaneId`, as (file under `src/`,
/// name). Test modules are left out: their stand-ins share a real command's name.
fn commands_naming_a_project() -> Vec<(String, String)> {
    fn walk(dir: &std::path::Path, src: &std::path::Path, found: &mut Vec<(String, String)>) {
        let mut entries: Vec<_> = std::fs::read_dir(dir)
            .unwrap_or_else(|err| panic!("{} could not be read: {err}", dir.display()))
            .map(|entry| entry.expect("a source entry reads").path())
            .collect();
        entries.sort();
        for path in entries {
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default();
            if path.is_dir() {
                if name != "tests" {
                    walk(&path, src, found);
                }
                continue;
            }
            if !name.ends_with(".rs") || name == "tests.rs" {
                continue;
            }
            let file: Vec<_> = path
                .strip_prefix(src)
                .expect("under src")
                .components()
                .map(|part| part.as_os_str().to_string_lossy().into_owned())
                .collect();
            let file = file.join("/");
            let source = std::fs::read_to_string(&path).expect("a source file reads");
            found.extend(
                commands_in(&source)
                    .into_iter()
                    .filter(|(_, params)| params.contains("PlaneId"))
                    .map(|(command, _)| (file.clone(), command.to_owned())),
            );
        }
    }
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut found = Vec::new();
    walk(&src, &src, &mut found);
    found
}

/// #10003: every command of the app that names a project is a write the table checks or one
/// listed, with its reason, as no settings write, so a new write cannot skip the check
/// unnoticed.
#[test]
fn every_command_that_names_a_project_is_a_checked_write_or_listed_with_why_it_is_not_one() {
    let unlisted: Vec<String> = commands_naming_a_project()
        .into_iter()
        .filter(|(file, name)| {
            !WINDOW_CHECKED_WRITES
                .iter()
                .any(|(listed_file, listed)| listed_file == file && listed == name)
                && !NOT_SETTINGS_WRITES.iter().any(|(listed_file, _, names)| {
                    listed_file == file && names.contains(&name.as_str())
                })
        })
        .map(|(file, name)| format!("{file}: {name}"))
        .collect();
    assert!(
        unlisted.is_empty(),
        "these commands name a project and are on neither list: {unlisted:?}"
    );
}

/// #10003: the list of commands that are no settings writes names only commands that are
/// there, so a row left behind by a rename or a removal is caught.
#[test]
fn the_commands_listed_as_no_settings_writes_are_commands_that_name_a_project() {
    let there = commands_naming_a_project();
    let stale: Vec<String> = NOT_SETTINGS_WRITES
        .iter()
        .flat_map(|(file, _, names)| names.iter().map(move |name| (*file, *name)))
        .filter(|(file, name)| !there.iter().any(|(f, n)| f == file && n == name))
        .map(|(file, name)| format!("{file}: {name}"))
        .collect();
    assert!(
        stale.is_empty(),
        "these listed commands are not there: {stale:?}"
    );
}
