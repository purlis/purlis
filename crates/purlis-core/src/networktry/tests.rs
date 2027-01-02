// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;
use std::net::{Ipv4Addr, TcpListener};

const CLUSTER: &str = "3e9a4b2c-7d10-4f5e-8a6b-9c0d1e2f3a4b";
const NOW: u64 = 1_798_700_000;

fn last(found: Found, ago: u64) -> Kept {
    Kept {
        found,
        at: NOW - ago,
        cluster: CLUSTER.into(),
        operator: "pod-1".into(),
        runner: "team/team@ab".into(),
    }
}

fn words(found: Found, ago: u64) -> (Answer, String, String) {
    let said = said(&last(found, ago), Some(CLUSTER), NOW);
    (said.answer, said.title, said.more)
}

/// A port that takes each connection and closes it.
fn answering() -> SocketAddr {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let at = listener.local_addr().unwrap();
    std::thread::spawn(move || for _taken in listener.incoming() {});
    at
}

/// A port nothing answers on.
fn silent() -> SocketAddr {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    listener.local_addr().unwrap()
}

fn rounds_at(allowed: SocketAddr, forbidden: SocketAddr) -> Vec<Round> {
    tried(
        [allowed, forbidden],
        Duration::from_secs(1),
        Duration::from_millis(1),
    )
}

/// The allowed port alone answers twice in a row: enforced, with no wait between.
#[test]
fn the_allowed_port_alone_answering_twice_is_enforced() {
    let started = std::time::Instant::now();
    let rounds = tried(
        [answering(), silent()],
        Duration::from_secs(1),
        Duration::from_secs(60),
    );
    assert!(started.elapsed() < Duration::from_secs(60), "it waited");
    assert_eq!(rounds, vec![[true, false, true]; 2]);
    assert_eq!(judged(&rounds), Some(true));
}

/// Both ports answer, before and after the policies had time to be applied: not enforced.
#[test]
fn both_ports_answering_twice_some_time_apart_is_not_enforced() {
    let applied = Duration::from_millis(300);
    let started = std::time::Instant::now();
    let rounds = tried([answering(), answering()], Duration::from_secs(1), applied);
    assert!(started.elapsed() >= applied, "it didn't wait");
    assert_eq!(rounds, vec![[true, true, true]; 2]);
    assert_eq!(judged(&rounds), Some(false));
}

/// One round alone says neither: a connection lost on its way looks like one a policy stopped, and
/// a policy may be applied a moment late. Nor do two that differ.
#[test]
fn one_round_or_two_that_differ_tell_nothing() {
    let (held, not_held, lost) = (
        [true, false, true],
        [true, true, true],
        [false, false, false],
    );
    for rounds in [
        &[held][..],
        &[not_held],
        &[held, not_held],
        &[not_held, held],
        &[held, not_held, held],
        &[held, held, lost],
        &[held, lost, held],
    ] {
        assert_eq!(judged(rounds), None, "{rounds:?}");
    }
}

/// A network that carries nothing, or carries it now and then, says nothing of the policies.
#[test]
fn anything_else_tells_nothing() {
    assert_eq!(judged(&rounds_at(silent(), silent())), None);
    for round in [
        [false, false, true],
        [true, false, false],
        [false, true, false],
        [true, true, false],
    ] {
        assert_eq!(judged(&[round, round]), None, "{round:?}");
    }
    assert_eq!(judged(&[]), None);
}

/// The last two rounds count: policies applied after the first are enforced.
#[test]
fn policies_applied_late_are_enforced() {
    assert_eq!(
        judged(&[[true, true, true], [true, false, true], [true, false, true]]),
        Some(true)
    );
}

/// A runner's `purlis` from before the try is told by its own refusal of the word.
#[test]
fn a_runner_from_before_the_try_is_told_by_its_refusal() {
    assert!(knows_no_try(
        "kubectl exec failed: error: unexpected argument '--network-try' found"
    ));
    for other in [
        "",
        "kubectl exec failed: error: unexpected argument '--pair' found",
        "the cluster operator's address is not one this runner tries",
    ] {
        assert!(!knows_no_try(other), "{other}");
    }
}

#[test]
fn only_what_the_runners_command_prints_is_read() {
    assert_eq!(
        printed("{\"rounds\":[[true,false,true]]}\n"),
        Some(vec![[true, false, true]])
    );
    for other in [
        "",
        "{}",
        "{\"rounds\":[]}",
        "{\"rounds\":[[true,false]]}",
        "{\"rounds\":[[true,false,true]],\"more\":1}",
        "{\"rounds\":[[true,true,true],[true,true,true],[true,true,true],[true,false,true]]}",
        "error: unexpected argument '--network-try' found",
    ] {
        assert_eq!(printed(other), None, "{other}");
    }
}

