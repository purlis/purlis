// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The pool over connections**: each lease is the connection its `build_slot` line came on,
//! and one thread polls them all. A connection that ends frees its lease; one that writes
//! anything after its line, or does not read what it is told, is dropped.

use std::collections::HashMap;
use std::io::{Read as _, Write as _};
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, Instant};

use super::{Label, Owner, Pool, Row, Shape, SlotCounts, Told};

/// The longest the polling thread sleeps with nothing to wake it: ages that went idle are
/// forgotten at least this often.
const LOOKS_AGAIN_WITHIN: Duration = Duration::from_secs(60);

/// How often the polling thread looks where nothing can wake it.
const WITH_NOTHING_TO_WAKE_IT: Duration = Duration::from_secs(1);

/// What tells the time: the clock, or a test's.
pub type Clock = Arc<dyn Fn() -> Instant + Send + Sync + 'static>;

/// **The machine's build slots, held as connections**: one per session host, shared by every
/// project's hook channel in it. Cloned, it is the same pool.
#[derive(Clone)]
pub struct Slots {
    shared: Arc<Shared>,
}

struct Shared {
    inner: Mutex<Inner>,
    clock: Clock,
    /// Written to wake the polling thread: a connection was added or dropped. None where no
    /// socket pair could be made, and the thread then looks again every [`WITH_NOTHING_TO_WAKE_IT`].
    waking: Option<UnixStream>,
    /// What the polling thread waits on beside the connections, until it is started.
    woken: Mutex<Option<UnixStream>>,
    /// Whether the polling thread was started.
    started: std::sync::atomic::AtomicBool,
}

struct Inner {
    pool: Pool,
    /// Shared with the polling thread, which polls them without a descriptor of its own.
    connections: HashMap<u64, Arc<UnixStream>>,
    next: u64,
    /// The project each channel's number names, as its host holds it: what the window's list
    /// names a build's project by.
    houses: HashMap<u64, String>,
}

impl Slots {
    /// A pool of `shape` on the clock.
    pub fn new(shape: Shape) -> Slots {
        Slots::with_clock(shape, Arc::new(Instant::now))
    }

    /// A pool of this machine's shape.
    pub fn of_this_machine() -> Slots {
        Slots::new(Shape::of_this_machine())
    }

    /// A pool of `shape` on `clock`: for a test that moves the time.
    pub fn with_clock(shape: Shape, clock: Clock) -> Slots {
        let (waking, woken) = match UnixStream::pair() {
            Ok((waking, woken)) => {
                let _ = waking.set_nonblocking(true);
                (Some(waking), Some(woken))
            }
            Err(_) => (None, None),
        };
        Slots {
            shared: Arc::new(Shared {
                inner: Mutex::new(Inner {
                    pool: Pool::new(shape),
                    connections: HashMap::new(),
                    next: 1,
                    houses: HashMap::new(),
                }),
                clock,
                waking,
                woken: Mutex::new(woken),
                started: std::sync::atomic::AtomicBool::new(false),
            }),
        }
    }

    pub fn shape(&self) -> Shape {
        self.lock().pool.shape()
    }

    /// **`owner` asks for a slot on `connection`**, labelled `label`. It is told its place or
    /// its grant on the connection, and held until the connection ends; refused, it is told so
    /// and closed.
    pub fn take(&self, owner: Owner, label: Label, connection: UnixStream) {
        let _ = connection.set_nonblocking(true);
        self.start_polling();
        let mut inner = self.lock();
        let lease = inner.next;
        inner.next += 1;
        inner.connections.insert(lease, Arc::new(connection));
        let now = (self.shared.clock)();
        let told = inner.pool.ask(lease, owner, label, now);
        tell(&mut inner, told, now);
        if !inner.pool.keeps(lease)
            && let Some(refused) = inner.connections.remove(&lease)
        {
            let _ = refused.shutdown(std::net::Shutdown::Both);
        }
        drop(inner);
        self.wake();
    }

