// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **One line, one verdict** (#10340): a guard keeps what a long text reads as, so that one call
//! reads it once, and what it kept for an earlier call must not answer for a later one. Each line
//! here is asked alone, on a thread of its own, and then on one thread after the others, twice
//! running, and gets the verdict it got alone.
//!
//! Each line is longer than the readers keep a reading from, and most show their command on one of
//! the guards' further readings alone, so a kept reading that forgot to ask for that reading would
//! let the line through the second time.

use std::path::PathBuf;

use purlis_core::forge::Forge;
use purlis_core::handoffguard::Caller;
use purlis_core::toolgate::{self, Call, Launched, Plane};

/// Longer than every reader's least kept text.
const LONG: usize = 5000;

/// Shapes a held command stands in, `{}`, each read another way by one of the guards' readings.
const SHAPES: &[&str] = &[
    "{}",
    "eval ${x:-{}}",
    "eval ${x:-true;{}}",
    "case x in x) {};; esac",
    "x=$(true) {}",
    "echo $(true)#b; {}",
    "echo `true # b`; {}",
    "echo a # it's\n{}\necho '",
    "echo $(true)#it's\n{}\necho '",
    "bash <<'EOF'\n{}\nEOF",
    "cat <<'EOF'\nx\nEOF\neval ${x:-{}}",
];

struct Project {
    _dir: tempfile::TempDir,
    root: PathBuf,
    forges: Vec<Forge>,
}

impl Project {
    fn new() -> Self {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let root = std::fs::canonicalize(dir.path()).expect("the root resolves");
        std::fs::create_dir_all(root.join(".git")).expect("mkdir");
        let forges = purlis_core::forge::known_ordered(&root);
        Self {
            _dir: dir,
            root,
            forges,
        }
    }

    /// The refusal `cmd` earns in the project's root, in a chat with prompts off.
    fn refusal(&self, cmd: &str) -> Option<String> {
        let root = self.root.display().to_string();
        let plane = Plane {
            root: &root,
            forges: &self.forges,
            session_dir: &root,
            launched: Launched {
                sandboxed: true,
                chat_dir: Some(&root),
                attendance: None,
            },
        };
        toolgate::verdict(
            &Call {
                command: cmd,
                cwd: &root,
                state_dir: &self.root.join(".charter"),
                caller: Caller {
                    agent_id: None,
                    harness: Some("claude-code"),
                    permission_mode: Some("bypassPermissions"),
                },
            },
            Some(&plane),
        )
        .map(|v| format!("{:?}: {}: {}", v.arm, v.reason, v.denial))
    }

    /// [`Self::refusal`] on a thread that has read nothing yet.
    fn refusal_alone(&self, cmd: &str) -> Option<String> {
        std::thread::scope(|threads| {
            threads
                .spawn(|| self.refusal(cmd))
                .join()
                .expect("the guard answers")
        })
    }
}

#[test]
fn a_long_line_gets_the_verdict_it_gets_alone_after_any_other() {
    purlis_core::unsteered!();
    let p = Project::new();
    let pad = "y".repeat(LONG);
    let lines: Vec<String> = SHAPES
        .iter()
        .flat_map(|shape| {
            ["gh pr merge 5", "echo done"]
                .map(|command| format!("echo {pad}\n{}", shape.replace("{}", command)))
        })
        .collect();
    let alone: Vec<Option<String>> = lines.iter().map(|line| p.refusal_alone(line)).collect();
    for (line, verdict) in lines.iter().zip(&alone) {
        if line.contains("gh pr merge") {
            assert!(verdict.is_some(), "let through: {:?}", &line[LONG..]);
        }
    }
    for (line, verdict) in lines.iter().zip(&alone) {
        for time in ["first", "second"] {
            let after_others = p.refusal(line);
            assert_eq!(&after_others, verdict, "{time} time: {:?}", &line[LONG..]);
        }
    }
}
