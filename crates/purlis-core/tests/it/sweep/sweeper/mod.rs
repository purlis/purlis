// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The sweeper** (V2.3, #8132, design §3.2): one per project on this machine, behind
//! `sweeper.lock`, waiting on the shared clock and running `Propose` on its own thread.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Stdio};
use std::sync::{Arc, Mutex};

use purlis_core::forge::budget::VirtualClock;
use purlis_core::sweep::sweeper::{Built, Limiter, Lock, Steps, Sweeper};
use purlis_core::sweep::{Heard, Limits, Pending, Swept};

mod a_folder_purlis_may_not_touch_says_so;
mod a_link_in_another_window_s_records_is_not_followed;
#[cfg(unix)]
mod a_list_the_person_said_yes_to;
mod a_lock_failure_that_is_not_would_block_reads_state_unwritable;
mod a_panicked_run_s_mark_is_settled_at_the_next_run;
mod a_run_reads_every_workspace_s_open_marks_in_one_scan;
mod a_second_sweeper_cannot_take_the_lock_and_does_not_run;
mod a_second_window_neither_sweeps_nor_removes;
mod a_session_host_is_waited_for_at_most_its_bound;
mod a_state_that_could_not_be_made_is_made_at_a_later_tick;
mod a_stopped_run_judges_no_more_folders;
mod a_stopped_sweeper_wakes_for_no_due;
mod a_view_open_as_it_starts_asks_only_after_the_open_sweep_has_read;
mod a_workspace_whose_heads_could_not_be_read_keeps_its_last;
mod only_a_due_the_timer_alone_caused_is_passed_over;
mod the_folder_an_ended_chat_left_is_read_an_hour_later;
#[cfg(unix)]
mod the_sweepers_thread_does_what_was_asked_of_a_set_aside_folder;
mod the_sweepers_thread_runs_recover_then_the_sweep_then_the_measure_pass_on_one_limiter;

/// Set in the child [`holder`] starts: the app state whose lock it holds.
const HOLDS: &str = "PURLIS_TEST_SWEEPER_LOCK_HOLDS";

/// **Another app, as a child process**: this test binary run again, holding `<state>/sweeper.lock`
/// until its standard input closes. Told `append` on a line, it appends one line to Removed and
/// says `appended`.
#[test]
fn sweeper_lock_child() {
    purlis_core::unsteered!();
    let Some(state) = std::env::var_os(HOLDS) else {
        return;
    };
    let state = PathBuf::from(state);
    let lock = Lock::try_in(Ok(&state));
    let Lock::Held(_held) = lock else {
        println!("refused {:?}", lock.standing());
        std::process::exit(1);
    };
    println!("held");
    for line in std::io::stdin().lock().lines() {
        if line.as_deref().is_ok_and(|line| line == "append") {
            let removed = state.join("removed-folders").join("alpha");
            std::fs::create_dir_all(&removed).unwrap();
            let mut file = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(removed.join("2026-11.jsonl"))
                .unwrap();
            writeln!(file, "{{\"v\":1}}").unwrap();
            println!("appended");
        }
    }
    std::process::exit(0);
}

/// The other app: a child holding `state`'s lock, its standard input and output.
pub struct Holder {
    child: Child,
    to: Option<ChildStdin>,
    from: BufReader<ChildStdout>,
}

impl Holder {
    /// The next line the child says.
    pub fn said(&mut self) -> String {
        let mut line = String::new();
        self.from.read_line(&mut line).expect("the child says");
        line.trim().to_owned()
    }

    /// Has the child append a line to Removed, and waits until it has.
    pub fn appends(&mut self) {
        writeln!(self.to.as_mut().expect("the child listens"), "append").unwrap();
        assert_eq!(self.said(), "appended");
    }

    /// The other app quits: its lock goes with it.
    pub fn exits(mut self) {
        drop(self.to.take());
        let status = self.child.wait().expect("the child ends");
        assert!(status.success(), "{status:?}");
    }
}

/// Starts the other app, and waits until it holds the lock.
pub fn holder(state: &Path) -> Holder {
    let mut child = purlis_core::forklock::spawn(
        std::process::Command::new(std::env::current_exe().expect("the test binary"))
            .args([
                "--exact",
                "sweep::sweeper::sweeper_lock_child",
                "--nocapture",
                "--test-threads=1",
                "--quiet",
            ])
            .env(HOLDS, state)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped()),
    )
    .expect("the child starts");
    let to = child.stdin.take();
    let from = BufReader::new(child.stdout.take().expect("its output"));
    let mut holder = Holder { child, to, from };
    // The test harness may say a line of its own first.
    loop {
        let said = holder.said();
        if said == "held" {
            return holder;
        }
        assert!(
            !said.starts_with("refused"),
            "the child was refused: {said}"
        );
    }
}

/// What a [`Recording`] fake was asked, in order.
pub type Asked = Arc<Mutex<Vec<String>>>;

/// **Steps that record what they are asked**, and run nothing.
pub struct Recording(pub Asked);

impl Steps for Recording {
    fn recover(&self, limiter: &Limiter) {
        self.0
            .lock()
            .unwrap()
            .push(format!("recover {}", limiter.width));
    }

    fn sweep(
        &self,
        pending: &Pending,
        limiter: &Limiter,
        _: &(dyn Fn() -> bool + Sync),
        _: &(dyn Fn(Heard) + Sync),
    ) -> Swept {
        self.0
            .lock()
            .unwrap()
            .push(format!("sweep {:?} {}", pending.trigger, limiter.width));
        Swept::default()
    }

    fn measure(&self, _: &Pending, _: &Swept, limiter: &Limiter) {
        self.0
            .lock()
            .unwrap()
            .push(format!("measure {}", limiter.width));
    }
}

/// A sweeper over the plane `plane`, with its state at `state`, on `clock`, running `Recording`
/// steps into `asked`.
pub fn recording(plane: &Path, state: &Path, clock: &Arc<VirtualClock>, asked: &Asked) -> Built {
    let (state, asked) = (state.to_owned(), Arc::clone(asked));
    Built {
        plane: plane.to_owned(),
        state: Box::new(move || Ok(state.clone())),
        time: Arc::clone(clock) as _,
        steps: Box::new(move |_| Box::new(Recording(Arc::clone(&asked)))),
        limits: Limits::default(),
        listed: None,
        measure: None,
        data: None,
        status: None,
    }
}

/// The timer's period, in the clock's milliseconds.
pub fn timer() -> u64 {
    u64::try_from(Limits::default().timer.as_millis()).unwrap()
}

/// Starts `built` and waits until its thread has begun its `n`th wait.
pub fn started(built: Built, clock: &VirtualClock, n: usize) -> Sweeper {
    let sweeper = Sweeper::start(built).expect("the sweeper starts");
    clock.until_waiting(n);
    sweeper
}
