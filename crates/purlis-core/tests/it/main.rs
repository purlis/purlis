// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The core's integration tests, as one test binary (#3613).
//!
//! Cargo builds every `tests/*.rs` as a binary of its own, and each one links the core's whole
//! dependency graph. With 160 such files, linking them was the largest share of what `Build the
//! tests` spent in every `rust` part of CI (#3600's sccache report, 2026-10-28: 442 of 461 rustc
//! calls produced a linked crate type). Here each former file is a module, so the crate links
//! one binary. A test's name is its old name behind its file's: `forge_contract::a_test`, run
//! with `cargo test -p purlis-core --test it forge_contract::` or nextest's
//! `-E 'binary(it) & test(/^forge_contract::/)'`.
//!
//! **What one binary changes.** Under nextest, which CI's `rust` job runs, nothing: every test
//! still runs in a process of its own. Under `cargo test` (the nightly `fedora` job, mutants'
//! baseline and every mutant, and the jobs that run a few files by name) the tests now run as
//! threads of one process instead of 160. The workspace denies `unsafe`, so no test sets an
//! environment variable in-process: one whose subject is the environment re-runs itself as a
//! child (`purlis_core::testrun::rerun`). The two that changed something else process-wide, the
//! working directory (`the_leak_guard_answers_what_the_python_answers`) and the open-file limit
//! (`a_launchd_started_process_raises_its_open_file_limit`), were binaries of their own for it,
//! and now re-run themselves in a child the same way.
//!
//! **A re-run names its test by its full libtest path**, module first
//! (`a_branch_marks_what_it_changed::reader_child`), which is what `--exact` matches; a re-run
//! by filter (`support::forge_cli::in_a_child`) starts its filter with the module too, so it
//! cannot pick up another file's tests.
//!
//! `design_tokens_memory.rs` and `a_runner_holds_a_profile_once_as_it_keeps_it.rs` stay binaries
//! of their own: each installs a counting `#[global_allocator]`, which is the whole process's.

// The shared helpers, in the folders they always had; each module reaches one as
// `crate::support` and so on.
#[path = "../old_names/mod.rs"]
mod old_names;
#[path = "../oracle_corpus/mod.rs"]
mod oracle_corpus;
#[path = "../planeroot_answer/mod.rs"]
mod planeroot_answer;
#[path = "../shipped_literals/mod.rs"]
mod shipped_literals;
#[path = "../support/mod.rs"]
mod support;

