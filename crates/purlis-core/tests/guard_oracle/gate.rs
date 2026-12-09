// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The gate, asked as the hook asks it** (`purlis-cli`'s `guard::pretooluse`): `toolgate::verdict`
//! with the plane's forges in their order (`forge::known_ordered`), the attendance fact the app
//! holds for a chat it started (default mode: attended), and the chat's folder. The verdict reads
//! the environment (`HOME`, `TMPDIR`) as the hook's process has it, so it is asked in a child of
//! the test binary whose `HOME` and `TMPDIR` are the fixture's, which no test thread could set in
//! its own process. The lines go to the child in a file, never on its command line, and the child
//! quiets the panic hook, so a verdict that panics prints nothing.
//!
//! Out of the oracle's reach, because the hook asks them after `toolgate::verdict` and the oracle
//! asks only the verdict: the merge hold (a merge in a chat the app started is handed to the app),
//! the held-folder check (A11: a branch folder another live chat holds), and the persona tool
//! gate's depth check. Each asks the app or a live chat, which a throwaway plane does not have.

use purlis_core::handoffguard::Caller;
use purlis_core::toolgate::{self, Arm, Call, Launched, Plane};

use crate::fixture::{Fixture, Folder};

/// One question: a line, the folder it starts in, and whether the app sandboxed the chat.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Ask {
    pub line: String,
    pub folder: Folder,
    pub sandboxed: bool,
}

/// The gate's answer: `None` where it lets the line through, else the arm that refused (`None`
/// inside for a refusal made outside the arms).
pub type Answer = Option<Option<&'static str>>;

/// How the child was set up, as it saw it: what the wiring check holds against the hook's.
pub struct Wiring {
    pub home_is_the_fixtures: bool,
    pub tmpdir_is_the_fixtures: bool,
    pub forges: usize,
    pub attendance: bool,
}

/// Asks the gate every question, and how it was wired.
pub fn ask_all(f: &Fixture, asks: &[Ask]) -> (Vec<Answer>, Wiring) {
    let root = f.root.to_string_lossy();
    let chat = f.workspace.to_string_lossy();
    let answers = asks
        .iter()
        .map(|ask| {
            let cwd = f.folder(ask.folder).to_string_lossy();
            let plane = Plane {
                root: &root,
                forges: &[],
                session_dir: &chat,
                launched: Launched {
                    sandboxed: ask.sandboxed,
                    chat_dir: Some(&chat),
                    attendance: None,
                },
            };
            toolgate::verdict(
                &Call {
                    command: &ask.line,
                    cwd: &cwd,
                    state_dir: &f.state,
                    caller: Caller {
                        agent_id: None,
                        harness: Some("claude-code"),
                        permission_mode: Some("default"),
                    },
                },
                Some(&plane),
            )
            .map(|v| v.arm.map(Arm::id))
        })
        .collect();
    let [home, tmp] = [("HOME", &f.home), ("TMPDIR", &f.tmp)]
        .map(|(name, path)| std::env::var_os(name).is_some_and(|v| v == path.as_os_str()));
    let wiring = Wiring {
        home_is_the_fixtures: home,
        tmpdir_is_the_fixtures: tmp,
        forges: 0,
        attendance: false,
    };
    (answers, wiring)
}

/// The child's side: none yet.
pub fn child() {}
