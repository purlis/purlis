// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What a piece of work cost, counted** (#7892, FS-G2): the programs it started, and how many
//! times it read the project's sandbox manifest ([`crate::sandbox::Plane::read`]) and the
//! sandbox's locks ([`crate::sandbox::policy::Locks::of_plane`], which
//! [`crate::sandbox::policy::Locks::of`] reads through) and built what the sandbox denies a chat
//! ([`crate::sandbox::Denied::of`]), for a test that holds a read to a
//! ceiling by count rather than by the clock.
//!
//! - **Carried by the thread**, as git's isolation is ([`crate::worktree::git::within`]): a
//!   scope counts what its own thread does, and what a thread it is carried to does
//!   ([`carried`], [`Carried::within`]). A thread it is not carried to counts in no scope, so
//!   work handed to one that forgot to carry it reads as costing nothing: what a gate built on it
//!   checks first is that the work did pass through the door that carries it
//!   ([`Tally::doors`]).
//! - **Scoped to the test**: [`counted`] opens a scope of its own, so tests running at once on
//!   other threads never count into it.
//! - **A long-lived thread is handed its scope** (D25.3): it takes an `Option<Carried>` as an
//!   argument where it is built (through a test constructor; production passes none), keeps it,
//!   and calls [`Carried::enter`] for each unit of work: each run, each measure, each poll. It
//!   never takes [`carried`] from the thread that builds it: a sweeper built where a project opens
//!   would put its work into the opening thread's count. A thread handed none counts in none;
//!   [`Tally::doors`] says which.
//! - **Read part way** ([`Carried::snapshot`]): the tally so far, without closing the scope, so
//!   a zero and its positive control can share one scope.
//! - **Every zero count has a positive control.** A test that asserts a zero count also asserts,
//!   in the same scope, a case that must count at least one (or `doors` at least one), so a scope
//!   that never reached the work cannot pass. Where both are in one scope, the zero is the
//!   difference of two snapshots taken around its work ([`Tally::since`]), and the control is
//!   read after it, from a third: an exact total over both is not a zero.
//! - **Nothing outside a test build.** The noting calls compile to nothing, and [`Carried`] holds
//!   nothing, unless the crate is built for its own tests or with `test-support`: the product
//!   pays no lookup for a count nobody reads.
//!
//! Every program purlis starts goes through [`super::spawn`], so that is where a start is noted.

#[cfg(any(test, feature = "test-support"))]
use std::sync::Arc;
#[cfg(any(test, feature = "test-support"))]
use std::sync::atomic::{AtomicUsize, Ordering};

/// What a scope counted, once its work is done.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tally {
    /// Programs started ([`super::spawn`], and so [`super::output`] and [`super::status`]).
    pub started: usize,
    /// Reads of the project's sandbox manifest ([`crate::sandbox::Plane::read`]).
    pub plane_reads: usize,
    /// Reads of the sandbox's locks ([`crate::sandbox::policy::Locks::of_plane`], and so
    /// [`crate::sandbox::policy::Locks::of`]).
    pub locks_reads: usize,
    /// Builds of what the sandbox denies a chat ([`crate::sandbox::Denied::of`]), which
    /// resolves the plane's protected configs and lists every vault path: what judging a grant
    /// against the ground costs ([`note_a_denial_build`]).
    pub denial_builds: usize,
    /// Times the work entered a door that carries the scope to its blocking thread
    /// ([`note_a_door`]): none means the work ran somewhere the scope never reached.
    pub doors: usize,
    /// Times a waiting thread woke because its time came ([`note_a_wakeup`]): never for a stop,
    /// a release, or a notify with nothing due.
    pub wakeups: usize,
    /// Reads of a folder's stamp ([`note_a_stamp_read`]).
    pub stamp_reads: usize,
    /// Asks of the app's state cache for its folders' states ([`note_a_state_ask`]).
    pub state_asks: usize,
    /// What each program started was asked to run, its program and arguments, in the order the
    /// starts were noted: for a test to print what a count is made of.
    pub programs: Vec<String>,
}

#[cfg(any(test, feature = "test-support"))]
impl Tally {
    /// What was counted after `before`, an earlier reading of the same scope: the counts less
    /// `before`'s, and the programs started since.
    pub fn since(&self, before: &Tally) -> Tally {
        Tally {
            started: self.started.saturating_sub(before.started),
            plane_reads: self.plane_reads.saturating_sub(before.plane_reads),
            locks_reads: self.locks_reads.saturating_sub(before.locks_reads),
            denial_builds: self.denial_builds.saturating_sub(before.denial_builds),
            doors: self.doors.saturating_sub(before.doors),
            wakeups: self.wakeups.saturating_sub(before.wakeups),
            stamp_reads: self.stamp_reads.saturating_sub(before.stamp_reads),
            state_asks: self.state_asks.saturating_sub(before.state_asks),
            programs: self
                .programs
                .get(before.programs.len()..)
                .unwrap_or_default()
                .to_vec(),
        }
    }
}

