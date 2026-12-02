// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Silence, not heartbeats** (#1981, D-6): purlis watches each task's last activity, and after
//! a quiet stretch says so to the chat that asked and on the task's tab. The chat that asked
//! never polls, and nothing here ends a task.
//!
//! # What counts as activity
//!
//! **What the task's harness tells purlis's hooks**: a turn beginning or ending, a tool starting
//! or coming back, a notification, the last message a turn ended on. Never the bytes its
//! terminal draws: a harness redraws a spinner for as long as it runs, whether or not anything
//! happens, so a pane that prints is no sign of work.
//!
//! # When a note is made
//!
//! While the task's turn is running ([`At::Running`]), or its turn ended waiting on nothing but
//! commands of its own left running in the background ([`At::OnItsCommands`], #8623). Any other
//! task whose turn has ended is the report rule's
//! (`crate::dispatched::Ledger::turn_ended_owing`), and one showing the person a prompt is the
//! person's.
//!
//! - **One command for a long time**: a shell command began and has not come back for the
//!   one-command limit (`one-command-note-minutes`, 30 by default). The note names its program
//!   where the hook named one from purlis's fixed list (`crate::doing::PROGRAMS`), so a chat
//!   cannot plant words in it. While a command is in flight, only this limit applies: a command
//!   that runs long is quiet by nature.
//! - **Quiet**: nothing heard for the quiet limit (`quiet-note-minutes`, 15 by default).
//! - **No output** (#8623): its turn ended waiting on a background command of its own, and for
//!   [`NO_OUTPUT_AFTER`] nothing was heard from it and no such command wrote output
//!   ([`Watch::output_moved`]): to the file its harness keeps, or to a file of the chat's own its
//!   command line sends its output to (`crate::ownwork::last::shell_wrote_at`). Its harness wakes
//!   it when the command ends, and names no hook for that end, so purlis cannot see it: a command
//!   that ended without waking the chat, or died, leaves the chat waiting for good. The note says
//!   what purlis knows, no output, so that the chat that asked can wake it; the person's Notice
//!   says it in plain words ([`Note::in_window`]). A file's time of change is read, never what it
//!   holds.
//!
//! **One note a quiet stretch.** Any activity starts a new stretch; a stretch that goes on is
//! not noted again. Plain Rust with no clock of its own: the app passes the time.

use std::collections::HashMap;
use std::time::{Duration, Instant};

/// **How long a task waiting on background commands of its own may go with nothing heard and
/// no output before it is noted** (#8623): twenty minutes. A healthy build can write nothing
/// purlis sees for a quarter of an hour, where its output goes to a file purlis does not read the
/// time of; a chat left waiting for good costs an hour or more of nobody's attention.
pub const NO_OUTPUT_AFTER: Duration = Duration::from_secs(20 * 60);

/// **Where a task's turn is**, as a look reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum At {
    /// Its turn is running, and shows the person no prompt.
    Running,
    /// **Its turn ended waiting on commands of its own left running in the background, and on
    /// nothing else** (#8623): no helper, workflow or monitor, which each end by themselves or
    /// are heard working, and no wake-up, which is due at a time of its own.
    OnItsCommands,
    /// Anything else: not looked at.
    Other,
}

/// A note on a task gone quiet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Note {
    /// Nothing heard from it for `minutes`.
    Quiet { minutes: u64 },
    /// **Its turn ended waiting on a background command of its own, and for `minutes` nothing
    /// was heard from it and no such command wrote output** (#8623), to its harness's file or to
    /// a file of the chat's own its command line sends it to.
    NoOutput { minutes: u64 },
    /// One command has run for `minutes`, `program` where the hook named one.
    OneCommand {
        minutes: u64,
        program: Option<String>,
    },
}

impl Note {
    /// The note in purlis's words, about task `name` (chat `chat`).
    pub fn said(&self, name: &str, chat: u32) -> String {
        let name = crate::personas::one_line(name);
        match self {
            Self::Quiet { minutes } => format!(
                "task '{name}' (chat {chat}) has shown no activity for {}",
                minutes_said(*minutes)
            ),
            Self::NoOutput { minutes } => format!(
                "task '{name}' (chat {chat}) has had {}, waiting on a background command of its \
                 own: the command may have ended without waking it. dispatch_tell wakes it",
                no_output_said(*minutes)
            ),
            Self::OneCommand {
                minutes,
                program: Some(program),
            } => format!(
                "task '{name}' (chat {chat}) is running one command for {}: `{program}`",
                minutes_said(*minutes)
            ),
            Self::OneCommand {
                minutes,
                program: None,
            } => format!(
                "task '{name}' (chat {chat}) is running one command for {}",
                minutes_said(*minutes)
            ),
        }
    }