/// A runner is pointed at an address in the four private ranges and nothing else.
#[test]
fn a_try_is_made_only_at_a_private_address() {
    for not in [
        "8.8.8.8",
        "9.255.255.255",
        "11.0.0.0",
        "100.64.0.7",
        "169.254.169.254",
        "172.15.255.255",
        "172.32.0.0",
        "192.167.255.255",
        "192.169.0.0",
        "::ffff:8.8.8.8",
        "2001:db8::7",
        "fbff::1",
        "fe80::1",
        "127.0.0.1",
        "::1",
        "::ffff:127.0.0.1",
        "0.0.0.0",
        "224.0.0.1",
        "10.0.0.1:22",
        "operator.purlis-system",
        "--pair",
        "",
    ] {
        assert!(address_of(not).is_none(), "{not}");
        assert!(try_here(not).is_err(), "{not}");
    }
    for tried in [
        "10.0.0.0",
        "10.244.0.7",
        "172.16.0.0",
        "172.31.255.255",
        "192.168.0.7",
        "fc00::1",
        "fd00::7",
    ] {
        assert_eq!(address_of(tried), tried.parse().ok(), "{tried}");
    }
    assert_eq!(address_of("::ffff:10.244.0.7"), "10.244.0.7".parse().ok());
}

#[test]
fn a_pools_status_names_the_pod_that_answers_a_try() {
    let read = |said: serde_json::Value| {
        Answering::from_status(&serde_json::json!({ "networkTry": said }))
    };
    assert_eq!(
        read(serde_json::json!({"pod": "pod-1", "address": "10.244.0.7"})),
        Some(Answering {
            pod: "pod-1".into(),
            address: "10.244.0.7".parse().ok()
        })
    );
    assert_eq!(
        read(serde_json::json!({"pod": "pod-1", "address": null})),
        Some(Answering {
            pod: "pod-1".into(),
            address: None
        })
    );
    assert_eq!(read(serde_json::Value::Null), None);
    assert_eq!(read(serde_json::json!({"pod": "a pod\n"})), None);
    assert_eq!(Answering::from_status(&serde_json::json!({})), None);
}

#[test]
fn each_answer_has_its_words() {
    assert_eq!(
        words(Found::Enforced, 10),
        (
            Answer::Enforced,
            "Network policies are enforced".into(),
            "Checked from a runner just now.".into()
        )
    );
    assert_eq!(
        words(Found::NotEnforced, 600),
        (
            Answer::NotEnforced,
            "Network policies aren't enforced".into(),
            "The pool works, but this cluster doesn't apply purlis's network rules for its \
             runners. Checked from a runner 10 minutes ago."
                .into()
        )
    );
    for (found, more) in [
        (
            Found::OlderOperator,
            "purlis's cluster operator, or its definitions, are older than this check. Update \
             both, then press Check again.",
        ),
        (
            Found::OlderRunner,
            "The pool's runner is older than this check. Ask whoever runs the cluster to update \
             the runner image its Pool names. The next runner then checks by itself.",
        ),
        (
            Found::Unclear,
            "The try from a runner gave no clear answer. Press Check again to try once more.",
        ),
        (
            Found::Address,
            "The operator's address on this cluster is one this check can't use.",
        ),
        (
            Found::Unasked,
            "This pool signs in with a program you haven't said purlis may run. Look at it in \
             Pool setup or in the pool's settings. Once you say yes, press Check again.",
        ),
    ] {
        assert_eq!(
            words(found, 10),
            (
                Answer::NotChecked,
                "Network policies not checked".into(),
                more.into()
            )
        );
    }
    assert_eq!(Said::not_yet().title, "Network policies not checked yet");
}

/// An answer counts for a day, for its own cluster and operator pod.
#[test]
fn an_old_answer_or_one_about_something_else_is_not_checked() {
    let day = COUNTS_FOR.as_secs();
    assert_eq!(words(Found::Enforced, day).0, Answer::Enforced);
    let old = words(Found::Enforced, day + 1);
    assert_eq!(old.0, Answer::NotChecked);
    assert!(old.2.contains("more than a day old"), "{}", old.2);
    assert_eq!(words(Found::Replaced, 10).2, old.2);
    let elsewhere = said(&last(Found::NotEnforced, 10), Some("another"), NOW);
    assert_eq!(elsewhere.more, old.2);
    // A clock set back makes an answer from the future: it doesn't count.
    let mut ahead = last(Found::Enforced, 0);
    ahead.at = NOW + 60;
    assert_eq!(said(&ahead, Some(CLUSTER), NOW).answer, Answer::NotChecked);
}
