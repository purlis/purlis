// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A pool's one SSH forward** (D-6257-1, ADR 0123 §8): `ssh -T -L` held for as long as the pool
//! is in use, its local socket in `<data>/engine-links/<pool>/`, its pinned `known_hosts` in a run
//! folder of its own under `<data>/docker-settings/`, both removed when it ends.
//!
//! **One process holds it** ([`hold`]): the one that holds `held.lock` in the pool's folder. A
//! second process (`purlis pool …` while the window holds the forward) uses the socket that
//! process keeps rather than opening a forward over it, and takes it over once that process
//! has let go. **A forward that dropped is opened again** by the next [`hold`], before anything
//! links over it, and ssh checks the pinned key as it does.
//!
//! **The lock never outlives the forward** (ADR 0123, amended 2026-11-17): the holder lets go of
//! its socket and its lock the moment its ssh ends ([`watch`]), not when it next looks at the
//! pool, which it may never do. And a second process uses a forward another holds only while its
//! socket answers: a lock held over a socket nothing answers is waited out, and the forward
//! opened anew once it is let go.
//!
//! **A forward is used only for the way it was opened** (#10265): its address, its key file and the
//! pinned key, which the holder writes in the lock's file ([`Opening::way`]). A pool reached
//! another way since is never handed the forward to where it was: this process opens its own
//! again, and one another process holds is asked for in a file beside it ([`WANTED`]), at which
//! its holder's [`watch`] lets go.
//!
//! **It ends with the process holding it**: the window ends every forward as it quits, one still
//! being opened too ([`let_go_of_all`]), and a process that goes any other way closes the pipe its
//! forward's session waits on, which ends the whole connection there ([`super::HELD_BY`]).

use std::collections::BTreeMap;
use std::io::{Read as _, Seek as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::{FORWARD_WITHIN, HELD, HostKey, Route};

/// **One running forward.** Ending it (dropping it) ends ssh and removes its socket.
pub struct Forward {
    /// Its ssh, its socket and its lock, let go of together.
    lease: Arc<Mutex<Lease>>,
    /// The process id of its ssh.
    pid: u32,
    /// purlis's end of the pipe the forward's session waits on ([`super::HELD_BY`]): closed as
    /// this process goes, which ends the forward.
    _held_by: Option<std::process::ChildStdin>,
    socket: PathBuf,
    /// The run folder its pinned `known_hosts` is in, removed with it.
    _settings: crate::dockerpool::settings::RunFolder,
    /// What ssh said, kept to be shown where it ends.
    said: Arc<Mutex<String>>,
}

/// How a pool's forward is held.
pub enum Held {
    /// By this process.
    Own(Forward),
    /// By another process of this user's, which keeps the socket.
    Shared(PathBuf),
}

impl Held {
    /// The local socket.
    #[must_use]
    pub fn socket(&self) -> &Path {
        match self {
            Held::Own(forward) => &forward.socket,
            Held::Shared(socket) => socket,
        }
    }
}

/// What a forward is opened from.
pub struct Opening<'a> {
    pub ssh: &'a Path,
    pub route: &'a Route,
    pub pool: &'a str,
    pub key: &'a HostKey,
    /// `<data>/engine-links`.
    pub engine_links: &'a Path,
    /// `<data>/docker-settings`.
    pub settings_in: &'a Path,
}

impl Opening<'_> {
    /// **The way it forwards**, as the lock's file says it: another address, key file or pinned
    /// key is another way.
    fn way(&self) -> String {
        format!(
            "{}\n{}\n{}\n",
            self.route.spelled(),
            self.route
                .identity()
                .map(|file| file.display().to_string())
                .unwrap_or_default(),
            self.key.fingerprint()
        )
    }
}

/// Whether `said`, a lock's file or what is asked of its holder, says no other way than `way`. An
/// empty lock is one a purlis from before #10265 holds, or one being written: neither says another.
fn forwards(said: &Path, way: &str) -> bool {
    std::fs::read_to_string(said).map_or(true, |said| said.is_empty() || said == way)
}

/// Beside the lock: the way another process reaches the pool by now, which a holder forwarding
/// another lets go for. The next holder removes it.
const WANTED: &str = "wanted";

/// Writes `way`, the one this holder forwards, in its lock's file.
fn say_way(mut file: &std::fs::File, way: &str) -> std::io::Result<()> {
    file.set_len(0)?;
    file.seek(std::io::SeekFrom::Start(0))?;
    file.write_all(way.as_bytes())
}