    /// **`owner`'s chat ended**: its leases are dropped and their connections closed, even
    /// where a process it started still holds one.
    pub fn chat_went(&self, owner: Owner) {
        let mut inner = self.lock();
        let now = (self.shared.clock)();
        let (dropped, told) = inner.pool.chat_went(owner, now);
        for lease in dropped {
            if let Some(connection) = inner.connections.remove(&lease) {
                let _ = connection.shutdown(std::net::Shutdown::Both);
            }
        }
        tell(&mut inner, told, now);
        drop(inner);
        self.wake();
    }

    /// What the pool holds, in counts.
    pub fn counts(&self) -> SlotCounts {
        self.lock().pool.counts()
    }

    /// **Channel `house` hears project `project`**, as its host holds it: the window's list names
    /// that channel's builds by it. Told again, the later name stands.
    pub fn house_is(&self, house: u64, project: &str) {
        self.lock().houses.insert(house, project.to_owned());
    }

    /// **Channel `house` closed**: its project's name goes, so a host that held many projects
    /// over its life keeps the names only of those it hears now. A build of it still in the
    /// pool is listed with no project, as one of a project no window holds.
    pub fn house_went(&self, house: u64) {
        self.lock().houses.remove(&house);
    }

    /// **Who holds and who waits, now** ([`Pool::rows`]), each with the project its chat is in,
    /// where its channel was named one ([`Self::house_is`]). For the window; never told to a
    /// chat.
    pub fn rows(&self) -> Vec<(Option<String>, Row)> {
        let inner = self.lock();
        let now = (self.shared.clock)();
        inner
            .pool
            .rows(now)
            .into_iter()
            .map(|row| (inner.houses.get(&row.owner.house).cloned(), row))
            .collect()
    }