mod a4_reads_the_attendance_fact;
mod a_304_reads_unchanged_and_a_fork_s_request_is_not_own;
mod a_blocks_reason_is_held_in_memory_and_sent_to_the_window_never_logged;
mod a_brace_in_heredoc_data_or_a_funsub_hides_no_command;
mod a_branch_expands_into_its_files;
mod a_branch_folder_is_kept_current;
mod a_branch_folder_keeps_its_branch_across_a_workspace_rename;
mod a_branch_marks_what_it_changed;
mod a_branch_path_leaves_the_window_only_resolved_and_inside;
mod a_branch_says_how_far_it_is_from_its_base;
mod a_browsers_answer_reaches_the_login_on_its_runner;
mod a_build_given_the_usage_data_key_needs_a_finished_notice;
mod a_call_that_merges_nothing_passes_the_merge_hold;
mod a_carried_merge_has_what_became_of_it_in_its_chats_log;
mod a_carried_merge_is_pinned_and_owned_whatever_the_forge_does_with_the_head;
mod a_carried_merge_that_may_delete_a_head_the_chat_does_not_own_is_held;
mod a_change_is_shown_with_each_members_request_and_checks;
mod a_change_s_branch_is_never_merged_alone;
mod a_chat_can_neither_read_nor_write_the_trash_for_real;
#[cfg(unix)]
mod a_chat_cannot_hold_the_change_stores_turn;
mod a_chat_cannot_retarget_a_request_a_merge_ask_waits_on;
mod a_chat_cannot_turn_merge_lineage_on;
mod a_chat_holds_a_pushed_branch_only_in_a_folder_of_its_own_at_that_commit;
mod a_chat_in_a_worktree_gets_the_planes_layer;
mod a_chat_in_its_own_worktree_gets_an_agents_md;
mod a_chat_is_let_push_a_branch_it_has_no_record_of_only_by_the_persons_press;
mod a_chat_is_told_to_draft_purlis_bugs_only_with_agent_drafts_allowed;
mod a_chat_is_wired_to_the_forge_proxy_the_same_way_for_every_harness_and_system;
mod a_chat_keeps_to_its_own_terminal_under_seatbelt;
#[cfg(not(feature = "forge-wiring"))]
mod a_chat_mints_on_a_cluster_runner_with_its_desktop_away;
mod a_chat_moves_to_a_docker_pools_runner_and_back;
mod a_chat_on_a_profile_made_here_runs_in_its_folder;
mod a_chat_on_a_profile_not_signed_in_is_refused_with_sign_in;
mod a_chat_on_a_profile_starts_as_its_sign_in_says;
mod a_chat_opens_a_pull_request_only_from_a_head_it_owns;
mod a_chat_owns_only_a_branch_it_cut;
mod a_chat_runs_on_a_cluster_runner_through_kubectl_exec;
mod a_chat_runs_on_its_profiles_pinned_version;
mod a_chat_s_finished_branch_folder_is_removed_by_the_app;
mod a_chat_that_asks_in_a_loop_is_stopped_before_it_spends_the_persons_budget;
#[cfg(unix)]
mod a_chat_that_outlived_its_host_has_its_forge_route_again;
mod a_chat_with_no_mint_has_no_forge_credential;
mod a_chat_writes_its_own_read_here_folder_and_no_other_for_real;
mod a_chats_cargo_builds_in_its_build_slot;
mod a_chats_cut_in_a_tip_only_clone_asks_only_for_its_base_and_its_branch;
#[cfg(all(unix, feature = "forge-wiring"))]
mod a_chats_forge_listener_follows_a_gitlab_com_artifact_redirect_once_and_no_other;
#[cfg(all(unix, feature = "forge-wiring"))]
mod a_chats_forge_listener_keeps_serving_after_a_request_handler_panics;
#[cfg(all(unix, feature = "forge-wiring"))]
mod a_chats_forge_listener_reads_one_request_and_never_hands_the_chat_a_credential;
#[cfg(all(unix, feature = "forge-wiring"))]
mod a_chats_forge_listener_renews_a_credential_the_forge_refuses_and_sends_once_more;
#[cfg(all(unix, feature = "forge-wiring"))]
mod a_chats_forge_listener_serves_a_real_unix_socket_and_a_real_connect_port;
#[cfg(all(unix, feature = "forge-wiring"))]
mod a_chats_forge_listener_serves_the_real_gh_glab_and_git;
#[cfg(all(unix, feature = "forge-wiring"))]
mod a_chats_forge_listener_terminates_tls_only_for_the_chats_hosts_under_its_own_authority;
mod a_chats_forge_proxy_acts_with_the_credential_slice_c_gives;
mod a_chats_forge_proxy_answers_the_graphql_gh_and_glab_send;
mod a_chats_forge_proxy_answers_the_work_it_does_on_its_own_repos;
mod a_chats_forge_proxy_carries_ci_and_land_reads_on_its_own_repo;
mod a_chats_forge_proxy_carries_gitlab_ci_and_land_reads_on_its_own_project;
mod a_chats_forge_proxy_carries_gitlab_issue_links_and_project_search_on_its_own_project;
mod a_chats_forge_proxy_carries_read_only_requests_scoped_to_its_own_repo;
mod a_chats_forge_proxy_carries_sub_issue_and_dependency_writes_on_its_own_repo;
mod a_chats_forge_proxy_compares_the_account_of_each_repo_a_document_names;
mod a_chats_forge_proxy_default_denies_what_its_list_does_not_name;
mod a_chats_forge_proxy_dispatches_a_workflow_only_on_a_branch_it_owns;
mod a_chats_forge_proxy_endpoint_is_bound_for_that_chat_alone;
mod a_chats_forge_proxy_lets_a_chat_update_a_head_it_holds_in_its_own_folder;
mod a_chats_forge_proxy_lets_a_merge_through_where_guards_merge_is_log_or_off;
mod a_chats_forge_proxy_maps_github_localhost_serves_public_lfs_and_takes_one_file_upload;
mod a_chats_forge_proxy_pushes_only_to_the_chats_own_branches;
mod a_chats_forge_proxy_reads_a_header_a_body_and_a_label_the_way_the_forge_does;
mod a_chats_forge_proxy_reads_a_request_the_way_the_forge_will;
mod a_chats_forge_proxy_reads_public_repos_anonymously_and_refuses_login_flows;
mod a_chats_forge_proxy_records_each_answer_without_the_token;
mod a_chats_forge_proxy_refuses_a_graphql_block_string_the_parser_cannot_read;
mod a_chats_forge_proxy_refuses_a_graphql_document_it_cannot_tie_to_the_chats_repos;
mod a_chats_forge_proxy_refuses_a_pull_request_from_a_protected_head_and_an_update_branch_that_writes_to_one;
mod a_chats_forge_proxy_refuses_another_repo_a_lookalike_host_and_a_prefix_path;
mod a_chats_forge_proxy_refuses_every_form_of_merge;
mod a_chats_forge_proxy_refuses_releases_tags_rulesets_and_administration;
mod a_chats_forge_proxy_refuses_text_that_tells_a_bot_or_the_forge_to_merge;
mod a_chats_forge_proxy_retries_a_gitlab_job_or_pipeline_only_on_a_branch_it_owns;
mod a_chats_forge_proxy_swaps_its_sentinel_only_for_the_chat_that_holds_it;
mod a_chats_graphql_merge_or_enqueue_is_held_with_an_ask_that_names_it;
mod a_chats_merge_asks_leave_its_count_once_their_requests_are_done;
mod a_chats_new_issue_is_refused_by_every_way_of_asking_where_its_stance_says;
mod a_chats_process_tree_is_handed_no_forge_sign_in;
mod a_chats_push_to_a_branch_the_forges_own_rules_protect_is_refused;
mod a_chats_report_draft_is_filed_from_the_inbox;
mod a_chats_route_is_given_a_credential_only_for_what_the_person_confirmed;
mod a_chats_write_through_its_route_is_in_the_forge_write_log_and_its_read_is_not;
mod a_checkout_refreshes_only_what_purlis_can_confirm_it_wrote;
mod a_checkout_withdraws_what_the_project_stopped_mirroring;
mod a_ci_diff_is_read_by_git_with_nothing_the_clone_says_about_it;
mod a_ci_file_push_is_held_by_the_tree_diff_of_its_tip_against_its_base;
mod a_cli_login_is_imported_only_when_asked;
mod a_clone_in_repos_works_as_one_at_the_root;
mod a_closed_repo_reads_what_it_changed_once_until_it_moves;
mod a_command_after_a_comment_that_holds_a_quote_is_held_as_written_plainly;
mod a_command_behind_an_escape_or_in_a_handed_script_is_held_as_written_plainly;
mod a_command_secret_exec_runs_without_dashes_is_read_as_its_program;
mod a_command_too_big_to_check_is_refused_before_it_is_read;
mod a_comparison_matches_git_diff;
#[cfg(all(unix, feature = "forge-wiring"))]
mod a_confined_chat_reaches_its_own_forge_route_and_no_other_run_s;
mod a_crash_after_not_now_asks_again_once;
mod a_crash_report_goes_once_per_version_and_waits_while_offline;
mod a_cut_says_branch_in_the_window;
mod a_default_branch_ref_update_through_the_api_is_held;
mod a_discard_matches_git;
mod a_dispatched_chat_works_in_a_worktree_of_its_own;
mod a_docker_pool_runner_is_linked_through_docker_exec;
mod a_doctor_finding_is_fixed_by_its_fix_id;
mod a_drafts_sweep_under_a_shared_home_adopts_no_folder;
mod a_failure_of_purlis_s_own_is_held_once_for_the_inbox;
mod a_fifty_request_workspace_polls_inside_its_budget;
mod a_file_command_reads_what_git_would_in_the_reader;
mod a_file_is_found_by_fuzzy_name;
mod a_file_of_a_piece_opens_in_your_editor_at_a_line;
mod a_file_shows_what_its_branch_changed;
mod a_filed_case_six_report_records_a_miss;
mod a_finished_task_folder_is_removed_without_force;
mod a_first_fill_that_is_interrupted_resumes_where_it_stopped;
mod a_folder_is_confined_before_anything_writes_into_it;
mod a_folder_too_deep_to_read_costs_only_itself;
mod a_folder_whose_pull_request_ended_is_removed_in_one_try;
mod a_folders_git_link_is_checked_before_git_runs_there;
mod a_forge_cli_is_asked_exactly_what_python_asked;
mod a_forge_command_the_shell_fills_in_is_unreadable;
mod a_forge_refusal_says_what_was_blocked_and_why;
mod a_forge_token_appears_in_no_log_record_or_crash_report;
mod a_forge_token_never_reaches_a_chat;
mod a_git_or_ssh_word_the_shell_expands_is_held_as_written_plainly;
mod a_git_the_line_hides_behind_a_setter_a_spelling_or_a_carrier_is_held;
mod a_git_the_line_steers_by_its_environment_or_an_alias_is_held;
mod a_git_write_a_function_body_or_a_filled_word_hides_is_held;
mod a_git_write_that_opens_a_case_branch_is_read_as_its_command;
mod a_gitlab_chat_has_no_token_and_no_glab_login_of_the_persons;
mod a_gitlab_group_project_makes_a_new_branch_its_groups_rules_leave_open;
mod a_gitlab_pipeline_on_another_branch_does_not_hold_a_request_that_can_run_none;
mod a_gitlab_project_record_is_never_kept_in_the_etag_store;
mod a_gitlab_quick_action_is_carried_only_when_it_changes_the_item_itself;
mod a_gitlab_sign_in_through_the_browser;
mod a_gitlab_yaml_file_or_the_configured_pipeline_file_is_a_ci_file;
mod a_gone_project_is_located;
mod a_grades_chat_has_only_purlis_s_plugin_on;
mod a_grades_chat_holds_none_of_the_persons_kept_allows;
mod a_grades_chat_runs_on_the_model_picked;
mod a_guard_names_its_real_cause;
mod a_handoff_todo_is_recorded_once_per_piece_of_work;
mod a_harness_is_found_the_way_a_shell_finds_it;
mod a_hash_right_after_a_substitutions_close_hides_no_command;
mod a_hash_that_is_no_comment_for_certain_hides_no_command;
mod a_held_act_is_asked_only_for_the_acts_own_exact_request;
mod a_held_act_is_made_once_by_the_second_of_two_distinct_presses;
mod a_held_ci_push_from_a_branch_behind_its_base_is_refused_and_sends_nothing;
mod a_held_ci_push_is_read_in_a_quarantine_never_from_the_chat_clone;
mod a_held_fork_goes_only_into_the_persons_own_account;
mod a_held_merge_says_what_purlis_itself_recorded;
mod a_held_release_is_bound_to_the_commit_the_ask_showed;
mod a_held_request_is_landed_by_the_act_it_asked_for_and_no_other;
mod a_held_tag_is_made_by_the_person_at_the_commit_the_ask_showed;
mod a_help_chat_holds_no_cluster_sign_in;
mod a_heredoc_line_a_shell_may_run_is_read_as_the_shell_joins_it;
mod a_heredocs_substitution_close_is_read_where_it_falls_on_its_line;
mod a_hook_skip_is_read_on_one_physical_line;
mod a_host_with_no_window_arms_a_chat_with_what_is_installed_beside_it;
mod a_killed_docker_exec_closes_what_it_ran_on_a_runner;
mod a_launchd_started_process_raises_its_open_file_limit;
mod a_legacy_task_memo_is_indexed_by_the_rules_every_append_keeps;
mod a_level_3_chat_starts_from_its_own_start;
mod a_line_that_names_a_vault_or_a_hook_skip_runs_only_plain_programs;
mod a_links_wait_for_a_runners_answer_follows_its_pools_limit;
mod a_live_remote_chat_survives_the_faults_that_define_trust;
mod a_local_file_that_would_travel_decides_nothing;
mod a_memory_is_edited_in_place_and_archived_reversibly;
mod a_memory_moves_between_scopes_whole;
mod a_memory_op_acts_on_the_file_it_names_and_no_other;
mod a_memory_written_while_the_host_runs_is_found_within_two_seconds;
mod a_merge_ask_knows_who_looked_at_its_head_and_who_pushed_it;
mod a_merge_by_a_chat_above_waits_where_gitlab_may_have_a_merge_train;
mod a_merge_is_made_by_the_method_the_row_showed;
mod a_merge_is_pressed_only_once_asked_of_the_newest_facts;
mod a_merge_of_main_into_an_integration_branch_is_held_only_for_its_own_ci_changes;
mod a_merge_press_asks_again_only_of_what_changed_for_the_worse;
mod a_merge_press_is_bound_to_every_fact_it_was_shown;
mod a_merge_press_is_refused_when_the_base_moved_since_the_ask;
mod a_merge_tag_release_or_fork_request_is_held_by_what_it_asks_not_by_what_ran_it;
mod a_merge_whose_words_the_shell_joins_or_splits_is_held;
mod a_missing_git_identity_is_fixed_from_a_form;
mod a_missing_real_infra_fixture_fails_in_ci;
mod a_mode_purlis_did_not_set_is_a_standing_fault;
mod a_move_either_shell_makes_is_followed_wherever_it_lands;
mod a_native_crash_becomes_a_crash_report_in_the_report_intake;
#[cfg(unix)]
mod a_native_host_has_its_own_forge_route_only_where_it_holds_a_credential;
#[cfg(unix)]
mod a_native_host_reads_and_scans_every_push_before_any_of_it_leaves;
#[cfg(unix)]
mod a_native_hosts_own_forge_route_asks_the_person_on_their_desktop;
mod a_new_chat_opens_within_its_budget;
mod a_no_ruleset_acknowledgement_is_void_once_the_observed_state_changes;
mod a_no_seed_mark_is_made_only_in_the_window;
mod a_panic_becomes_a_crash_report_in_the_report_intake;
mod a_panic_on_any_thread_ends_a_shipped_binary;
mod a_parameter_expansion_shows_no_guard_fewer_commands_than_bash_runs;
mod a_parameter_expansions_default_is_read_as_bash_expands_it;
mod a_path_purlis_worktree_commit_is_handed_is_no_program;
mod a_per_device_log_is_named_by_the_device_id;
mod a_persona_brings_its_skills_into_every_workspace;
mod a_persona_on_a_profile_made_here_keeps_the_rules_that_stay;
mod a_persona_store_is_reached_with_no_link_on_the_way;
mod a_pinned_forge_is_refused_on_every_door_of_a_chats_route;
mod a_pinned_merge_by_its_method_follows_guards_merge_by_rest_and_graphql;
mod a_planted_repo_config_runs_nothing;
mod a_pool_container_is_checked_on_this_host;
mod a_pool_records_which_of_purliss_two_images_it_uses;
mod a_pr_is_opened_or_updated_and_set_to_auto_merge;
mod a_pr_mode_save_keeps_one_pr_open_from_the_save_branch;
mod a_press_at_the_forge_answers_its_ask_alone;
mod a_press_lands_through_the_repos_queue_and_never_merges_later;
mod a_press_of_a_request_that_conflicts_with_its_base_puts_its_ask_away;
mod a_profile_asks_before_its_command_runs;
mod a_profile_starts_with_nothing_installed;
mod a_program_started_while_a_terminal_opens_cannot_hold_it_open;
mod a_project_is_held_by_its_stored_id_or_one_derived_from_where_it_is;
mod a_project_is_served_by_the_account_its_person_chose;
mod a_project_rule_keeps_its_drafts_from_going_unread;
mod a_project_skill_reaches_a_chat_on_every_harness;
mod a_pull_request_from_a_workflows_branch_is_refused_with_the_way_that_works;
mod a_push_compared_with_a_commit_the_clone_lacks_fetches_it_first;
mod a_push_from_a_queued_head_is_refused;
mod a_push_is_scanned_where_the_clones_objects_are_read_only;
mod a_pushs_base_is_read_through_a_cache_that_each_push_only_tops_up;
mod a_question_shown_keeps_its_lines;
mod a_quoted_pipe_in_a_substitution_or_an_expansion_is_no_pipe;
mod a_quoted_substitution_runs_its_git_as_an_unquoted_one_does;
mod a_read_only_api_call_in_a_substitution_passes_the_merge_hold;
mod a_rebased_push_is_read_against_where_it_leaves_the_default_branch;
mod a_reference_handed_to_a_chat_names_only_a_confined_path;
mod a_refusal_of_the_forge_route_says_why_and_what_to_run;
mod a_refused_tag_release_or_fork_on_a_chat_route_is_asked_and_the_press_makes_what_was_shown;
mod a_remote_docker_pool_doctor_names_each_fault;
mod a_remote_docker_pool_is_reached_over_ssh;
mod a_remote_docker_pool_is_reached_over_tls;
mod a_remote_docker_pool_is_reached_through_a_docker_context;
mod a_remote_podman_pool_is_reached_over_ssh;
mod a_repo_is_saved_by_its_mode;
mod a_report_is_filed_only_with_the_purlis_sign_in;
mod a_report_waits_for_its_streams_consent;
mod a_repos_network_settings_never_reach_the_windows_git;
mod a_rest_path_by_the_chats_repo_id_is_read_as_its_repos_path;
mod a_runner_chats_doors_carry_its_forge_connections_and_go_with_it;
mod a_runners_chat_reaches_neither_its_link_key_nor_what_holds_it;
mod a_runners_chats_share_its_memory_for_real;
mod a_runners_forge_fetch_lands_in_a_quarantine_first;
mod a_runners_turns_come_back_with_its_code;
mod a_sandboxed_chat_commits_in_its_branch_folder_through_the_app;
mod a_sandboxed_chat_declares_its_branch_folder_done_through_the_app;
mod a_sandboxed_chat_listens_nowhere_under_seatbelt;
mod a_shell_built_forge_command_and_its_ref_routes_are_held;
mod a_shell_filled_field_value_on_a_fixed_issue_call_is_no_merge;
mod a_shell_filled_forge_api_argument_is_held;
mod a_shipped_binary_survives_a_graphql_block_string_the_parser_panics_on;
mod a_sign_in_keeps_the_right_credential_for_each_host;
mod a_signed_in_forge_token_never_reaches_a_chat;
mod a_skill_can_only_narrow_a_chat;
mod a_skill_changes_a_workspace_s_charter_through_purlis_s_tools;
mod a_stale_clone_is_told_and_fixed_without_losing_work;
mod a_stand_in_a_line_plants_is_held;
mod a_stand_in_under_a_trusted_name_is_held;
mod a_start_the_host_composes_runs_as_the_window_would_start_it;
mod a_steering_variable_set_on_the_process_is_what_the_library_reads;
mod a_string_a_runner_hands_a_shell_is_read_by_the_project_and_branch_git_guards;
mod a_subscriber_misses_and_duplicates_nothing_across_host_kills_and_seals;
mod a_substitution_in_a_word_not_wholly_bare_is_held_as_written_plainly;
mod a_substitution_is_read_wherever_the_shell_runs_it;
mod a_sweep_across_many_sources_holds_what_a_fresh_build_holds;
mod a_sweep_removes_one_folder_at_a_time_through_one_path;
mod a_task_branch_cut_from_an_integration_branch_is_read_through_the_route;
mod a_terminal_only_harness_runs_from_a_declaration_alone;
mod a_todo_is_recorded_once_and_forgotten_without_a_trace;
mod a_turn_that_ends_while_its_background_agents_work_needs_nobody;
mod a_turn_undo_matches_git;
mod a_variable_a_substitution_sets_does_not_hide_the_command_it_prefixes;
mod a_verdict_is_the_same_whatever_was_asked_before_it;
#[cfg(unix)]
mod a_vouch_the_disk_cuts_short_is_not_recorded;
mod a_watch_settles_a_merge_ask_whose_request_landed_another_way;
mod a_whole_first_send_reaches_a_docker_pools_runner;
mod a_whole_first_send_reaches_a_remote_docker_pools_runner;
mod a_window_error_becomes_a_crash_report_in_the_report_intake;
mod a_workspace_file_is_written_with_no_link_on_the_way;
mod a_workspace_s_finished_folders_are_pruned;
mod a_workspace_store_is_reached_with_no_link_on_the_way;
mod a_workspaces_repo_is_found_in_either_layout;
mod a_workspaces_repos_are_read_where_the_plane_keeps_them;
mod a_worktree_keeps_the_work_in_it;
mod a_wrapper_run_env_s_unpacks_is_judged_without_a_crash;
mod a_writing_chat_gets_a_branch_of_its_own;
mod an_always_send_draft_goes_only_to_the_report_intake;
mod an_answer_from_the_chats_own_reach_is_refused;
mod an_answer_holding_secrets_is_never_kept_in_the_etag_store;
mod an_answered_chat_becomes_one_send_of_usage_data;
mod an_archived_memory_is_listed_from_its_own_store;
mod an_artifacts_text_is_found_through_the_search_index;
mod an_ask_rule_never_weakens_a_deny;
mod an_ask_stands_where_the_kernel_says;
mod an_ask_to_let_a_chat_push_a_branch_names_only_branches_the_repo_lists;
mod an_auto_merge_is_refused_with_a_reason_and_never_held;
mod an_issue_body_is_always_sent_as_a_literal;
mod an_older_cluster_operator_is_updated_on_a_kind_cluster;
mod an_operators_rule_reads_every_spelling_of_its_program;
mod an_ssh_runner_host_outlives_the_sign_out_and_a_restart;
mod an_ssh_runner_takes_a_new_version_beside_the_old;
mod an_unattended_run_cannot_merge_a_request_by_any_route;
mod an_unmarked_gitlab_read_is_never_kept_in_the_etag_store;
mod any_file_in_a_piece_opens_in_the_light_editor;
mod attendance_is_one_fact_purlis_sets;
mod check_results_on_a_comparison;
mod claude_codes_own_sandbox_holds_the_settings_purlis_writes;
mod clones_outside_repos_are_listed_and_moved_on_request;
mod code_crosses_to_a_docker_pools_runner_and_back;
mod content_is_searched_across_branches;
mod dispatch_reads_the_attendance_fact;
mod each_backend_lists_a_merged_request;
mod each_repos_model_type_is_defined_once_in_core;
mod every_deferral_names_its_ticket;
mod every_driver_passes_one_conformance_suite;
mod every_ending_of_a_held_ci_push_reaches_its_chat;
mod every_first_party_source_file_carries_its_licence_header;
mod every_git_call_goes_through_the_runner;
mod every_guard_reads_a_hostile_command_in_linear_time;
mod every_inventory_row_maps_to_exactly_one_family;
mod every_journey_bug_maps_to_a_step_or_a_covering_test;
mod every_judgement_for_a_chat_takes_its_chain_floor;
mod every_named_limit_on_a_runners_path_is_sorted;
mod every_new_store_is_bounded;
mod every_repo_path_comes_from_the_resolver;
mod every_scanner_sees_a_clone_in_either_layout;
mod every_shipped_skill_names_only_purlis;
mod every_store_the_plane_format_names_has_a_tier;
mod every_test_here_runs_without_the_shells_steering;
mod every_third_party_call_is_listed_in_the_network_log;
mod every_waiting_purlis_command_says_where_it_waits;
mod fixture_planes;
mod forge_accounts;
mod forge_contract;
mod forge_device_sign_in;
mod forge_one_start_asks_the_keychain_once;
mod forge_scenarios;
#[cfg(all(unix, feature = "forge-wiring"))]
mod forge_smoke;
mod forge_state_is_read_from_a_cache_and_never_fetched;
mod gh_auth_status_and_own_repo_issue_search_are_answered_on_the_chats_repo;
mod gh_milestone_is_carried_on_the_chats_repo;
mod gh_pr_create_and_update_branch_are_answered_on_the_chats_repo;
mod gh_pr_edit_is_carried_on_the_chats_repo;
mod gh_run_view_jobs_pr_list_search_and_dependabot_alerts_are_answered_on_the_chats_repo;
mod github_review_requests_go_by_rest_never_by_graphql;
mod glab_reviewers_and_milestone_are_carried_on_the_chats_own_merge_request;
mod harness_profiles;
#[cfg(all(unix, feature = "forge-wiring"))]
mod journey_j1_a_chat_uses_gh_on_its_repo;
mod lock_acceptances_are_written_by_the_window_alone;
mod measure;
mod no_automatic_read_takes_the_index_lock;
mod no_count_says_thing_s;
mod no_effort_test_sleeps_or_reads_the_real_clock;
mod no_held_act_is_performed_without_the_persons_press;
mod no_multi_step_git_operation_runs_at_a_plane_root;
mod no_old_name_is_spelled_in_the_window_or_its_assets;
mod no_old_name_is_spelled_outside_the_name_module;
mod no_tracked_file_is_one_a_sandboxed_chat_may_not_write;
mod nothing_escapes;
mod nothing_escapes_a_worktree;
mod nothing_escapes_while_a_writer_races;
#[cfg(feature = "forge-wiring")]
mod old_forge_routes_are_replaced_by_the_sign_in;
mod one_function_deletes_every_branch;
mod one_login_end_to_end;
mod one_reading_of_a_folder;
mod only_attendance_compares_permission_mode_with_bypass;
mod only_reposmodel_badge_counts_what_needs_you;
mod only_the_resolver_builds_the_native_transport;
mod only_the_updater_and_report_name_charters_own_address;
mod pool_setup_on_a_kind_cluster;
mod profiles_are_refused_when_git_would_carry_them;
mod project_skills_move_without_a_chat_losing_one;
mod project_templates;
mod provisioning_is_the_persons_press_in_the_window_only;
mod recall_reads_only_the_plane;
mod recall_through_the_index_finds_what_the_scan_finds;
mod recorded_corpus;
mod rename_local_copies_keychain_items_before_switching;
mod rename_local_follows_the_app_to_its_purlis_identity;
mod rename_local_keeps_file_vaults_whole;
mod rename_local_moves_local_state_and_puts_it_back;
mod rename_local_moves_the_harness_plugin;
mod rename_plane_is_one_commit;
mod resuming_a_session_record;
mod round_eights_a_path_that_names_gh_passes_and_a_shell_filled_forge_word_is_held;
mod round_elevens_a_forge_call_passes_only_when_it_is_plainly_a_known_command;
mod round_five_write_path_braces_and_heredoc_delimiter;
mod round_fives_case_word_is_read_with_its_quotes;
mod round_fours_readings_close_the_last_routes;
mod round_nines_a_shell_filled_noun_or_verb_after_a_forge_word_is_held;
mod round_seven_b_time_heredoc_stdin;
mod round_sevens_a_forge_call_behind_any_program_is_held;
mod round_sevens_hold_when_unsure;
mod round_sixes_a_case_the_reader_does_not_parse_is_held;
mod round_tens_one_rule_for_the_words_up_to_a_forge_verb;
mod round_thirteens_find_plus_and_the_minimal_names_only_list;
mod round_threes_leaks_are_closed_by_grammar;
mod round_twelves_a_flag_value_and_a_find_placeholder_hide_no_call;
mod search_is_measured_on_large_repos;
mod set_key_never_writes_a_charter_toml_that_does_not_read;
mod seven_unsafe_blocks;
mod shown_is_the_pythons_readable;
mod starting_a_chat_on_a_profile;
mod starting_work_on_an_issue_pushes_its_branch_and_its_request_closes_it;
mod sweep;
mod sweep_holds_the_effort_s_types_in_one_core_module;
mod the_app_merges_on_the_persons_press_and_the_chat_never_merges;
mod the_app_reads_a_kept_token_once_per_run;
mod the_briefing_follows_attendance_not_the_harness_mode;
mod the_browser_skills_terminal_flow_keeps_playwrights_output_out_of_the_project;
mod the_closed_list_is_conditional_and_its_etag_is_kept_without_the_page;
mod the_commit_gate_reads_the_attendance_fact;
mod the_e2e_clock_feature_carries_only_the_clock;
mod the_event_log_keeps_a_thousand_events_a_second;
mod the_forge_census_holds_the_proxys_verdict_on_every_github_repo_route_and_field;
mod the_forge_census_holds_the_proxys_verdict_on_every_gitlab_project_route_and_field;
mod the_forges_tips_are_fetched_into_refs_within_limits;
mod the_golden_rule_and_the_prose_guards_answer_what_the_python_answers;
mod the_grant_store_rejects_a_merge_grant;
mod the_guards_know_the_cli_by_both_its_names;
mod the_guards_read_these_lines_as_a_shell_does;
mod the_handoff_guard_answers_what_the_python_answers;
mod the_host_records_the_unshared_memory_the_briefing_says;
mod the_index_is_read_and_repaired_by_the_rules_an_edit_keeps;
mod the_leak_guard_answers_what_the_python_answers;
mod the_leak_guard_reads_a_path_handed_to_any_program;
mod the_local_layer_has_one_reader;
mod the_local_project_runs_sandboxed_chats;
mod the_merge_hold_reads_a_large_body_once_on_each_reading;
mod the_named_spin_loops_and_fake_homes_never_hang_in_a_sandboxed_chat;
mod the_native_transport_asks_conditionally_and_once;
mod the_one_route_is_taught_in_the_same_words;
mod the_persons_workspace_files_are_written_and_nothing_else;
mod the_plane_root_guards_answer_what_the_python_answers;
mod the_plane_root_lists_the_project_but_what_purlis_keeps;
mod the_profiles_a_wrapped_chat_starts_under_are_written_out;
mod the_record_brings_a_profile_back;
mod the_refresher_writes_the_key_the_panel_reads;
mod the_repo_list_puts_projects_first;
mod the_repos_model_s_names_are_its_own;
mod the_runner_image_and_its_plugin_change_only_with_the_runner_contract;
mod the_second_token_is_kept_apart_and_never_on_a_chat_route;
mod the_session_host_log_is_capped_and_keeps_older_files;
mod the_shell_is_read_the_way_python_reads_it;
mod the_weekly_count_is_a_switch_of_its_own;
mod the_window_asks_its_forge_with_the_purlis_sign_in;
mod this_machine_forgets_and_revokes;
mod unrecorded_clones_raise_one_ask;
mod upgrading_leaves_every_chat_start_as_it_was_and_records_its_folder;
mod usage_data_is_answered_in_the_window_alone;
mod what_codex_keeps_of_a_briefing_and_takes_in_mid_chat_is_measured;
mod when_the_forge_cache_is_refreshed;
mod workspace_remove_clears_only_its_own_exclude_lines;

