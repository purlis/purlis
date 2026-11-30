// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::time::Duration;

use purlis_session_protocol::hostlink::Status;
use purlis_session_protocol::steps::{Cause, Took};

use super::{Standing, State, StepTime};

fn refused_after(attempt: u32, next: Duration) -> Status {
    let now = tokio::time::Instant::now();
    Status {
        up: false,
        attempt,
        cause: Some(Cause::Unreachable),
        next_try: Some(now + next),
        last_dial: vec![
            Took {
                step: "link_check",
                outcome: "done",
                ms: 40,
            },
            Took {
                step: "link_handshake",
                outcome: "refused",
                ms: 2000,
            },
            Took {
                step: "link_dial",
                outcome: "refused",
                ms: 2210,
            },
        ],
        rtt: None,
    }
}

#[test]
fn a_pool_that_keeps_failing_says_its_state_cause_attempt_next_try_and_last_links_steps() {
    let status = refused_after(3, Duration::from_millis(4200));

    let standing = Standing::of("lab", Some(&status)).expect("a pool's name");

    assert_eq!(standing.state, State::Unreachable);
    assert_eq!(
        standing.lines(),
        [
            "Pool lab: unreachable, and purlis keeps trying.",
            "Cause: unreachable",
            "Attempt: 3, the next in 5 s",
            "Last link: link_check 40 ms, link_handshake refused after 2000 ms, link_dial refused \
             after 2210 ms",
        ]
    );
}

#[test]
fn a_linked_pool_says_its_round_trip_and_a_pool_with_no_link_says_so() {
    let up = Status {
        up: true,
        rtt: Some(Duration::from_millis(38)),
        ..Status::default()
    };

    let linked = Standing::of("lab", Some(&up)).expect("a pool's name");
    let unlinked = Standing::of("lab", None).expect("a pool's name");

    assert_eq!(linked.lines(), ["Pool lab: linked.", "Round trip: 38 ms"]);
    assert_eq!(unlinked.state, State::NotLinked);
}

#[test]
fn a_stop_is_its_own_state_and_says_no_next_try() {
    for (cause, state) in [
        (Cause::Refused, State::Refused),
        (Cause::HostKeyChanged, State::HostKeyChanged),
        (Cause::KeyChanged, State::KeyChanged),
        (Cause::Gone, State::RunnerGone),
    ] {
        let status = Status {
            attempt: 1,
            cause: Some(cause),
            ..Status::default()
        };
        let standing = Standing::of("lab", Some(&status)).expect("a pool's name");
        assert_eq!(standing.state, state, "{cause:?}");
        assert!(
            standing
                .lines()
                .contains(&"Attempt: 1, and no next try on its own".to_owned()),
            "{:?}",
            standing.lines()
        );
    }
}

/// What a peer could send in each free field: a host, a user, a path, a key and a forged line.
const LEAKS: [&str; 6] = [
    "me@build.example.com",
    "ssh://me@10.0.0.7:22",
    "/Users/me/.ssh/id_ed25519",
    "SHA256:uNiVztksCsDhcc0u9e8BujQXVUpKZIDTMczCvj3tD2s",
    "10.0.0.7",
    "done\nPool lab: linked.",
];

#[test]
fn a_standing_read_off_the_wire_shows_no_host_user_path_or_key() {
    for leak in LEAKS {
        let sent = Standing {
            pool: "lab".to_owned(),
            state: State::Unreachable,
            cause: Some(leak.to_owned()),
            attempt: 1,
            next_try_in_ms: None,
            last_link: vec![
                StepTime {
                    step: leak.to_owned(),
                    outcome: "done".to_owned(),
                    ms: 1,
                },
                StepTime {
                    step: "link_dial".to_owned(),
                    outcome: leak.to_owned(),
                    ms: 2,
                },
                StepTime {
                    step: "link_dial".to_owned(),
                    outcome: "refused".to_owned(),
                    ms: 3,
                },
            ],
            rtt_ms: None,
            last_found: Some(leak.to_owned()),
        };

        let shown = sent.checked().expect("its pool's name is a pool's");

        let printed = format!(
            "{}\n{}",
            shown.lines().join("\n"),
            serde_json::to_string(&shown).expect("json")
        );
        assert!(!printed.contains(leak), "{leak:?} reached:\n{printed}");
        assert!(
            printed.contains("link_dial refused after 3 ms"),
            "{printed}"
        );
    }
}

#[test]
fn a_pool_named_like_a_host_or_a_path_is_no_pool() {
    for leak in LEAKS {
        assert_eq!(Standing::of(leak, None), None, "{leak:?}");
        let sent = Standing::of("lab", None).expect("a pool's name");
        let sent = Standing {
            pool: leak.to_owned(),
            ..sent
        };
        assert_eq!(sent.checked(), None, "{leak:?}");
    }
}

#[test]
fn a_pool_says_what_its_last_check_found_in_a_word_of_its_own() {
    let found = |word: &str| Standing {
        last_found: Some(word.to_owned()),
        ..Standing::of("lab", None).expect("a pool's name")
    };

    let no_answer = found("no-answer").checked().expect("a pool's name");
    let passed = found("passed").checked().expect("a pool's name");
    let unheard = found("build.example.com").checked().expect("a pool's name");

    assert!(
        no_answer
            .lines()
            .contains(&"Last check found: no-answer".to_owned()),
        "{:?}",
        no_answer.lines()
    );
    assert!(
        passed.lines().contains(&"Last check: passed".to_owned()),
        "{:?}",
        passed.lines()
    );
    assert_eq!(unheard.last_found, None);
}
