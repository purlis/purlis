// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A run of wrappers that `env -S` unpacks is judged, never crashed on** (#9251).
//!
//! `env -S 'sh -c'` packs words into one, and the caps read them back as words in front of the
//! program. The layer count once read past the segment's end there and panicked. A guard that
//! panics refuses the call (`toolgate`'s own boundary, and the hook process's panic hook), so
//! a crash is never a let-through, but it is no answer either: every such line is judged on
//! what it runs.

use std::path::{Path, PathBuf};

use proptest::prelude::*;
use purlis_core::forge::{Forge, Kind};
use purlis_core::guardcaps;
use purlis_core::handoffguard::Caller;
use purlis_core::toolgate::{self, Call, Launched, Plane};

/// The verdict on `cmd`, inside a plane or out of one.
fn verdict(cmd: &str, in_a_plane: bool) -> Option<toolgate::Verdict> {
    let dir = tempfile::tempdir().expect("a directory");
    let root = dir.path().display().to_string();
    let state: PathBuf = dir.path().join(".charter");
    let forges = vec![
        Forge::default_of(Kind::GitHub),
        Forge::default_of(Kind::GitLab),
    ];
    let plane = Plane {
        root: &root,
        forges: &forges,
        session_dir: "",
        launched: Launched::default(),
    };
    let call = Call {
        command: cmd,
        cwd: &root,
        state_dir: Path::new(&state),
        caller: Caller {
            agent_id: None,
            harness: Some("claude-code"),
            permission_mode: Some("default"),
        },
    };
    toolgate::verdict(&call, in_a_plane.then_some(&plane))
}

fn crashed(verdict: Option<&toolgate::Verdict>) -> bool {
    verdict.is_some_and(|v| v.reason == toolgate::CRASHED)
}

#[test]
fn a_shell_env_s_unpacks_is_judged_and_not_crashed_on() {
    purlis_core::unsteered!();
    for cmd in [
        "env -S 'sh -c'",
        "env -S \"bash -lc\" ls",
        "env -S 'env -S \"sh -c\"'",
        "nice env -iS'sh -c'",
    ] {
        assert_eq!(guardcaps::refusal(cmd), None, "{cmd}");
        for in_a_plane in [true, false] {
            let judged = verdict(cmd, in_a_plane);
            assert!(!crashed(judged.as_ref()), "{cmd}: {judged:?}");
        }
    }
}

#[test]
fn layers_env_s_unpacks_count_toward_the_cap() {
    purlis_core::unsteered!();
    let past = format!("env -S '{}' ls", "eval ".repeat(guardcaps::MAX_LAYERS));
    let refused = verdict(&past, false);
    assert_eq!(
        refused.map(|v| v.reason),
        Some(guardcaps::REASON.to_owned()),
        "{past}"
    );
}

/// A word of a line with wrappers, shells' `-c` and `env -S` in it, quoted as people write
/// them.
fn word() -> impl Strategy<Value = &'static str> {
    prop::sample::select(vec![
        "env",
        "-S",
        "-iS",
        "'sh -c'",
        "\"bash -lc\"",
        "'env -S sh\\_-c'",
        "-S'eval eval'",
        "sh",
        "-c",
        "-lc",
        "eval",
        "nice",
        "timeout 5",
        "nohup",
        "x",
        "ls",
        "-i",
        "--",
        "a=b",
        "';'",
        "|",
        ";",
    ])
}

#[test]
fn no_wrapper_or_env_s_line_crashes_the_caps_or_the_verdict() {
    purlis_core::unsteered!();
    proptest!(ProptestConfig { cases: 128, ..ProptestConfig::default() }, |(
        words in prop::collection::vec(word(), 1..10),
        in_a_plane in any::<bool>(),
    )| {
        let cmd = words.join(" ");
        let _ = guardcaps::refusal(&cmd);
        let judged = verdict(&cmd, in_a_plane);
        prop_assert!(!crashed(judged.as_ref()), "{}: {:?}", cmd, judged);
    });
}
