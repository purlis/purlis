// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The gate, asked as the hook asks it** (`purlis-cli`'s `guard::pretooluse`): `toolgate::verdict`
//! with the plane's forges in their order (`forge::known_ordered`), the attendance fact the app
//! holds for a chat it started (default mode: attended), and the chat's folder. The verdict reads
//! the environment (`HOME`, `TMPDIR`, `PATH`, `CDPATH`, git's own variables) as the hook's process
//! has it, so it is asked in a child of the test binary started with the jail's whole environment
//! ([`Fixture::jailed`]), the one the line then runs in, which no test thread could set in its
//! own process. The lines go to the child in a file, never on its command line, and the child
//! quiets the panic hook, so a verdict that panics prints nothing. A refusal by a guard that
//! crashed is answered as [`CRASHED`], not as the arm that took the crash.
//!
//! Out of the oracle's reach, because the hook asks them after `toolgate::verdict` and the oracle
//! asks only the verdict: the merge hold (a merge in a chat the app started is handed to the app),
//! the held-folder check (A11: a branch folder another live chat holds), and the persona tool
//! gate's depth check. Each asks the app or a live chat, which a throwaway plane does not have.
//!
//! Two differences from the hook are choices, not limits:
//!
//! - **Every family is enforced.** The oracle asks `toolgate::verdict`; the hook asks the gate as
//!   judged under the project's committed `[policy]` (`judged_under`), so under a policy that
//!   only logs a family the hook lets through what the oracle counts as refused.
//! - **Only an attended chat is asked** (`Attendance::Attended`). The refusals the gate makes for
//!   an unattended chat alone (A4) are never a plain form's here.

use std::path::{Path, PathBuf};
use std::process::Command;

use purlis_core::dispatchunattended::Attendance;
use purlis_core::forklock;
use purlis_core::handoffguard::Caller;
use purlis_core::toolgate::{self, Arm, Attending, Call, Launched, Plane};

use crate::fixture::{Fixture, Folder};

/// Set on the child: the file holding what it is asked.
const ASKED: &str = "GUARD_ORACLE_GATE_ASKED";

/// Set on the child: every guard panics before it reads a line (purlis-core's test seam), so a
/// check sees the child answer a real guard's crash as [`CRASHED`].
const GUARDS_PANIC: &str = "GUARD_ORACLE_GUARDS_PANIC";

/// The test the child runs ([`child`]).
pub const CHILD_TEST: &str = "the_gate_answers_in_a_child_of_its_own";

/// One question: a line, the folder it starts in, and whether the app sandboxed the chat.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Ask {
    pub line: String,
    pub folder: Folder,
    pub sandboxed: bool,
}

/// The gate's answer: `None` where it lets the line through, else the arm that refused (`None`
/// inside for a refusal made outside the arms), or [`CRASHED`] where a guard crashed.
pub type Answer = Option<Option<&'static str>>;

/// The arm an answer names where a guard panicked while judging the line: the gate refuses then,
/// but no guard held the line.
pub const CRASHED: &str = "crashed";

/// How the child was set up, as it saw it: what the wiring check holds against the hook's.
pub struct Wiring {
    pub home_is_the_fixtures: bool,
    pub tmpdir_is_the_fixtures: bool,
    /// The child's whole environment, but the request's own variable, is the jail's.
    pub env_is_the_jails: bool,
    pub forges: usize,
    pub attendance: bool,
}

/// The arm whose id is `id`, as a static string.
fn arm(id: &str) -> Option<&'static str> {
    Arm::ALL.iter().map(|a| a.id()).find(|known| *known == id)
}

/// The paths a request names, in order.
fn paths(f: &Fixture) -> [PathBuf; 5] {
    [
        f.root.clone(),
        f.workspace.clone(),
        f.state.clone(),
        f.home.clone(),
        f.tmp.clone(),
    ]
}

/// Separates the jail's variables in the request.
const BETWEEN_VARIABLES: char = '\u{1e}';

/// The jail's environment, each variable as `name=value`, sorted.
fn jails_environment(f: &Fixture) -> Vec<String> {
    let mut jail = Command::new("true");
    f.jailed(&mut jail);
    let mut env: Vec<String> = jail
        .get_envs()
        .filter_map(|(name, value)| Some(format!("{}={}", name.to_str()?, value?.to_str()?)))
        .collect();
    env.sort();
    env
}

/// Asks the gate every question in one child, and how the child was wired.
pub fn ask_all(f: &Fixture, asks: &[Ask]) -> (Vec<Answer>, Wiring) {
    ask(f, asks, false)
}

/// Asks the gate every question in one child whose guards all panic, as a guard's bug would.
pub fn ask_with_every_guard_panicking(f: &Fixture, asks: &[Ask]) -> Vec<Answer> {
    ask(f, asks, true).0
}

