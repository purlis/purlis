// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A permission hook on the hook channel (HP-6): one line that asks, held open until the
//! operator answers in the window, and one line back naming the option they chose.
//!
//! **The only line on this socket that waits.** Every other hook writes and goes; this one is
//! the harness's own permission prompt, and the harness waits on it anyway. The host holds it
//! at most until the ask's deadline, which sits below the hook's timeout
//! ([`crate::harness::hooked::HOOK_TIMEOUT`]), and answers `{"chosen":null}` then, so the
//! harness's prompt decides in the pane. A hook that goes away first, because the operator
//! answered in the pane and the harness stopped it, withdraws its ask.
//!
//! **Who answers, on each end.** The host side reads an ask from a chat's hook and never an
//! answer: what the host writes back is the option the operator chose in the window
//! ([`crate::harness::asks`]). The hook side believes that reply only from the host itself:
//! before it writes anything, [`ask_permission`] checks that the process listening is this
//! user's and one of the hook's own ancestors ([`purlis_same_user::admit_host`]), so a process
//! a chat started that bound the socket's path is told nothing and never heard.

use std::io;
use std::sync::mpsc;
use std::time::Duration;

use crate::harness::hooked::Source;
use crate::harness::model::Choice;

/// A permission hook's ask, as the hook hands it to the host: the chat it ran in, its harness,
/// the harness's payload as it came, and how long the hook had run when it wrote it. The host
/// reads the ask from the payload itself ([`crate::harness::hooked::ask`]), with its own hook
/// timeout, so nothing the chat says sets its options or lengthens its deadline: the hook's
/// age can only shorten it (#1063).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PermissionAsked {
    /// The app's number for the chat the hook ran in, from [`super::CHAT_ENV`].
    pub chat: u32,
    /// The harness whose permission hook this is, as the chat's environment names it. The host
    /// holds the ask only where this is the harness it started the chat as (#1703).
    pub permission_request: Source,
    /// The hook's payload, as the harness wrote it on stdin.
    pub payload: serde_json::Value,
    /// How long the hook had run, in milliseconds, when it wrote this line (#1063): the
    /// harness's timeout counts from the hook's start, so the ask's deadline does too. None
    /// from a hook older than the field, whose ask's deadline is counted from its raise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ran_for_ms: Option<u64>,
    /// The harness run the hook ran under (Q266), judged against the run the chat adopted
    /// before a give-up may say the chat waits in its terminal: a harness nested in the chat
    /// holds its token, and its prompt is none of the chat's. A line without one is no one's,
    /// and is written without it.
    #[serde(default, skip_serializing_if = "super::Speaker::is_no_one")]
    pub speaker: super::Speaker,
}

impl PermissionAsked {
    /// **What it asks to use, as a person reads it** (SK-55): `the skill deploy`, or `the tool
    /// Write`. `None` where its payload names neither in plain words: this reaches a record.
    pub fn asks_for(&self) -> Option<String> {
        let plain = |word: &&str| {
            !word.is_empty()
                && word.len() <= 64
                && word
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.:".contains(&b))
        };
        let tool = self
            .payload
            .get("tool_name")
            .and_then(serde_json::Value::as_str)
            .filter(plain)?;
        let skill = (tool == "Skill")
            .then(|| self.payload.pointer("/tool_input/skill"))
            .flatten()
            .and_then(serde_json::Value::as_str)
            .filter(plain);
        Some(match skill {
            Some(skill) => format!("the skill {skill}"),
            None => format!("the tool {tool}"),
        })
    }

    /// How long the hook had run when it wrote this line: none said is none run.
    pub fn ran_for(&self) -> Duration {
        Duration::from_millis(self.ran_for_ms.unwrap_or_default())
    }

    /// This line, from a hook `more` older than it said.
    fn aged_by(&self, more: Duration) -> Self {
        let more = u64::try_from(more.as_millis()).unwrap_or(u64::MAX);
        Self {
            ran_for_ms: Some(self.ran_for_ms.unwrap_or_default().saturating_add(more)),
            ..self.clone()
        }
    }
}