    /// **The Notice on task `name`'s own tab** (chat `chat`), for the person. A task with no
    /// output from its background command gets a plain line of its own (#8623): no tool to call,
    /// and no "still running", since its command may have ended.
    pub fn in_window(&self, name: &str, chat: u32) -> String {
        match self {
            Self::NoOutput { minutes } => format!(
                "This task has printed nothing for {} while waiting on a background command. The \
                 command may have ended without waking it. Send it a message to wake it.",
                minutes_said(*minutes)
            ),
            _ => format!(
                "purlis notes that {}. It is still running, and nothing is ended for it by \
                 purlis. The chat that asked was told too.",
                self.said(name, chat)
            ),
        }
    }
}

/// **What a task with no output from its background command is said to be** (#8623), `minutes`
/// after it was last heard from: its list row, and its note. Only what purlis knows: nothing
/// heard and nothing written, not that it stalled.
pub fn no_output_said(minutes: u64) -> String {
    format!("no output for {minutes} min")
}

fn minutes_said(minutes: u64) -> String {
    if minutes == 1 {
        "1 minute".to_owned()
    } else {
        format!("{minutes} minutes")
    }
}

/// What purlis has heard of one task.
#[derive(Debug, Clone, Default)]
struct Heard {
    /// When it was last heard from.
    last: Option<Instant>,
    /// A command in flight: when it began, and its program where the hook named one.
    command: Option<(Instant, Option<String>)>,
    /// This quiet stretch has been noted.
    noted: bool,
    /// This quiet stretch was noted as having no output (#8623).
    no_output: bool,
}

/// What purlis has heard of each task of one project, in memory.
#[derive(Debug, Default)]
pub struct Watch {
    tasks: HashMap<u32, Heard>,
}

impl Watch {
    /// Task `task` was heard from at `now`: a new stretch begins.
    pub fn heard(&mut self, task: u32, now: Instant) {
        let heard = self.tasks.entry(task).or_default();
        heard.last = Some(now);
        heard.noted = false;
        heard.no_output = false;
    }

    /// **A background command of task `task`'s wrote output at `at`** (#8623), as its file's time
    /// of change says: where that is later than anything heard, a new stretch begins, and
    /// `true` says so. A task purlis has heard nothing from is not watched.
    pub fn output_moved(&mut self, task: u32, at: Instant) -> bool {
        let Some(heard) = self.tasks.get_mut(&task) else {
            return false;
        };
        if heard.last.is_some_and(|last| last >= at) {
            return false;
        }
        self.heard(task, at);
        true
    }

    /// **How many minutes task `task` has had no output for at `now`** (#8623): since it was
    /// last heard from, where its stretch was noted so.
    pub fn no_output_for(&self, task: u32, now: Instant) -> Option<u64> {
        let heard = self.tasks.get(&task)?;
        let last = heard.last.filter(|_| heard.no_output)?;
        Some(now.saturating_duration_since(last).as_secs() / 60)
    }

    /// Task `task`'s turn ended at `now`: no command of that turn is in flight any more.
    pub fn turn_ended(&mut self, task: u32, now: Instant) {
        self.heard(task, now);
        if let Some(heard) = self.tasks.get_mut(&task) {
            heard.command = None;
        }
    }

    /// Task `task` began a shell command at `now`, running `program` where the hook named one.
    pub fn command_began(&mut self, task: u32, program: Option<String>, now: Instant) {
        self.heard(task, now);
        if let Some(heard) = self.tasks.get_mut(&task) {
            heard.command = Some((now, program));
        }
    }

    /// A shell command of task `task`'s came back at `now`.
    pub fn command_ended(&mut self, task: u32, now: Instant) {
        self.heard(task, now);
        if let Some(heard) = self.tasks.get_mut(&task) {
            heard.command = None;
        }
    }

    /// Task `task` is gone: nothing is kept of it.
    pub fn forget(&mut self, task: u32) {
        self.tasks.remove(&task);
    }