/// One scope's counts, shared by every thread it is carried to.
#[cfg(any(test, feature = "test-support"))]
#[derive(Debug, Default)]
struct Counts {
    started: AtomicUsize,
    plane_reads: AtomicUsize,
    locks_reads: AtomicUsize,
    denial_builds: AtomicUsize,
    doors: AtomicUsize,
    wakeups: AtomicUsize,
    stamp_reads: AtomicUsize,
    state_asks: AtomicUsize,
    programs: std::sync::Mutex<Vec<String>>,
}

#[cfg(any(test, feature = "test-support"))]
impl Counts {
    /// Read once the work is done, or part way ([`Carried::snapshot`]): every thread that
    /// counted into it was joined first, or handed back what it did over a channel, and either
    /// orders its adds before these loads, so `Relaxed` reads them all.
    fn tally(&self) -> Tally {
        Tally {
            started: self.started.load(Ordering::Relaxed),
            plane_reads: self.plane_reads.load(Ordering::Relaxed),
            locks_reads: self.locks_reads.load(Ordering::Relaxed),
            denial_builds: self.denial_builds.load(Ordering::Relaxed),
            doors: self.doors.load(Ordering::Relaxed),
            wakeups: self.wakeups.load(Ordering::Relaxed),
            stamp_reads: self.stamp_reads.load(Ordering::Relaxed),
            state_asks: self.state_asks.load(Ordering::Relaxed),
            programs: self
                .programs
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .clone(),
        }
    }
}

#[cfg(any(test, feature = "test-support"))]
thread_local! {
    static HELD: std::cell::RefCell<Option<Arc<Counts>>> = const { std::cell::RefCell::new(None) };
}

/// **`work`, counted**: run in a scope of its own on this thread, with what it did on this
/// thread and on every thread the scope was carried to. A scope already held here is set aside
/// for `work`, and counts none of it.
#[cfg(any(test, feature = "test-support"))]
pub fn counted<T>(work: impl FnOnce() -> T) -> (T, Tally) {
    let counts = Arc::new(Counts::default());
    let done = Carried {
        counts: Some(Arc::clone(&counts)),
    }
    .within(work);
    (done, counts.tally())
}

/// The scope this thread counts in, to carry to a thread it hands work to: [`Carried::within`]
/// there. Outside a test build, nothing.
pub fn carried() -> Carried {
    Carried {
        #[cfg(any(test, feature = "test-support"))]
        counts: HELD.with_borrow(Clone::clone),
    }
}

/// A scope taken from one thread to be entered on another ([`carried`]).
#[derive(Debug, Clone, Default)]
pub struct Carried {
    #[cfg(any(test, feature = "test-support"))]
    counts: Option<Arc<Counts>>,
}

impl Carried {
    /// Runs `then` counting in this scope, and puts back the one this thread held, however it
    /// ends.
    pub fn within<T>(&self, then: impl FnOnce() -> T) -> T {
        #[cfg(any(test, feature = "test-support"))]
        {
            struct Restore(Option<Arc<Counts>>);
            impl Drop for Restore {
                fn drop(&mut self) {
                    let before = self.0.take();
                    HELD.with_borrow_mut(|held| *held = before);
                }
            }
            let before = HELD.with_borrow_mut(|held| std::mem::replace(held, self.counts.clone()));
            let _restore = Restore(before);
            then()
        }
        #[cfg(not(any(test, feature = "test-support")))]
        then()
    }

    /// Runs one unit of a long-lived thread's work in this scope, noting one door
    /// ([`note_a_door`]): the thread was handed the scope, and this is where it used it.
    pub fn enter<T>(&self, work: impl FnOnce() -> T) -> T {
        self.within(|| {
            note_a_door();
            work()
        })
    }

    /// The scope's tally so far, without closing it: none for a scope that holds none.
    #[cfg(any(test, feature = "test-support"))]
    pub fn snapshot(&self) -> Tally {
        self.counts
            .as_ref()
            .map_or_else(Tally::default, |counts| counts.tally())
    }
}