/// What the host writes back: the option chosen, or none, and then the harness decides.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Chosen {
    pub chosen: Option<String>,
}

/// How a held ask ended without an answer, which the host is told so it stops holding it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Left {
    /// The hook went away: the harness answered in its pane, or stopped.
    Closed,
    /// The deadline passed. The hook is told no option, and the harness's prompt decides.
    TimedOut,
    /// The host the hook's line came from was lost to the host that relays it (#3800): the link
    /// to a pool's runner went down, and the runner let go of the hook, so nothing waits for an
    /// answer.
    Lost,
}

/// An ask the host holds: where its answer arrives (the option chosen), how long it may wait,
/// and what to tell the host when it ends unanswered. Told only once, and never after an answer.
pub struct Waiting {
    pub answered: mpsc::Receiver<Choice>,
    pub until: Duration,
    pub left: Box<dyn FnOnce(Left) + Send + 'static>,
}

/// What hears a [`PermissionAsked`]: the ask held, or `None` when the host will not hold it (too
/// many, too big, a chat it does not know), and then the hook is told no option at once.
pub type Permitting = Box<dyn Fn(PermissionAsked) -> Option<Waiting> + Send + Sync + 'static>;

/// **A permission hook's ask the host would not hold** (R-204, #6426): the chat it ran in, the
/// harness run that asked and who in it, and why ([`crate::harness::hooked::NotRaised`]). The
/// hook is told no option at once, so its harness's own prompt asks in the pane, where the chat
/// now waits if that run is the one it adopted (Q266).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GaveUp {
    pub chat: u32,
    pub speaker: super::Speaker,
    pub asker: crate::harness::hooked::Asker,
    pub why: crate::harness::hooked::NotRaised,
}

/// What is told each [`GaveUp`]: the app tells the chat's board, which lists the chat as waiting
/// in its terminal.
pub type GivingUp = std::sync::Arc<dyn Fn(GaveUp) + Send + Sync + 'static>;

/// The hearer that holds each [`PermissionAsked`] in `hooks`, under the chat's number, until it
/// is answered there, its hook goes away, or its deadline passes. `changed` is told each time
/// the asks held there change: raised, withdrawn or timed out. An ask `hooks` will not raise,
/// or one with no deadline, is told no option at once, and its harness's prompt decides.
pub fn held_in(
    hooks: std::sync::Arc<crate::harness::hooked::HookAsks>,
    changed: std::sync::Arc<dyn Fn() + Send + Sync + 'static>,
) -> Permitting {
    held_told_or_given_up(
        hooks,
        changed,
        std::sync::Arc::new(|_: &crate::harness::asks::Raised| {}),
        std::sync::Arc::new(|_| {}),
    )
}

/// [`held_in`], with each ask it will not hold told to `gave_up` and nothing told of the asks
/// it holds: the tests' way in to give-ups ([`held_told_or_given_up`]).
pub fn held_or_given_up(
    hooks: std::sync::Arc<crate::harness::hooked::HookAsks>,
    changed: std::sync::Arc<dyn Fn() + Send + Sync + 'static>,
    gave_up: GivingUp,
) -> Permitting {
    held_told_or_given_up(
        hooks,
        changed,
        std::sync::Arc::new(|_: &crate::harness::asks::Raised| {}),
        gave_up,
    )
}

/// What [`held_told_or_given_up`] tells of each ask it holds.
pub type Raising = std::sync::Arc<dyn Fn(&crate::harness::asks::Raised) + Send + Sync + 'static>;