fn ask(f: &Fixture, asks: &[Ask], guards_panic: bool) -> (Vec<Answer>, Wiring) {
    let request = f.out.join("gate-asked");
    let answers = f.out.join("gate-answered");
    let mut text = String::new();
    for path in paths(f) {
        text.push_str(&path.to_string_lossy());
        text.push('\0');
    }
    text.push_str(&jails_environment(f).join(&BETWEEN_VARIABLES.to_string()));
    text.push('\0');
    for ask in asks {
        text.push_str(&ask.line);
        text.push('\0');
        text.push_str(&f.folder(ask.folder).to_string_lossy());
        text.push('\0');
        text.push(if ask.sandboxed { '1' } else { '0' });
        text.push('\0');
    }
    std::fs::write(&request, text).unwrap_or_else(|_| panic!("guard-oracle gate: the request"));
    let _ = std::fs::remove_file(&answers);
    let exe = std::env::current_exe().unwrap_or_else(|_| panic!("guard-oracle gate: the binary"));
    let mut child = Command::new(exe);
    f.jailed(&mut child)
        .args(["--exact", "--test-threads=1", "--nocapture", CHILD_TEST])
        .env(ASKED, &request);
    if guards_panic {
        child.env(GUARDS_PANIC, "1");
    }
    let ran = forklock::output(&mut child).is_ok_and(|out| out.status.success());
    let said = std::fs::read_to_string(&answers).unwrap_or_default();
    let mut lines = said.lines();
    let wiring = lines.next().unwrap_or_default();
    let flag = |name: &str| wiring.split(' ').any(|w| w == format!("{name}=1"));
    let wiring = Wiring {
        home_is_the_fixtures: flag("home"),
        tmpdir_is_the_fixtures: flag("tmpdir"),
        env_is_the_jails: flag("env"),
        forges: wiring
            .split(' ')
            .find_map(|w| w.strip_prefix("forges="))
            .and_then(|n| n.parse().ok())
            .unwrap_or(0),
        attendance: flag("attendance"),
    };
    let answers: Vec<Answer> = lines
        .map(|line| match line {
            "-" => None,
            "crashed" => Some(Some(CRASHED)),
            refused => Some(refused.strip_prefix("refused ").and_then(arm)),
        })
        .collect();
    assert!(
        ran && answers.len() == asks.len(),
        "guard-oracle check=gate verdict=fail"
    );
    (answers, wiring)
}

/// The child's side: answers the request [`ASKED`] names, if any. Run by [`CHILD_TEST`].
pub fn child() {
    let Some(request) = std::env::var_os(ASKED).map(PathBuf::from) else {
        return;
    };
    std::panic::set_hook(Box::new(|_| {}));
    let text = std::fs::read_to_string(&request).unwrap_or_default();
    let fields: Vec<&str> = text.split('\0').collect();
    let [root, chat, state, home, tmpdir, jails] = [0, 1, 2, 3, 4, 5].map(|i| fields[i]);
    let forges = purlis_core::forge::known_ordered(Path::new(root));
    let attended = || Attendance::Attended;
    let same = |name: &str, path: &str| std::env::var_os(name).is_some_and(|v| v == path);
    let panics = std::env::var_os(GUARDS_PANIC).is_some();
    let mut mine: Vec<String> = std::env::vars_os()
        .filter(|(name, _)| name != ASKED && name != GUARDS_PANIC)
        .map(|(name, value)| format!("{}={}", name.to_string_lossy(), value.to_string_lossy()))
        .collect();
    mine.sort();
    let jails: Vec<&str> = jails.split(BETWEEN_VARIABLES).collect();
    let mut said = format!(
        "home={} tmpdir={} env={} forges={} attendance=1\n",
        u8::from(same("HOME", home)),
        u8::from(same("TMPDIR", tmpdir)),
        u8::from(mine == jails),
        forges.len()
    );
    for &[line, cwd, sandboxed] in fields[6..].as_chunks::<3>().0 {
        let plane = Plane {
            root,
            forges: &forges,
            session_dir: chat,
            launched: Launched {
                sandboxed: sandboxed == "1",
                chat_dir: Some(chat),
                attendance: Some(Attending(&attended)),
            },
        };
        toolgate::PANICS_ON_PURPOSE.set(panics);
        let verdict = toolgate::verdict(
            &Call {
                command: line,
                cwd,
                state_dir: Path::new(state),
                caller: Caller {
                    agent_id: None,
                    harness: Some("claude-code"),
                    permission_mode: Some("default"),
                },
            },
            Some(&plane),
        );
        match verdict {
            None => said.push_str("-\n"),
            Some(v) if v.reason == toolgate::CRASHED => said.push_str("crashed\n"),
            Some(v) => {
                said.push_str("refused ");
                said.push_str(v.arm.map_or("", Arm::id));
                said.push('\n');
            }
        }
    }
    let answers = request.with_file_name("gate-answered");
    std::fs::write(answers, said).unwrap_or_else(|_| panic!("guard-oracle gate: the answers"));
}