    /// **The note task `task` is owed at `now`, if any**: `at` says where its turn is; `quiet`
    /// and `one_command` are the limits in force while it runs, and [`NO_OUTPUT_AFTER`] while it
    /// waits on its commands. Noted once a stretch. A task purlis has heard nothing from is not
    /// watched: its start is what the app's own start rules are about.
    pub fn look(
        &mut self,
        task: u32,
        now: Instant,
        at: At,
        quiet: Duration,
        one_command: Duration,
    ) -> Option<Note> {
        let heard = self.tasks.get_mut(&task)?;
        if at == At::Other || heard.noted {
            return None;
        }
        let note = match &heard.command {
            _ if at == At::OnItsCommands => {
                let still = now.saturating_duration_since(heard.last?);
                (still >= NO_OUTPUT_AFTER).then_some(Note::NoOutput {
                    minutes: still.as_secs() / 60,
                })
            }
            Some((since, program)) => {
                let ran = now.saturating_duration_since(*since);
                (ran >= one_command).then(|| Note::OneCommand {
                    minutes: ran.as_secs() / 60,
                    program: program.clone(),
                })
            }
            None => {
                let still = now.saturating_duration_since(heard.last?);
                (still >= quiet).then_some(Note::Quiet {
                    minutes: still.as_secs() / 60,
                })
            }
        }?;
        heard.noted = true;
        heard.no_output = matches!(note, Note::NoOutput { .. });
        Some(note)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TASK: u32 = 9;
    const QUIET: Duration = Duration::from_secs(15 * 60);
    const ONE_COMMAND: Duration = Duration::from_secs(30 * 60);

    fn minutes(n: u64) -> Duration {
        Duration::from_secs(n * 60)
    }

    #[test]
    fn a_running_task_heard_from_nothing_for_the_quiet_limit_is_noted_once() {
        let start = Instant::now();
        let mut watch = Watch::default();
        watch.heard(TASK, start);
        assert_eq!(
            watch.look(TASK, start + minutes(14), At::Running, QUIET, ONE_COMMAND),
            None
        );
        assert_eq!(
            watch.look(TASK, start + minutes(16), At::Running, QUIET, ONE_COMMAND),
            Some(Note::Quiet { minutes: 16 })
        );
        // Once a stretch.
        assert_eq!(
            watch.look(TASK, start + minutes(40), At::Running, QUIET, ONE_COMMAND),
            None
        );
        // Heard from again: a new stretch, noted again when it too goes quiet.
        watch.heard(TASK, start + minutes(41));
        assert_eq!(
            watch.look(TASK, start + minutes(57), At::Running, QUIET, ONE_COMMAND),
            Some(Note::Quiet { minutes: 16 })
        );
    }

    #[test]
    fn one_command_in_flight_is_noted_at_its_own_limit_by_its_program() {
        let start = Instant::now();
        let mut watch = Watch::default();
        watch.command_began(TASK, Some("cargo".to_owned()), start);
        // Quiet past the quiet limit, but one command runs: only its own limit applies.
        assert_eq!(
            watch.look(TASK, start + minutes(20), At::Running, QUIET, ONE_COMMAND),
            None
        );
        assert_eq!(
            watch.look(TASK, start + minutes(31), At::Running, QUIET, ONE_COMMAND),
            Some(Note::OneCommand {
                minutes: 31,
                program: Some("cargo".to_owned())
            })
        );
        // It came back: the next stretch is a quiet one again.
        watch.command_ended(TASK, start + minutes(32));
        assert_eq!(
            watch.look(TASK, start + minutes(48), At::Running, QUIET, ONE_COMMAND),
            Some(Note::Quiet { minutes: 16 })
        );
    }

    #[test]
    fn a_task_at_rest_unheard_or_gone_is_never_noted() {
        let start = Instant::now();
        let mut watch = Watch::default();
        assert_eq!(
            watch.look(TASK, start + minutes(60), At::Running, QUIET, ONE_COMMAND),
            None,
            "nothing heard yet"
        );
        watch.command_began(TASK, None, start);
        watch.turn_ended(TASK, start + minutes(1));
        assert_eq!(
            watch.look(TASK, start + minutes(60), At::Other, QUIET, ONE_COMMAND),
            None,
            "its turn has ended"
        );
        // Its turn ended: the command of that turn is no longer in flight.
        assert_eq!(
            watch.look(TASK, start + minutes(60), At::Running, QUIET, ONE_COMMAND),
            Some(Note::Quiet { minutes: 59 })
        );
        watch.forget(TASK);
        assert_eq!(
            watch.look(TASK, start + minutes(90), At::Running, QUIET, ONE_COMMAND),
            None
        );
    }

    #[test]
    fn a_task_waiting_on_its_commands_with_nothing_heard_for_twenty_minutes_is_noted_once() {
        let start = Instant::now();
        let mut watch = Watch::default();
        watch.command_began(TASK, Some("cargo".to_owned()), start);
        watch.turn_ended(TASK, start + minutes(1));
        let look = |watch: &mut Watch, at: u64| {
            watch.look(
                TASK,
                start + minutes(at),
                At::OnItsCommands,
                QUIET,
                ONE_COMMAND,
            )
        };
        // A healthy build can write nothing to its own file for a quarter of an hour.
        assert_eq!(look(&mut watch, 16), None, "fifteen minutes");
        assert_eq!(look(&mut watch, 20), None, "nineteen minutes");
        assert_eq!(watch.no_output_for(TASK, start + minutes(20)), None);
        assert_eq!(look(&mut watch, 21), Some(Note::NoOutput { minutes: 20 }));
        assert_eq!(watch.no_output_for(TASK, start + minutes(25)), Some(24));
        // Once a stretch.
        assert_eq!(look(&mut watch, 40), None);
        // Its command ended and woke it: a new stretch, and no longer noted.
        watch.heard(TASK, start + minutes(41));
        assert_eq!(watch.no_output_for(TASK, start + minutes(42)), None);
    }

    #[test]
    fn output_its_command_writes_is_activity_while_it_waits_on_it() {
        let start = Instant::now();
        let mut watch = Watch::default();
        assert!(
            !watch.output_moved(TASK, start),
            "a task never heard from is not watched"
        );
        watch.turn_ended(TASK, start);
        assert!(watch.output_moved(TASK, start + minutes(8)));
        assert!(
            !watch.output_moved(TASK, start + minutes(8)),
            "the same write again"
        );
        let look = |watch: &mut Watch, at: u64| {
            watch.look(
                TASK,
                start + minutes(at),
                At::OnItsCommands,
                QUIET,
                ONE_COMMAND,
            )
        };
        assert_eq!(look(&mut watch, 27), None);
        assert_eq!(look(&mut watch, 28), Some(Note::NoOutput { minutes: 20 }));
        // The command writes again after the note: it is no longer noted.
        assert!(watch.output_moved(TASK, start + minutes(19)));
        assert_eq!(watch.no_output_for(TASK, start + minutes(19)), None);
    }

    #[test]
    fn a_task_waiting_on_anything_else_is_not_noted_however_long() {
        let start = Instant::now();
        let mut watch = Watch::default();
        watch.turn_ended(TASK, start);
        assert_eq!(
            watch.look(TASK, start + minutes(300), At::Other, QUIET, ONE_COMMAND),
            None
        );
    }

    #[test]
    fn the_person_s_notice_says_a_quiet_command_plainly_and_names_no_tool() {
        let shown = Note::NoOutput { minutes: 20 }.in_window("check prod", 9);
        assert_eq!(
            shown,
            "This task has printed nothing for 20 minutes while waiting on a background \
             command. The command may have ended without waking it. Send it a message to wake \
             it."
        );
        assert!(!shown.contains("dispatch_tell"), "{shown}");
        assert!(!shown.contains("still running"), "{shown}");
        // A quiet running task's Notice reads as it did.
        assert_eq!(
            Note::Quiet { minutes: 15 }.in_window("check prod", 9),
            "purlis notes that task 'check prod' (chat 9) has shown no activity for 15 \
             minutes. It is still running, and nothing is ended for it by purlis. The chat that \
             asked was told too."
        );
    }

    #[test]
    fn a_note_is_said_in_purlis_s_words_with_the_program_where_one_was_named() {
        assert_eq!(
            Note::NoOutput { minutes: 20 }.said("check prod", 9),
            "task 'check prod' (chat 9) has had no output for 20 min, waiting on a background \
             command of its own: the command may have ended without waking it. dispatch_tell \
             wakes it"
        );
        assert_eq!(
            Note::Quiet { minutes: 15 }.said("check prod", 9),
            "task 'check prod' (chat 9) has shown no activity for 15 minutes"
        );
        assert_eq!(
            Note::OneCommand {
                minutes: 30,
                program: Some("cargo".to_owned())
            }
            .said("check prod", 9),
            "task 'check prod' (chat 9) is running one command for 30 minutes: `cargo`"
        );
        assert_eq!(
            Note::OneCommand {
                minutes: 1,
                program: None
            }
            .said("check prod", 9),
            "task 'check prod' (chat 9) is running one command for 1 minute"
        );
    }
}
