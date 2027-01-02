// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Usage data, tested at the crate's interface (#10706): facts, an answer and a time go in, and
//! the exact bytes that would leave come out, or none.

mod a_blocked_setup_step_leaves_once;
mod a_build_given_the_key_needs_a_finished_notice;
mod a_milestone_is_told_whenever_it_first_happens;
mod a_milestone_leaves_once_with_its_exact_bytes;
mod a_milestone_that_already_happened_is_never_sent;
mod a_newer_builds_file_is_read_and_kept;
mod a_wrong_clock_or_a_sleep_breaks_no_rule;
mod an_active_day_leaves_as_one_summary;
mod it_is_sent_at_most_once_a_day;
mod moving_the_notice_asks_nobody_again;
mod nothing_is_kept_or_sent_without_a_standing_yes;
mod one_write_at_a_time_and_none_left_over;
mod only_approved_fields_leave;
mod posthog_receives_these_bytes;
mod support;
mod the_id_lasts_thirteen_months;
mod the_phone_can_link_it;
mod where_a_person_gets_stuck;