/// **What a running forward holds**: its ssh, its socket and the pool's lock, let go of together
/// and once, so the lock is never held over a socket nothing answers.
struct Lease {
    child: Child,
    socket: PathBuf,
    /// The lock that says this process holds the pool's forward; `None` once let go.
    held: Option<std::fs::File>,
    /// The way it forwards ([`Opening::way`]).
    way: String,
}

impl Lease {
    /// Whether another process asks for another way than this one ([`WANTED`]).
    fn moved(&self) -> bool {
        self.socket
            .parent()
            .is_some_and(|folder| !forwards(&folder.join(WANTED), &self.way))
    }

    /// Whether its ssh has ended.
    fn ended(&mut self) -> bool {
        !matches!(self.child.try_wait(), Ok(None))
    }

    /// Ends ssh, removes the socket, then lets go of the lock: in that order, so another process
    /// that takes the lock next never has its own socket removed by this one.
    fn let_go(&mut self) {
        let Some(held) = self.held.take() else {
            return;
        };
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_file(&self.socket);
        drop(held);
    }
}

/// How often a forward's watch asks whether its ssh has ended.
const WATCHED_EVERY: Duration = Duration::from_millis(200);

/// **Lets go of a forward the moment its ssh ends** (ADR 0123, amended 2026-11-17), from a thread
/// of its own: the process holding it may not look at the pool again for hours, and another
/// process of the person's waits on its lock meanwhile. The same where that process asks for
/// another way than the one it forwards (#10265). Ends with the forward.
fn watch(lease: &Arc<Mutex<Lease>>) {
    let lease = Arc::downgrade(lease);
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(WATCHED_EVERY);
            let Some(lease) = lease.upgrade() else {
                return;
            };
            let mut lease = lease
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if lease.held.is_none() {
                return;
            }
            if lease.ended() || lease.moved() {
                lease.let_go();
                return;
            }
        }
    });
}

impl Forward {
    fn lease(&self) -> std::sync::MutexGuard<'_, Lease> {
        self.lease
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// **Whether it still forwards**: ssh is running, it still holds the lock, and its socket is
    /// there.
    pub fn alive(&mut self) -> bool {
        let mut lease = self.lease();
        lease.held.is_some() && !lease.ended() && std::fs::symlink_metadata(&self.socket).is_ok()
    }

    /// The local socket.
    #[must_use]
    pub fn socket(&self) -> &Path {
        &self.socket
    }

    /// The process id of the ssh holding it.
    #[must_use]
    pub fn ssh(&self) -> u32 {
        self.pid
    }
}

impl Drop for Forward {
    fn drop(&mut self) {
        self.lease().let_go();
    }
}

/// **Every ssh this process forwards with, from its first moment**: what [`let_go_of_all`] ends
/// without waiting for a forward that is still being opened, whose pool's slot is held until then.
struct Running {
    /// How many times every forward was let go of. An opening begun before the last of them starts
    /// no ssh after it.
    ended: u64,
    leases: Vec<std::sync::Weak<Mutex<Lease>>>,
}

static RUNNING: Mutex<Running> = Mutex::new(Running {
    ended: 0,
    leases: Vec::new(),
});

fn running() -> std::sync::MutexGuard<'static, Running> {
    RUNNING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// How many times every forward was let go of. The lock is let go of as it answers: [`opened`] takes
/// it again.
fn times_ended() -> u64 {
    running().ended
}

/// **Opens pool `pool`'s forward**, or answers the one another process holds. Refused, with what
/// ssh said, where ssh ends before its socket is made: a machine that presents another key than
/// the pinned one is refused by ssh itself.
pub fn open(from: &Opening<'_>) -> Result<Held, String> {
    let begun = times_ended();
    open_begun(from, begun)
}

/// [`open`], begun when every forward had been let go of `begun` times.
fn open_begun(from: &Opening<'_>, begun: u64) -> Result<Held, String> {
    purlis_session_protocol::steps::begin_in(
        purlis_session_protocol::steps::Name::SshForwardOpen,
        from.pool,
    )
    .ended(opened(from, begun))
}