    /// **Looks at the time now**: for a test that moved its clock, as the polling thread does
    /// when a wait is due.
    pub fn look_now(&self) {
        let mut inner = self.lock();
        let now = (self.shared.clock)();
        let told = inner.pool.tick(now);
        tell(&mut inner, told, now);
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.shared
            .inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn wake(&self) {
        if let Some(waking) = &self.shared.waking {
            let _ = (&*waking).write(&[1]);
        }
    }

    /// Starts the polling thread, once: it holds the pool only weakly, and ends when the last
    /// [`Slots`] is dropped.
    fn start_polling(&self) {
        if self
            .shared
            .started
            .swap(true, std::sync::atomic::Ordering::SeqCst)
        {
            return;
        }
        let woken = self
            .shared
            .woken
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        let weak = Arc::downgrade(&self.shared);
        let started = std::thread::Builder::new()
            .name("purlis-build-slots".into())
            .spawn(move || poll_until_dropped(&weak, woken.as_ref()));
        if started.is_err() {
            // The next ask tries again, waking nothing: the pair's end went with the closure.
            self.shared
                .started
                .store(false, std::sync::atomic::Ordering::SeqCst);
            tracing::warn!(
                "purlis: the build slots' thread did not start, so a build slot is not freed \
                 when its build ends; chats' builds may wait their 20 minutes"
            );
        }
    }
}

impl Drop for Slots {
    fn drop(&mut self) {
        // The last one: the thread holds only a weak reference, and is woken to find it gone.
        if Arc::strong_count(&self.shared) == 1 {
            self.wake();
        }
    }
}

/// Writes each answer on its lease's connection, without waiting. A lease whose connection
/// will not take its answer is dropped, which may move others, whose answers follow.
fn tell(inner: &mut Inner, told: Vec<Told>, now: Instant) {
    let mut left = std::collections::VecDeque::from(told);
    while let Some(Told { lease, said }) = left.pop_front() {
        let Some(connection) = inner.connections.get(&lease) else {
            continue;
        };
        let line = said.line();
        let written = matches!((&**connection).write(&line), Ok(n) if n == line.len());
        if !written {
            if let Some(connection) = inner.connections.remove(&lease) {
                let _ = connection.shutdown(std::net::Shutdown::Both);
            }
            left.extend(inner.pool.gone(lease, now));
        }
    }
}

fn poll_until_dropped(weak: &Weak<Shared>, woken: Option<&UnixStream>) {
    use rustix::event::{PollFd, PollFlags, Timespec, poll};
    if let Some(woken) = woken {
        let _ = woken.set_nonblocking(true);
    }
    let most = if woken.is_some() {
        LOOKS_AGAIN_WITHIN
    } else {
        WITH_NOTHING_TO_WAKE_IT
    };
    // Whether the last poll failed: a failing poll is logged once, and looked at again only
    // every [`WITH_NOTHING_TO_WAKE_IT`], never spun on.
    let mut failing = false;
    loop {
        let Some(shared) = weak.upgrade() else { return };
        let (watched, due): (Vec<(u64, Arc<UnixStream>)>, Option<Instant>) = {
            let inner = shared.inner.lock().unwrap_or_else(PoisonError::into_inner);
            let watched = inner
                .connections
                .iter()
                .map(|(lease, connection)| (*lease, Arc::clone(connection)))
                .collect();
            (watched, inner.pool.next_due())
        };
        let clock = Arc::clone(&shared.clock);
        drop(shared);
        let now = clock();
        let wait = due
            .map_or(most, |due| due.saturating_duration_since(now))
            .min(most);
        let mut waits: Vec<PollFd<'_>> = woken
            .map(|woken| PollFd::new(woken, PollFlags::IN))
            .into_iter()
            .chain(
                watched
                    .iter()
                    .map(|(_, connection)| PollFd::new(&**connection, PollFlags::IN)),
            )
            .collect();
        let timeout = Timespec::try_from(wait).ok();
        match poll(&mut waits, timeout.as_ref()) {
            Ok(_) | Err(rustix::io::Errno::INTR) => failing = false,
            Err(err) => {
                if !failing {
                    tracing::warn!(
                        "purlis: the build slots' thread could not poll its {} connections \
                         ({err}); it looks again every second, so an ended build's slot may \
                         be freed late",
                        watched.len()
                    );
                }
                failing = true;
                std::thread::sleep(WITH_NOTHING_TO_WAKE_IT);
            }
        }
        let first = usize::from(woken.is_some());
        if let Some(woken) = woken
            && waits.first().is_some_and(|wait| !wait.revents().is_empty())
        {
            let mut drained = [0u8; 64];
            while matches!((&*woken).read(&mut drained), Ok(n) if n > 0) {}
        }
        let ended: Vec<u64> = watched
            .iter()
            .zip(waits.iter().skip(first))
            .filter(|(_, wait)| !wait.revents().is_empty())
            .filter(|((_, connection), _)| has_ended(connection))
            .map(|((lease, _), _)| *lease)
            .collect();
        drop(waits);
        drop(watched);
        let Some(shared) = weak.upgrade() else { return };
        let mut inner = shared.inner.lock().unwrap_or_else(PoisonError::into_inner);
        let now = (shared.clock)();
        for lease in ended {
            if let Some(connection) = inner.connections.remove(&lease) {
                let _ = connection.shutdown(std::net::Shutdown::Both);
            }
            let told = inner.pool.gone(lease, now);
            tell(&mut inner, told, now);
        }
        let told = inner.pool.tick(now);
        tell(&mut inner, told, now);
    }
}

/// Whether a connection that polled ready has ended: closed, failed, or written to after its
/// line, which no asker does.
fn has_ended(connection: &UnixStream) -> bool {
    let mut byte = [0u8; 1];
    match (&*connection).read(&mut byte) {
        // Closed (0), or written to after its line (1): ended either way.
        Ok(0 | 1..) => true,
        Err(err) => err.kind() != std::io::ErrorKind::WouldBlock,
    }
}