/// Set on the child [`alone`] starts.
const ALONE: &str = "CORE_TEST_ALONE";

/// For a test that changes or measures what its whole process shares: the working directory, a
/// resource limit, the forge sign-ins handed over, the mark that this process is the app, what the
/// process holds in memory. Whether it has just been run again in a process of its own, so that
/// the caller has nothing left to do and returns.
///
/// Each of those tests was a binary of its own until #3613. nextest already runs every test in a
/// process of its own, so there this answers `false` at once; `cargo test` runs this binary's
/// tests as threads of one process, and there it re-runs the test by its libtest name, which is
/// the name its thread was given.
pub(crate) fn alone() -> bool {
    if std::env::var_os(ALONE).is_some()
        || std::env::var_os("NEXTEST_EXECUTION_MODE").is_some_and(|mode| mode == "process-per-test")
    {
        return false;
    }
    let me = std::thread::current();
    let name = me
        .name()
        .filter(|name| *name != "main")
        .expect("libtest names the thread a test runs on after the test");
    purlis_core::testrun::rerun(&[name], &[(ALONE, std::ffi::OsStr::new("1"))]);
    true
}

/// The `.rs` files straight under `tests/` that are binaries of their own on purpose.
const OWN_BINARIES: [&str; 2] = [
    "design_tokens_memory.rs",
    "a_runner_holds_a_profile_once_as_it_keeps_it.rs",
];