fn opened(from: &Opening<'_>, begun: u64) -> Result<Held, String> {
    let socket = super::socket_of(from.engine_links, from.pool)?;
    let folder = socket
        .parent()
        .ok_or_else(|| "the forward's socket has no folder".to_owned())?;
    for at in [from.engine_links, folder] {
        purlis_same_user::PrivateDirectory::open(at)
            .map_err(|why| format!("purlis could not make {}: {why}", at.display()))?;
    }
    let held = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(folder.join(HELD))
        .map_err(|why| format!("purlis could not hold {}: {why}", folder.display()))?;
    let way = from.way();
    if let Taken::Shared = taken(&held, &socket, from.pool, folder, &way)? {
        return Ok(Held::Shared(socket));
    }
    let _ = std::fs::remove_file(folder.join(WANTED));
    say_way(&held, &way)
        .map_err(|why| format!("purlis could not hold {}: {why}", folder.display()))?;
    // What the person's settings add that would ride on it is refused before ssh runs.
    super::connect::resolve(from.ssh, from.route)
        .map_err(|finding| crate::poolsetup::connect_said(&finding))?;
    let settings =
        crate::dockerpool::settings::run_folder(from.settings_in).map_err(|why| why.0)?;
    let known_hosts = settings
        .keep(
            "known_hosts",
            super::known_hosts(from.pool, from.key).as_bytes(),
        )
        .map_err(|why| format!("purlis could not write the pinned host key: {why}"))?;
    let args = super::forward_args(from.route, from.pool, &known_hosts, &socket)?;
    let mut command = std::process::Command::new(from.ssh);
    command
        .args(&args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    // Started and listed under one lock, so none starts unseen as every forward is let go of.
    let mut listed = running();
    if listed.ended != begun {
        return Err("purlis let go of its connections as this one was being opened".to_owned());
    }
    let mut child = crate::forklock::spawn(&mut command)
        .map_err(|why| format!("{} could not be run: {why}", from.ssh.display()))?;
    let held_by = child.stdin.take();
    let its_words = child.stderr.take();
    let pid = child.id();
    let lease = Arc::new(Mutex::new(Lease {
        child,
        socket: socket.clone(),
        held: Some(held),
        way,
    }));
    listed.leases.retain(|one| one.strong_count() > 0);
    listed.leases.push(Arc::downgrade(&lease));
    drop(listed);
    let said = Arc::new(Mutex::new(String::new()));
    if let Some(mut stderr) = its_words {
        let said = Arc::clone(&said);
        std::thread::spawn(move || {
            let mut buffer = [0u8; 1024];
            while let Ok(read) = stderr.read(&mut buffer) {
                if read == 0 {
                    break;
                }
                if let Ok(mut kept) = said.lock()
                    && kept.len() < 16 * 1024
                {
                    kept.push_str(&String::from_utf8_lossy(&buffer[..read]));
                }
            }
        });
    }
    let forward = Forward {
        lease,
        pid,
        _held_by: held_by,
        socket: socket.clone(),
        _settings: settings,
        said,
    };
    let waited = wait_for(&socket, FORWARD_WITHIN, &mut || {
        Ok(!forward.lease().ended())
    });
    match waited {
        Ok(()) => {
            watch(&forward.lease);
            Ok(Held::Own(forward))
        }
        Err(why) => {
            // Its stderr is read to its end once ssh has ended.
            forward.lease().let_go();
            std::thread::sleep(Duration::from_millis(50));
            let said = forward
                .said
                .lock()
                .map(|said| crate::shown::short(&crate::shown::without_userinfo(said.trim())))
                .unwrap_or_default();
            Err(if said.is_empty() {
                why
            } else {
                format!("{why}: ssh said: {said}")
            })
        }
    }
}

/// Waits up to `within` for something to answer on `socket`, while `going` says the forward
/// still runs.
fn wait_for(
    socket: &Path,
    within: Duration,
    going: &mut dyn FnMut() -> Result<bool, String>,
) -> Result<(), String> {
    let until = Instant::now() + within;
    loop {
        if answers(socket) {
            return Ok(());
        }
        if !going()? {
            return Err("ssh ended before the forward was open".to_owned());
        }
        if Instant::now() >= until {
            return Err(format!(
                "the forward didn't open within {} seconds. {}",
                within.as_secs(),
                super::APPROVE_IT
            ));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// What [`taken`] found.
enum Taken {
    /// This process holds the pool's lock now.
    Held,
    /// Another holds it, and its socket answers.
    Shared,
}

/// How long a lock held over a socket nothing answers is waited out: a holder whose ssh ended lets
/// go within [`WATCHED_EVERY`]. Short, since the wait holds the pool's forward, which its other
/// links wait on.
const LET_GO_WITHIN: Duration = Duration::from_secs(2);

/// **Takes the pool's lock, or answers that another process's forward is to be used**. A holder
/// with no socket yet is still opening it, and is waited for up to [`FORWARD_WITHIN`]. A lock held
/// over a socket nothing answers is the forward of a process whose ssh ended and that has not let
/// go yet: waited out up to [`LET_GO_WITHIN`], and refused after that. One that forwards another
/// way than `way` is asked to let go, and waited out the same.
fn taken(
    held: &std::fs::File,
    socket: &Path,
    pool: &str,
    folder: &Path,
    way: &str,
) -> Result<Taken, String> {
    let lock = folder.join(HELD);
    let until = Instant::now() + FORWARD_WITHIN;
    let mut silent_since = None;
    // The way of the holder waited on: another holder's wait begins anew.
    let mut holds = None;
    loop {
        match held.try_lock() {
            Ok(()) => return Ok(Taken::Held),
            // Asked first: a holder has written its way before its socket answers.
            Err(std::fs::TryLockError::WouldBlock) if answers(socket) && forwards(&lock, way) => {
                return Ok(Taken::Shared);
            }
            Err(std::fs::TryLockError::WouldBlock) => {
                let now = std::fs::read_to_string(&lock).unwrap_or_default();
                if holds.as_ref() != Some(&now) {
                    silent_since = None;
                    holds = Some(now);
                }
                // Asked again of each holder: the one before it took the asking away with it.
                let wanted = folder.join(WANTED);
                if !forwards(&lock, way)
                    && std::fs::read_to_string(&wanted).ok().as_deref() != Some(way)
                {
                    std::fs::write(&wanted, way).map_err(|why| {
                        format!("purlis could not ask for {}: {why}", folder.display())
                    })?;
                }
                if std::fs::symlink_metadata(socket).is_ok() {
                    let since = *silent_since.get_or_insert_with(Instant::now);
                    if since.elapsed() >= LET_GO_WITHIN {
                        return Err(format!(
                            "purlis could not reach pool {pool}: another purlis process holds its \
                             connection to that machine, and it can't be used. Quit that \
                             process, or the purlis window, and try again"
                        ));
                    }
                }
            }
            Err(std::fs::TryLockError::Error(why)) => {
                return Err(format!("purlis could not hold {}: {why}", folder.display()));
            }
        }
        if Instant::now() >= until {
            return Err(format!(
                "the forward didn't open within {} seconds",
                FORWARD_WITHIN.as_secs()
            ));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// **Whether something answers on `socket`**: an ssh still forwarding listens there; the file a
/// killed one left does not. Each ask is a connection ssh carries to the engine as a channel of
/// its own, closed at once.
fn answers(socket: &Path) -> bool {
    std::os::unix::net::UnixStream::connect(socket).is_ok()
}

/// **Whether another process holds the forward at `socket` and it still forwards.**
fn shared_alive(socket: &Path) -> bool {
    another_holds(socket) && answers(socket)
}

/// One pool's forward, where this process holds one: locked alone while it is looked at or
/// opened, so a forward slow to open holds up no other pool's (#7862, T6 Q7).
type Slot = Arc<Mutex<Option<Held>>>;

/// The forwards this process holds, by pool, each behind a lock of its own. The table's own lock
/// is held only to find a pool's: never while a forward is opened. A pool's entry is kept once
/// made, emptied as its forward is let go of, so a forward opened while another thread lets go of
/// every one is never held where no look finds it.
static HELD_HERE: Mutex<BTreeMap<String, Slot>> = Mutex::new(BTreeMap::new());

/// Pool `pool`'s slot, made where it has none.
fn slot_of(pool: &str) -> Slot {
    Arc::clone(
        HELD_HERE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .entry(pool.to_owned())
            .or_default(),
    )
}

/// Pool `pool`'s slot, where it has one.
fn slot_held(pool: &str) -> Option<Slot> {
    HELD_HERE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(pool)
        .cloned()
}

fn locked(slot: &Slot) -> std::sync::MutexGuard<'_, Option<Held>> {
    slot.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// **Pool `pool`'s forward, opened where it isn't, or opened again where it dropped**: the
/// socket each run of `docker` for the pool is pointed at.
pub fn hold(from: &Opening<'_>) -> Result<PathBuf, String> {
    hold_noting(from).map(|(socket, _)| socket)
}

/// [`hold`], and whether it opened the forward now (it was not held, or it had dropped).
pub fn hold_noting(from: &Opening<'_>) -> Result<(PathBuf, bool), String> {
    // Before the slot is waited for: one that waits behind an opening every forward was let go of in
    // starts no ssh after it.
    let begun = times_ended();
    let slot = slot_of(from.pool);
    let mut held = locked(&slot);
    if let Some(kept) = held.as_mut() {
        let alive = match kept {
            Held::Own(forward) => forward.alive() && forward.lease().way == from.way(),
            // Another process's: still holding while it holds the lock and its socket answers.
            Held::Shared(socket) => {
                shared_alive(socket)
                    && socket
                        .parent()
                        .is_some_and(|folder| forwards(&folder.join(HELD), &from.way()))
            }
        };
        if alive {
            return Ok((kept.socket().to_path_buf(), false));
        }
        *held = None;
    }
    let opened = open_begun(from, begun)?;
    let socket = opened.socket().to_path_buf();
    *held = Some(opened);
    OPENINGS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(from.pool.to_owned(), next_opening());
    Ok((socket, true))
}

/// The number of each pool's forward as this process last opened it: each opening takes a new
/// one, the first and every one after a drop alike, whoever's forward it replaced.
static OPENINGS: Mutex<BTreeMap<String, u64>> = Mutex::new(BTreeMap::new());

fn next_opening() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// **Which opening of pool `pool`'s forward this process holds**, where it holds one: what a
/// check made over the forward is kept against, so it holds for as long as that forward does
/// and no longer (#7866). A forward let go of answers none; one opened again answers its new
/// number. One that has dropped keeps its number until the next [`hold_noting`] finds it gone
/// and opens it again, and that hold is what every check of the pool's engine is asked after.
#[must_use]
pub fn opening_of(pool: &str) -> Option<u64> {
    let slot = slot_held(pool)?;
    let held = locked(&slot);
    held.as_ref()?;
    OPENINGS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(pool)
        .copied()
}

/// Whether another process holds the lock beside `socket`.
fn another_holds(socket: &Path) -> bool {
    let Some(folder) = socket.parent() else {
        return false;
    };
    let Ok(file) = std::fs::File::open(folder.join(HELD)) else {
        return false;
    };
    matches!(file.try_lock(), Err(std::fs::TryLockError::WouldBlock))
}

/// **Whether pool `pool`'s forward, held by this process, has dropped** since it was opened: what
/// a link's liveness reads before it relinks (ADR 0123 §8).
pub fn dropped(pool: &str) -> bool {
    let Some(slot) = slot_held(pool) else {
        return false;
    };
    let mut held = locked(&slot);
    match held.as_mut() {
        Some(Held::Own(forward)) => !forward.alive(),
        Some(Held::Shared(socket)) => !shared_alive(socket),
        None => false,
    }
}

/// **Ends pool `pool`'s forward, where this process holds it**: as the pool is removed, or its
/// pin changes.
pub fn let_go(pool: &str) {
    if let Some(slot) = slot_held(pool) {
        let gone = locked(&slot).take();
        drop(gone);
    }
}

/// **The process id of the ssh holding pool `pool`'s forward**, where this process holds it.
#[must_use]
pub fn ssh_of(pool: &str) -> Option<u32> {
    let slot = slot_held(pool)?;
    let held = locked(&slot);
    match held.as_ref() {
        // Not one whose ssh has ended and that has let go: its id may be another process's now.
        Some(Held::Own(forward)) if forward.lease().held.is_some() => Some(forward.ssh()),
        _ => None,
    }
}

/// **Ends every forward this process holds**, at once: what the window does as it quits, so none
/// is left to its session's own ending ([`super::HELD_BY`]). Held in a static, a forward is
/// otherwise never dropped.
///
/// **It waits for none that is still being opened**, which may be waiting on the person to approve
/// a sign-in ([`FORWARD_WITHIN`]): its ssh is ended all the same, and one not started yet never
/// starts.
pub fn let_go_of_all() {
    let leases = {
        let mut running = running();
        running.ended += 1;
        std::mem::take(&mut running.leases)
    };
    let all: Vec<Slot> = HELD_HERE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .values()
        .cloned()
        .collect();
    for slot in all {
        // Held by an opening, or for a moment by a look at it: its ssh is ended below.
        let gone = match slot.try_lock() {
            Ok(mut held) => held.take(),
            Err(std::sync::TryLockError::Poisoned(held)) => held.into_inner().take(),
            Err(std::sync::TryLockError::WouldBlock) => None,
        };
        drop(gone);
    }
    for lease in leases.iter().filter_map(std::sync::Weak::upgrade) {
        lease
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .let_go();
    }
}

#[cfg(test)]
mod tests;
