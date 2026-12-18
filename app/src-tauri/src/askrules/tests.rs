// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use purlis_core::harness::hooked::{HookAsks, Source};
use purlis_core::harness::model::ChoiceKind;

use super::*;

/// Chat 3's hooks, holding one ask to run `ls`, raised at `at`.
fn holding(at: Instant) -> HookAsks {
    let hooks = HookAsks::new(Arc::new(purlis_core::harness::asks::Asks::new()));
    let payload = serde_json::json!({
        "hook_event_name": "PermissionRequest",
        "tool_name": "Bash",
        "tool_input": {"command": "ls"},
    });
    hooks
        .raise("3", Source::ClaudeCode, &payload, at)
        .expect("held");
    hooks
}

#[test]
fn an_answer_given_through_the_session_host_counts_with_how_long_its_ask_waited() {
    let raised_at = Instant::now();
    let hooks = holding(raised_at);
    let (ask, allow, refuse) = {
        let (raised, _) = hooks.pending_since(raised_at).remove(0);
        let of = |allows: bool| {
            raised
                .ask
                .options
                .iter()
                .find(|one| (one.kind == ChoiceKind::Allow) == allows)
                .expect("offered")
                .id
                .clone()
        };
        (raised.id.to_string(), of(true), of(false))
    };
    let now = raised_at + Duration::from_secs(20);
    let data = tempfile::tempdir().expect("a data home");
    let store = Store::in_data(data.path());
    let root = Path::new("/projects/shop");

    Carried::of(&hooks, root, 3, &ask, &allow, now, 10_000)
        .expect("held")
        .note(&store, 10_000);
    Carried::of(&hooks, root, 3, &ask, &refuse, now, 10_000)
        .expect("held")
        .note(&store, 10_000);

    let answered = store.read().answered;
    assert_eq!(answered.len(), 2);
    let allowed = &answered[0];
    assert_eq!(allowed.project, purlis_core::askrules::project_of(root));
    assert_eq!(allowed.session, 3);
    assert_eq!(allowed.option, allow);
    assert!(allowed.allows);
    assert_eq!(allowed.raised, Some(10_000 - 20));
    assert!(
        !allowed.request.is_empty(),
        "a command's ask names its request, for the same request's offer"
    );
    assert!(!answered[1].allows);
}

#[test]
fn an_answer_to_an_ask_the_hooks_do_not_hold_is_not_noted() {
    let now = Instant::now();
    let hooks = holding(now);
    let ask = hooks.pending_since(now)[0].0.id.to_string();
    assert_eq!(
        Carried::of(&hooks, Path::new("/p"), 4, &ask, "allow", now, 1),
        None
    );
    assert_eq!(
        Carried::of(&hooks, Path::new("/p"), 3, "elsewhere", "allow", now, 1),
        None
    );
    assert_eq!(
        Carried::of(&hooks, Path::new("/p"), 3, &ask, "no such", now, 1),
        None
    );
}