/// A `.rs` file straight under `tests/` is a test binary of its own, which links the whole
/// graph again: the cost this layout exists to remove. A new test file goes in this folder,
/// with a `mod` line above.
#[test]
fn every_test_file_is_a_module_of_this_one_binary() {
    purlis_core::unsteered!();
    let tests = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let mut binaries: Vec<String> = std::fs::read_dir(&tests)
        .expect("the tests folder")
        .map(|entry| entry.expect("an entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "rs"))
        .filter_map(|path| Some(path.file_name()?.to_str()?.to_owned()))
        .filter(|name| !OWN_BINARIES.contains(&name.as_str()))
        .collect();
    binaries.sort();
    assert!(
        binaries.is_empty(),
        "each of these is a test binary of its own; move it into tests/it/ as a module: {binaries:?}"
    );
}

/// A file in this folder that no `mod` line above names is never compiled, so its tests would
/// quietly stop running.
#[test]
fn every_file_in_this_folder_is_a_module_above() {
    purlis_core::unsteered!();
    let here = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/it");
    let declared = include_str!("main.rs");
    let mut missing: Vec<String> = std::fs::read_dir(&here)
        .expect("this folder")
        .map(|entry| entry.expect("an entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "rs"))
        .filter_map(|path| Some(path.file_stem()?.to_str()?.to_owned()))
        .filter(|name| name != "main" && !declared.contains(&format!("\nmod {name};\n")))
        .collect();
    missing.sort();
    assert!(
        missing.is_empty(),
        "add `mod <name>;` above for: {missing:?}"
    );
}