/// Counts one more of what `field` names in this thread's scope, where it has one.
#[cfg(any(test, feature = "test-support"))]
fn note(field: impl FnOnce(&Counts) -> &AtomicUsize) {
    HELD.with_borrow(|held| {
        if let Some(counts) = held {
            field(counts).fetch_add(1, Ordering::Relaxed);
        }
    });
}

/// `command`'s program is being started.
pub(crate) fn note_a_start(command: &std::process::Command) {
    #[cfg(any(test, feature = "test-support"))]
    HELD.with_borrow(|held| {
        if let Some(counts) = held {
            counts.started.fetch_add(1, Ordering::Relaxed);
            let argv = std::iter::once(command.get_program())
                .chain(command.get_args())
                .map(|part| part.to_string_lossy())
                .collect::<Vec<_>>()
                .join(" ");
            counts
                .programs
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push(argv);
        }
    });
    #[cfg(not(any(test, feature = "test-support")))]
    let _ = command;
}

/// Whether this thread counts in a scope now: for a cache whose keeping turns on the clock, so
/// it keeps nothing where a count is taken, and the count does not depend on how long the test
/// ran. Outside a test build, never.
pub(crate) fn is_counting() -> bool {
    #[cfg(any(test, feature = "test-support"))]
    return HELD.with_borrow(Option::is_some);
    #[cfg(not(any(test, feature = "test-support")))]
    false
}

/// The project's sandbox manifest is being read.
pub(crate) fn note_a_plane_read() {
    #[cfg(any(test, feature = "test-support"))]
    note(|counts| &counts.plane_reads);
}

/// The sandbox's locks are being read.
pub(crate) fn note_a_locks_read() {
    #[cfg(any(test, feature = "test-support"))]
    note(|counts| &counts.locks_reads);
}

/// What the sandbox denies a chat is being built ([`crate::sandbox::Denied::of`]).
pub(crate) fn note_a_denial_build() {
    #[cfg(any(test, feature = "test-support"))]
    note(|counts| &counts.denial_builds);
}

/// Work entered a door that carried this thread's scope to it: the app's one way of answering
/// off the window's thread (its `answer`, and `off_the_window_background`) calls it on its
/// blocking thread.
pub fn note_a_door() {
    #[cfg(any(test, feature = "test-support"))]
    note(|counts| &counts.doors);
}

/// A waiting thread woke because its time came. Never for a stop, a release, or a notify
/// with nothing due.
pub fn note_a_wakeup() {
    #[cfg(any(test, feature = "test-support"))]
    note(|counts| &counts.wakeups);
}

/// A folder's stamp is being read.
pub fn note_a_stamp_read() {
    #[cfg(any(test, feature = "test-support"))]
    note(|counts| &counts.stamp_reads);
}

/// The app's state cache is being asked for its folders' states.
pub fn note_a_state_ask() {
    #[cfg(any(test, feature = "test-support"))]
    note(|counts| &counts.state_asks);
}

#[cfg(all(test, unix))]
mod tests {
    use std::process::Command;

    use std::sync::mpsc::{Receiver, Sender, channel};

    use super::{Carried, Tally, carried, counted, note_a_stamp_read, note_a_wakeup};

    /// A unit of work for a [`Worker`].
    type Unit = Box<dyn FnOnce() + Send>;

    /// A long-lived thread in the shape the module asks for: handed its scope, never taking one
    /// where it is built, and entering it for each unit of work. Its test constructor takes the
    /// scope over a channel, so a test can build it before the scope it is handed exists.
    struct Worker {
        units: Sender<Unit>,
        done: Receiver<()>,
    }

    impl Worker {
        fn handed(scope: Receiver<Option<Carried>>) -> Worker {
            let (units, take) = channel::<Unit>();
            let (finished, done) = channel();
            std::thread::spawn(move || {
                let scope = scope.recv().expect("a scope, or none");
                for unit in take {
                    match &scope {
                        Some(scope) => scope.enter(unit),
                        None => unit(),
                    }
                    if finished.send(()).is_err() {
                        return;
                    }
                }
            });
            Worker { units, done }
        }

        /// Runs `unit` on the worker's thread and waits for it.
        fn run(&self, unit: impl FnOnce() + Send + 'static) {
            self.units
                .send(Box::new(unit))
                .expect("the worker takes it");
            self.done.recv().expect("the worker ran it");
        }
    }