/// [`held_in`], telling `raised` of each ask it holds **before anything else is told of it**,
/// so what a host writes of it as raised (R-229) comes before any answer to it can; and telling
/// `gave_up` of each ask it will not hold (R-204): its harness's own prompt then waits in the
/// pane, which is what the person is told. Only the hook's line says so, never what the
/// terminal shows (ADR 0076).
pub fn held_told_or_given_up(
    hooks: std::sync::Arc<crate::harness::hooked::HookAsks>,
    changed: std::sync::Arc<dyn Fn() + Send + Sync + 'static>,
    raised: Raising,
    gave_up: GivingUp,
) -> Permitting {
    Box::new(move |asked: PermissionAsked| {
        let given_up = |why: crate::harness::hooked::NotRaised| {
            tracing::warn!(
                "purlis: chat {}'s permission ask was left to its pane: {why}",
                asked.chat
            );
            gave_up(GaveUp {
                chat: asked.chat,
                speaker: asked.speaker.clone(),
                asker: crate::harness::hooked::Asker::of(&asked.payload),
                why,
            });
        };
        let held = match hooks.raise_after(
            &asked.chat.to_string(),
            asked.permission_request,
            &asked.payload,
            asked.ran_for(),
            std::time::Instant::now(),
        ) {
            Ok(held) => held,
            Err(why) => {
                given_up(why);
                return None;
            }
        };
        let id = held.raised.id.clone();
        // A hook's ask always has a deadline; one without would hold a hook past the harness's
        // patience, so it is let go at once, and its prompt asks in the pane as a late one's does.
        // `raise_after` already refuses an ask with none (`NotRaised::TooLate`), so this does not
        // run today. It stays, rather than an `expect`, so that a change there can never hold a
        // hook with no deadline nor panic the hook channel's hearer.
        let Some(until) = held.raised.ask.deadline.duration() else {
            hooks.withdraw(&id);
            given_up(crate::harness::hooked::NotRaised::TooLate);
            return None;
        };
        raised(&held.raised);
        changed();
        let (hooks, changed) = (
            std::sync::Arc::clone(&hooks),
            std::sync::Arc::clone(&changed),
        );
        Some(Waiting {
            answered: held.answered,
            until,
            left: Box::new(move |left| {
                match left {
                    Left::Closed => {
                        hooks.withdraw(&id);
                    }
                    Left::Lost => {
                        hooks.withdraw_as(&id, crate::harness::asks::Refused::LinkDown);
                    }
                    // Expired as every ask past its deadline is, one this clock does not yet
                    // see as late all the same, since its hook was told no option: each stays
                    // answerable, and its answer waits for the chat's same request (#6007).
                    Left::TimedOut => hooks.lapse(&id, std::time::Instant::now()),
                }
                changed();
            }),
        })
    })
}

/// How often a held connection is looked at for its hook having gone.
#[cfg(unix)]
const LOOKED_AT_EVERY: Duration = Duration::from_millis(100);

/// The most a host's reply may be: an option's id.
#[cfg(unix)]
const A_REPLY_IS_AT_MOST: u64 = 4096;

/// Hands `asked` to the host at `path` and waits at most `within` for the option chosen.
/// `Ok(None)` when the host chose none; an error when it could not be reached or did not
/// reply in time. Either way the hook prints nothing and the harness's prompt decides.
#[cfg(unix)]
pub fn ask_permission(
    path: &std::path::Path,
    token: Option<&super::ChatToken>,
    asked: &PermissionAsked,
    within: Duration,
) -> io::Result<Option<String>> {
    let began = std::time::Instant::now();
    let socket = std::os::unix::net::UnixStream::connect(path)?;
    // **The host is checked before a byte is written** (D-88n, FD-6's mutual check turned
    // round): the process listening must be this user's, one this hook was started under, and
    // hold the socket at the path now, so a pid a dead listener left behind admits nothing.
    // A process beside or below the hook (anything a chat runs) that bound the socket's path
    // is never the host, so it is told nothing, not the payload and not the chat's token, and
    // whatever it would answer is never read. No secret could do this: the hook's environment
    // and arguments are the chat's to read.
    purlis_same_user::admit_host(&socket, path, crate::forklock::output).map_err(|why| {
        io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("the hook channel's listener is not the host that started this chat: {why}"),
        )
    })?;
    // The check's own time counts against the hook's timeout too (#1063).
    let spent = began.elapsed();
    exchange(
        socket,
        token,
        &asked.aged_by(spent),
        within.saturating_sub(spent),
    )
}

