// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A link's wait for a runner's answer is its pool's "Longest wait for a runner's answer"**
//! (#4470, spec #4275): one wait, as a person reads it, so raising the limit moves it. With no
//! pool's limit to read, it is that limit's own default: one number, never a second one.

use std::time::Duration;

use purlis_core::dockerpool::Image;
use purlis_core::poollimits::{ANSWER_WAIT, LimitId};
use purlis_core::runners::{Pool, Set, longest_answer_of, record_pool, set_pool_limit};

fn a_pool_kept_in(config: &std::path::Path, name: &str) {
    let image = Image::pinned(&format!(
        "ghcr.io/purlis/purlis-runner@sha256:{}",
        "0".repeat(64)
    ))
    .unwrap();
    record_pool(config, &Pool::new(name, image, Set::default()).unwrap()).unwrap();
}

#[test]
fn a_link_whose_pools_answer_wait_is_raised_waits_that_long() {
    purlis_core::unsteered!();
    let config = tempfile::tempdir().unwrap();
    a_pool_kept_in(config.path(), "builds");
    set_pool_limit(config.path(), "builds", LimitId::AnswerWait, Some(90)).unwrap();
    assert_eq!(
        longest_answer_of(config.path(), "builds"),
        Duration::from_secs(90)
    );
    set_pool_limit(config.path(), "builds", LimitId::AnswerWait, None).unwrap();
    assert_eq!(longest_answer_of(config.path(), "builds"), ANSWER_WAIT);
}

#[test]
fn with_no_pools_limit_to_read_a_link_waits_the_limits_own_default() {
    purlis_core::unsteered!();
    assert_eq!(
        ANSWER_WAIT,
        Duration::from_secs(LimitId::AnswerWait.limit().default),
        "the default a pool's limit shows is the wait with no pool"
    );
    let config = tempfile::tempdir().unwrap();
    assert_eq!(longest_answer_of(config.path(), "not-kept"), ANSWER_WAIT);
}