    #[test]
    fn a_scope_reaches_a_thread_handed_it() {
        let (hand, scope) = channel();
        let worker = Worker::handed(scope);
        let ((), tally) = counted(|| {
            hand.send(Some(carried())).expect("the worker listens");
            for _ in 0..3 {
                worker.run(|| {
                    start_one();
                    note_a_wakeup();
                });
            }
        });
        assert_eq!(
            (tally.started, tally.doors, tally.wakeups),
            (3, 3, 3),
            "{tally:?}"
        );
    }

    #[test]
    fn a_thread_handed_no_scope_counts_into_none() {
        let ((none, sibling), tally) = counted(|| {
            let scope = carried();
            let (hand_none, no_scope) = channel();
            let unscoped = Worker::handed(no_scope);
            hand_none.send(None).expect("the worker listens");
            let (hand, handed) = channel();
            let scoped = Worker::handed(handed);
            hand.send(Some(carried())).expect("the worker listens");

            let before = scope.snapshot();
            unscoped.run(start_one);
            let between = scope.snapshot();
            // The positive control, in the same scope: the sibling handed it counts there.
            scoped.run(start_one);
            let after = scope.snapshot();
            (between.since(&before), after.since(&between))
        });
        assert_eq!((none.started, none.doors), (0, 0), "{none:?}");
        assert_eq!((sibling.started, sibling.doors), (1, 1), "{sibling:?}");
        assert_eq!(tally.started, 1);
    }

    #[test]
    fn a_snapshot_reads_a_scope_part_way() {
        let ((nothing, one), tally) = counted(|| {
            let scope = carried();
            let first = scope.snapshot();
            let _ = (0..100).sum::<u32>();
            let second = scope.snapshot();
            start_one();
            let third = scope.snapshot();
            (second.since(&first), third.since(&second))
        });
        assert_eq!(nothing.started, 0, "{nothing:?}");
        assert_eq!(one.started, 1, "{one:?}");
        assert_eq!(one.programs, ["true"]);
        assert_eq!(tally.started, 1);
    }

    #[test]
    fn wakeups_and_stamp_reads_are_tallied() {
        let ((), tally) = counted(|| {
            note_a_wakeup();
            note_a_wakeup();
            note_a_stamp_read();
        });
        assert_eq!((tally.wakeups, tally.stamp_reads), (2, 1), "{tally:?}");
        // Outside any scope they count nowhere, and do not panic.
        note_a_wakeup();
        note_a_stamp_read();
        super::note_a_state_ask();
        assert_eq!(carried().snapshot(), Tally::default());
    }

    fn start_one() {
        crate::forklock::status(&mut Command::new("true")).expect("true runs");
    }

    #[test]
    fn a_scope_counts_the_programs_its_own_thread_starts() {
        let ((), tally) = counted(|| {
            start_one();
            start_one();
        });
        assert_eq!(tally.started, 2);
        assert_eq!(tally.programs, ["true", "true"]);
    }

    #[test]
    fn a_scope_carried_to_another_thread_counts_what_that_thread_starts() {
        let ((), tally) = counted(|| {
            let scope = carried();
            std::thread::spawn(move || scope.within(start_one))
                .join()
                .expect("the thread");
        });
        assert_eq!(tally.started, 1);
    }

    #[test]
    fn what_a_folders_fan_out_starts_on_its_threads_counts_in_the_scope_that_asked() {
        let (_, tally) = counted(|| crate::finished::each_at_once(&[1, 2, 3], |_| start_one()));
        assert_eq!(tally.started, 3);
    }

    #[test]
    fn a_thread_the_scope_is_not_carried_to_counts_in_no_scope() {
        let ((), tally) = counted(|| {
            std::thread::spawn(start_one).join().expect("the thread");
        });
        assert_eq!(tally, Tally::default());
    }

    #[test]
    fn an_inner_scope_counts_only_its_own_work_and_the_outer_one_resumes() {
        let ((inner, ()), outer) = counted(|| {
            start_one();
            let (_, inner) = counted(start_one);
            start_one();
            (inner, ())
        });
        assert_eq!((inner.started, outer.started), (1, 2));
    }

    #[test]
    fn the_scope_counts_the_sandbox_manifest_and_locks_it_reads() {
        let dir = tempfile::tempdir().expect("a project");
        let (_, manifest) = counted(|| crate::sandbox::Plane::read(dir.path()));
        // The locks read the manifest too, for the team's `policy = "never"`.
        let (_, locks) = counted(|| crate::sandbox::policy::Locks::of(dir.path()));
        assert_eq!((manifest.plane_reads, manifest.locks_reads), (1, 0));
        assert_eq!((locks.plane_reads, locks.locks_reads), (1, 1));
    }
}