/// [`ask_permission`]'s exchange, on a connection to a host the caller has ALREADY admitted.
///
/// **Only for a test playing a hook in the host's own process**, which no ancestry check could
/// admit, so it is built only for tests (`test-support`). A hook always goes through
/// [`ask_permission`], whose check is the whole of what makes its reply believable.
#[cfg(all(unix, any(test, feature = "test-support")))]
pub fn ask_permission_of_an_admitted_host(
    socket: std::os::unix::net::UnixStream,
    token: Option<&super::ChatToken>,
    asked: &PermissionAsked,
    within: Duration,
) -> io::Result<Option<String>> {
    exchange(socket, token, asked, within)
}

/// One ask written and its reply read, on a connection whose host is already admitted.
#[cfg(unix)]
fn exchange(
    socket: std::os::unix::net::UnixStream,
    token: Option<&super::ChatToken>,
    asked: &PermissionAsked,
    within: Duration,
) -> io::Result<Option<String>> {
    use std::io::{BufRead, Read, Write};

    if within.is_zero() {
        return Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "the hook has no time left to wait for an answer",
        ));
    }
    let line = super::line_with(token, asked)?;
    socket.set_write_timeout(Some(within))?;
    socket.set_read_timeout(Some(within))?;
    (&socket).write_all(&line)?;
    let mut said = String::new();
    std::io::BufReader::new(&socket)
        .take(A_REPLY_IS_AT_MOST)
        .read_line(&mut said)?;
    let chosen: Chosen = serde_json::from_str(&said).map_err(io::Error::other)?;
    Ok(chosen.chosen)
}

/// Where there is no unix socket there is no host to ask, and the harness's prompt decides.
#[cfg(not(unix))]
pub fn ask_permission(
    _path: &std::path::Path,
    _token: Option<&super::ChatToken>,
    _asked: &PermissionAsked,
    _within: Duration,
) -> io::Result<Option<String>> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "the hook channel is a unix socket",
    ))
}

