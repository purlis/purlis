// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Usage data, tested at the crate's interface (#10706): facts, an answer and a time go in, and
//! the exact bytes that would leave come out, or none.

mod a_milestone_leaves_once_with_its_exact_bytes;
mod a_milestone_that_already_happened_is_never_sent;
mod it_is_sent_at_most_once_a_day;
mod nothing_is_kept_or_sent_without_a_standing_yes;
mod only_approved_fields_leave;
mod support;
mod the_id_lasts_thirteen_months;
mod the_phone_can_link_it;