/// Holds one connection's ask until it is answered, its hook goes away, or its deadline passes,
/// and writes the hook what was chosen.
#[cfg(unix)]
pub(super) fn hold(
    reader: &mut std::io::BufReader<super::Deadlined>,
    writer: &mut std::os::unix::net::UnixStream,
    waiting: Option<Waiting>,
) {
    use std::io::{BufRead, Write};

    let reply = |writer: &mut std::os::unix::net::UnixStream, chosen: Option<String>| {
        if let Ok(mut said) = serde_json::to_vec(&Chosen { chosen }) {
            said.push(b'\n');
            let _ = writer.write_all(&said);
        }
    };
    let Some(waiting) = waiting else {
        reply(writer, None);
        return;
    };
    let began = std::time::Instant::now();
    let _ = reader
        .get_ref()
        .socket()
        .set_read_timeout(Some(LOOKED_AT_EVERY));
    let ended = loop {
        match waiting.answered.recv_timeout(LOOKED_AT_EVERY) {
            Ok(chosen) => {
                reply(writer, Some(chosen.id));
                return;
            }
            // The host let go of it: nothing will answer.
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                reply(writer, None);
                return;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        if began.elapsed() >= waiting.until {
            break Left::TimedOut;
        }
        // A hook writes one line and then only waits, so anything readable now is its end.
        match reader.fill_buf() {
            Err(err)
                if matches!(
                    err.kind(),
                    io::ErrorKind::WouldBlock
                        | io::ErrorKind::TimedOut
                        | io::ErrorKind::Interrupted
                ) => {}
            _ => break Left::Closed,
        }
    };
    (waiting.left)(ended);
    // An answer that applied before the host stopped holding the ask is still the answer.
    reply(
        writer,
        waiting.answered.try_recv().ok().map(|chosen| chosen.id),
    );
}

#[cfg(all(test, unix))]
mod tests {
    use super::super::{Hearing, Listener};
    use super::*;
    use crate::harness::asks::{Admitted, Answerer, Asks};
    use crate::harness::hooked::HookAsks;
    use std::sync::Arc;
    use std::time::Instant;

    fn asked(chat: u32) -> PermissionAsked {
        PermissionAsked {
            chat,
            permission_request: Source::ClaudeCode,
            payload: serde_json::json!({"tool_name": "Bash",
                "tool_input": {"command": "npm test"}}),
            ran_for_ms: None,
            speaker: Default::default(),
        }
    }

    /// A host whose permission hearer holds each ask in `hooks`, its deadline cut to `until`.
    fn hearing(hooks: Arc<HookAsks>, until: Duration) -> Hearing {
        let held = held_in(hooks, Arc::new(|| {}));
        Hearing {
            serve: crate::hookwire::serve::refusing(),
            build_slot: crate::buildslots::unpooled(),
            secret_exec: Box::new(|_, _, writer| crate::secrets::brokered::not_answered(writer)),
            each: Box::new(|_| Ok(())),
            answer: Box::new(|_, _| super::super::Answer::No { why: String::new() }),
            noticed: Box::new(|_| {}),
            saved: Box::new(|_| {}),
            refused: Box::new(|_| Ok(())),
            tool: Box::new(|_| Ok(())),
            blocked: Box::new(|_| {}),
            doing: Box::new(|_| {}),
            output: Box::new(|_| {}),
            touching: Box::new(|_| {}),
            permission: Box::new(move |asked| {
                held(asked).map(|waiting| Waiting {
                    until: waiting.until.min(until),
                    ..waiting
                })
            }),
            reason: Box::new(|_| {}),
        }
    }

    fn pending_soon(hooks: &HookAsks, n: usize) -> Vec<crate::harness::asks::Raised> {
        let began = Instant::now();
        loop {
            let pending = hooks.pending(Instant::now());
            if pending.len() == n || began.elapsed() > Duration::from_secs(5) {
                return pending;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn a_hook_s_age_counts_against_its_ask_s_deadline() {
        // #1063: a hook that had run 50 s of its 60 is held 8 s, not 58.
        let hooks = Arc::new(HookAsks::new(Arc::new(Asks::new())));
        let held = held_in(Arc::clone(&hooks), Arc::new(|| {}));

        let waiting = held(PermissionAsked {
            ran_for_ms: Some(50_000),
            ..asked(3)
        })
        .expect("held");

        assert_eq!(waiting.until, Duration::from_secs(8));
        assert_eq!(hooks.pending(Instant::now()).len(), 1);
    }

    #[test]
    fn a_hook_too_old_for_an_answer_to_reach_it_is_told_no_option_at_once() {
        let hooks = Arc::new(HookAsks::new(Arc::new(Asks::new())));
        let held = held_in(Arc::clone(&hooks), Arc::new(|| {}));

        let waiting = held(PermissionAsked {
            ran_for_ms: Some(59_000),
            ..asked(3)
        });

        assert!(waiting.is_none());
        assert!(hooks.pending(Instant::now()).is_empty());
    }

    #[test]
    fn a_hook_line_without_its_age_still_reads_and_one_with_it_says_it() {
        let older = serde_json::json!({"chat": 3, "permission_request": "claude_code",
            "payload": {"tool_name": "Bash"}});
        let read: PermissionAsked = serde_json::from_value(older.clone()).expect("reads");
        assert_eq!(read.ran_for(), Duration::ZERO);
        assert_eq!(serde_json::to_value(&read).expect("writes"), older);

        let aged = read.aged_by(Duration::from_millis(1_500));
        assert_eq!(aged.ran_for_ms, Some(1_500));
        assert_eq!(
            aged.aged_by(Duration::from_millis(500)).ran_for(),
            Duration::from_secs(2)
        );
    }

    #[test]
    fn the_window_s_answer_goes_back_on_the_hook_that_asked() {
        let dir = tempfile::tempdir().expect("a directory");
        let path = dir.path().join("hooks.sock");
        let listener = Listener::bind(dir.path(), &path).expect("a socket");
        let token = listener.tokens().issue_to_this_process(3).expect("a token");
        let hooks = Arc::new(HookAsks::new(Arc::new(Asks::new())));
        let _reading = listener.hear(hearing(Arc::clone(&hooks), Duration::from_secs(30)));

        let hook = {
            let path = path.clone();
            std::thread::spawn(move || {
                ask_permission_of_an_admitted_host(
                    std::os::unix::net::UnixStream::connect(&path).expect("connects"),
                    Some(&token),
                    &asked(3),
                    Duration::from_secs(30),
                )
            })
        };
        let pending = pending_soon(&hooks, 1);
        let window = Answerer::admitted(Admitted::LocalUi).expect("the window");
        hooks
            .answer("3", &pending[0].id, "allow", window, Instant::now())
            .expect("applies");

        assert_eq!(
            hook.join().expect("the hook").expect("a reply"),
            Some("allow".to_owned())
        );
    }

    #[test]
    fn a_hook_that_goes_away_withdraws_its_ask() {
        use std::io::Write;

        let dir = tempfile::tempdir().expect("a directory");
        let path = dir.path().join("hooks.sock");
        let listener = Listener::bind(dir.path(), &path).expect("a socket");
        let token = listener.tokens().issue_to_this_process(3).expect("a token");
        let hooks = Arc::new(HookAsks::new(Arc::new(Asks::new())));
        let _reading = listener.hear(hearing(Arc::clone(&hooks), Duration::from_secs(30)));

        let mut socket = std::os::unix::net::UnixStream::connect(&path).expect("connects");
        socket
            .write_all(&super::super::line_with(Some(&token), &asked(3)).expect("a line"))
            .expect("written");
        assert_eq!(pending_soon(&hooks, 1).len(), 1);
        drop(socket);

        assert!(pending_soon(&hooks, 0).is_empty(), "withdrawn");
    }

    #[test]
    fn past_its_deadline_the_hook_is_told_no_option_and_the_harness_decides() {
        let dir = tempfile::tempdir().expect("a directory");
        let path = dir.path().join("hooks.sock");
        let listener = Listener::bind(dir.path(), &path).expect("a socket");
        let token = listener.tokens().issue_to_this_process(3).expect("a token");
        let hooks = Arc::new(HookAsks::new(Arc::new(Asks::new())));
        let _reading = listener.hear(hearing(Arc::clone(&hooks), Duration::from_millis(300)));

        let chosen = ask_permission_of_an_admitted_host(
            std::os::unix::net::UnixStream::connect(&path).expect("connects"),
            Some(&token),
            &asked(3),
            Duration::from_secs(10),
        );

        assert_eq!(chosen.expect("a reply"), None);
        assert!(hooks.pending(Instant::now()).is_empty());
    }

    #[test]
    fn a_line_without_its_chat_s_token_raises_nothing() {
        let dir = tempfile::tempdir().expect("a directory");
        let path = dir.path().join("hooks.sock");
        let listener = Listener::bind(dir.path(), &path).expect("a socket");
        let _token = listener.tokens().issue_to_this_process(3).expect("a token");
        let hooks = Arc::new(HookAsks::new(Arc::new(Asks::new())));
        let _reading = listener.hear(hearing(Arc::clone(&hooks), Duration::from_secs(30)));

        let chosen = ask_permission_of_an_admitted_host(
            std::os::unix::net::UnixStream::connect(&path).expect("connects"),
            None,
            &asked(3),
            Duration::from_secs(5),
        );

        // Refused unread, and told so (#1333): a hook reads the refusal as no option chosen,
        // and the harness decides, as it did when the connection closed without a word.
        assert_eq!(chosen.ok(), Some(None), "read as an ask");
        assert!(hooks.pending(Instant::now()).is_empty());
    }

    #[test]
    fn a_host_that_will_not_hold_the_ask_says_no_option_at_once() {
        let dir = tempfile::tempdir().expect("a directory");
        let path = dir.path().join("hooks.sock");
        let listener = Listener::bind(dir.path(), &path).expect("a socket");
        let token = listener.tokens().issue_to_this_process(3).expect("a token");
        let _reading = listener.each(Box::new(|_| {}));

        let chosen = ask_permission_of_an_admitted_host(
            std::os::unix::net::UnixStream::connect(&path).expect("connects"),
            Some(&token),
            &asked(3),
            Duration::from_secs(5),
        );

        assert_eq!(chosen.expect("a reply"), None);
    }
}

#[cfg(test)]
mod gave_up_tests;
