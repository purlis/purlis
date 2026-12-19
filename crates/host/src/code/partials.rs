// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What a send that was cut off brought** (#9353, ADR 0078 as amended 2026-12-16): a file per
//! send id in the host's partials folder, and in memory how long it is and the SHA-256 of it so
//! far, hashed as its bytes arrive, so that asking how much is held reads nothing back.
//!
//! **A partial lasts only as long as this host does**: what a host knows of one is in its memory,
//! and the folder is emptied as a host starts. It goes once its send is taken, at `code_drop`,
//! where no resume would mend the send (`no_room`, `too_large`, `missing_base`, bytes that are
//! not the ones named), [`KEPT_FOR`] after its last byte, once the runner's last chat ends, and
//! where a third send of its repository takes its place. A leave-out changed on the desktop is a
//! `code_drop` of the window's: the runner reads no such setting.
//!
//! **The folder is the host's own** (ADR 0067): made by this host, never through a link, and made
//! again where what stands there is not the one it made.

use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

use purlis_session_protocol::code::{BundleSha256, SendId};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::sync::watch;
use tokio::time::Instant;

/// How long a partial is kept after its last byte.
pub(crate) const KEPT_FOR: Duration = Duration::from_secs(24 * 60 * 60);

/// How often the partials past [`KEPT_FOR`] are looked for.
const SWEPT_EVERY: Duration = Duration::from_secs(10 * 60);

/// The most partials of one repository: a send ahead's and a start's, or two windows'.
const MOST_OF_A_REPOSITORY: usize = 2;

/// The partials of one host.
pub(crate) struct Partials {
    folder: PathBuf,
    held: Mutex<Held>,
    swept: AtomicBool,
}

#[derive(Default)]
struct Held {
    sends: HashMap<SendId, Arc<Partial>>,
    /// The folder as this host made it, by its device and inode.
    made: Option<(u64, u64)>,
}

/// One send's partial.
pub(crate) struct Partial {
    id: SendId,
    repo: PathBuf,
    file: PathBuf,
    so_far: Mutex<SoFar>,
    /// Told to the stream bringing it, which holds a receiver for as long as it does.
    stop: watch::Sender<bool>,
    dropped: AtomicBool,
}

struct SoFar {
    bytes: u64,
    hash: Sha256,
    written: Instant,
}

/// The one stream bringing a partial, held until it brings no more.
pub(crate) struct Receiving {
    partial: Arc<Partial>,
    file: File,
    stop: watch::Receiver<bool>,
}

/// Why a stream brought no more.
pub(crate) enum Cut {
    /// It ended, whole or not.
    Ended,
    /// It was told to stop: the window asked how much is held, or let go of the send.
    Stopped,
    /// It brought more than the send named.
    Longer,
    /// It broke.
    Read(std::io::Error),
    /// The partial could not be written.
    Write(std::io::Error),
}

fn lock<T>(held: &Mutex<T>) -> MutexGuard<'_, T> {
    held.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Partial {
    /// How many bytes it holds, and their SHA-256.
    pub(crate) fn so_far(&self) -> (u64, BundleSha256) {
        let so_far = lock(&self.so_far);
        (
            so_far.bytes,
            BundleSha256(so_far.hash.clone().finalize().into()),
        )
    }

    /// The repository it is a send of.
    pub(crate) fn repo(&self) -> &Path {
        &self.repo
    }

    pub(crate) fn file(&self) -> &Path {
        &self.file
    }

    /// Whether it was let go of while something still held it.
    pub(crate) fn is_dropped(&self) -> bool {
        self.dropped.load(Ordering::SeqCst)
    }

    /// Ends the stream bringing it, and waits until it brings no more.
    async fn stop(&self) {
        self.stop.send_replace(true);
        self.stop.closed().await;
    }

    /// Whether a stream or a take holds it, beyond the one reference its host keeps.
    fn in_use(self: &Arc<Self>) -> bool {
        Arc::strong_count(self) > 1
    }
}

impl Partials {
    /// The partials a host keeps in `folder`, which is emptied now: none survives a host start.
    pub(crate) fn kept_in(folder: PathBuf) -> Arc<Partials> {
        let partials = Arc::new(Partials {
            folder,
            held: Mutex::default(),
            swept: AtomicBool::new(false),
        });
        if let Err(why) = partials.ready(&mut lock(&partials.held)) {
            tracing::warn!(error = %why, "purlis: the folder for partial sends could not be made");
        }
        partials
    }

    /// Where the partials are.
    pub(crate) fn folder(&self) -> &Path {
        &self.folder
    }

    /// The folder, made by this host and still the one it made. What else stands there is
    /// cleared, a link itself and never what it names.
    fn ready(&self, held: &mut Held) -> std::io::Result<()> {
        if let Some(store) = self.folder.parent() {
            clear_unless_a_folder(store)?;
            make_private(store)?;
        }
        if held.made.is_some() && identity(&self.folder) == held.made {
            return Ok(());
        }
        clear_unless_a_folder(&self.folder)?;
        match std::fs::remove_dir_all(&self.folder) {
            Err(why) if why.kind() != std::io::ErrorKind::NotFound => return Err(why),
            _ => {}
        }
        held.sends.clear();
        make_private(&self.folder)?;
        held.made = identity(&self.folder);
        Ok(())
    }

    /// The partial held for `id`, once no stream brings it any more.
    pub(crate) async fn stopped(&self, id: SendId) -> Option<Arc<Partial>> {
        let partial = lock(&self.held).sends.get(&id).map(Arc::clone)?;
        partial.stop().await;
        Some(partial)
    }

    /// **Lets go of what is held of `id`**, ending the stream that brings it.
    pub(crate) async fn drop_send(&self, id: SendId) {
        if let Some(partial) = self.stopped(id).await {
            self.remove(&partial);
        }
    }

    /// Lets go of `partial`: whatever still holds it finds it dropped, and its file is removed
    /// unless another has taken its id.
    pub(crate) fn remove(&self, partial: &Arc<Partial>) {
        remove_from(&mut lock(&self.held), partial);
    }

    /// Lets go of every partial `goes` says, of those nothing holds.
    fn remove_idle(held: &mut Held, goes: impl Fn(&Partial) -> bool) {
        held.sends.retain(|_, partial| {
            let kept = partial.in_use() || !goes(partial);
            if !kept {
                let _ = std::fs::remove_file(&partial.file);
            }
            kept
        });
    }

    /// Lets go of every partial nothing is bringing or taking: the runner's last chat ended.
    pub(crate) fn drop_idle(&self) {
        Self::remove_idle(&mut lock(&self.held), |_| true);
    }

    fn sweep(&self) {
        Self::remove_idle(&mut lock(&self.held), |partial| {
            lock(&partial.so_far).written.elapsed() >= KEPT_FOR
        });
    }

    /// Looks for partials past their time on a timer, from the first one kept.
    fn sweep_on_a_timer(self: &Arc<Self>) {
        if self.swept.swap(true, Ordering::SeqCst) {
            return;
        }
        let partials: Weak<Partials> = Arc::downgrade(self);
        tokio::spawn(async move {
            let mut every = tokio::time::interval(SWEPT_EVERY);
            loop {
                every.tick().await;
                let Some(partials) = partials.upgrade() else {
                    return;
                };
                partials.sweep();
            }
        });
    }

    /// **The stream that brings `id` for the repository at `repo`**, from `from`, ending any
    /// other that does. With no `from` the send starts over. Refused with how many bytes are
    /// held where `from` is not that.
    pub(crate) async fn receiving(
        self: &Arc<Self>,
        id: SendId,
        repo: &Path,
        from: Option<u64>,
    ) -> Result<Receiving, Refused> {
        self.sweep_on_a_timer();
        // Waiting for a stream to stop is done without the lock, so another send of this id
        // may have got in first: what was waited for must still be what is held, with no
        // stream bringing it, or it is waited for again.
        let (mut held, before) = loop {
            let before = self.stopped(id).await;
            let held = lock(&self.held);
            let unchanged = match (&before, held.sends.get(&id)) {
                (Some(before), Some(kept)) => {
                    Arc::ptr_eq(before, kept) && kept.stop.receiver_count() == 0
                }
                (None, None) => true,
                _ => false,
            };
            if unchanged {
                break (held, before);
            }
        };
        let kept = match from {
            Some(from) => {
                let same = before.filter(|partial| partial.repo == repo);
                let bytes = same.as_ref().map_or(0, |partial| partial.so_far().0);
                if bytes != from {
                    return Err(Refused::Offset(bytes));
                }
                same
            }
            None => {
                if let Some(before) = before {
                    remove_from(&mut held, &before);
                }
                None
            }
        };
        self.ready(&mut held).map_err(Refused::Kept)?;
        // `ready` lets every partial go where the folder was not the one it made.
        let kept = kept.filter(|partial| {
            held.sends
                .get(&id)
                .is_some_and(|kept| Arc::ptr_eq(kept, partial))
        });
        let (partial, file) = match kept {
            Some(partial) => {
                let file = reopened(&partial.file, partial.so_far().0).map_err(Refused::Kept)?;
                (partial, file)
            }
            None => {
                // A send of another repository may have gone by this id.
                if let Some(other) = held.sends.get(&id).map(Arc::clone) {
                    remove_from(&mut held, &other);
                }
                make_room_for_one(&mut held, repo);
                let path = self.folder.join(id.to_string());
                let _ = std::fs::remove_file(&path);
                let file = OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&path)
                    .map_err(Refused::Kept)?;
                let partial = Arc::new(Partial {
                    id,
                    repo: repo.to_path_buf(),
                    file: path,
                    so_far: Mutex::new(SoFar {
                        bytes: 0,
                        hash: Sha256::new(),
                        written: Instant::now(),
                    }),
                    stop: watch::Sender::new(false),
                    dropped: AtomicBool::new(false),
                });
                held.sends.insert(id, Arc::clone(&partial));
                (partial, file)
            }
        };
        partial.stop.send_replace(false);
        let stop = partial.stop.subscribe();
        Ok(Receiving {
            partial,
            file,
            stop,
        })
    }
}

/// Why no stream may bring a partial.
pub(crate) enum Refused {
    /// It starts somewhere else than where the partial ends, which holds this many bytes.
    Offset(u64),
    /// The partial could not be kept.
    Kept(std::io::Error),
}

impl Receiving {
    pub(crate) fn partial(&self) -> &Arc<Partial> {
        &self.partial
    }

    /// Resolves once this stream is told to stop.
    pub(crate) async fn told_to_stop(&self) {
        let mut stop = self.stop.clone();
        let _ = stop.wait_for(|stop| *stop).await;
    }

    /// Writes what `input` brings, to `whole` bytes in all, until it ends or is told to stop.
    /// What was written is counted and hashed as it lands, so a send given up on at any await
    /// leaves the two as the file has them.
    pub(crate) async fn read<R: AsyncRead + Unpin>(&mut self, input: &mut R, whole: u64) -> Cut {
        let mut buffer = vec![0u8; 64 * 1024];
        loop {
            let read = tokio::select! {
                biased;
                _ = self.stop.wait_for(|stop| *stop) => return Cut::Stopped,
                read = input.read(&mut buffer) => read,
            };
            let read = match read {
                Ok(0) => return Cut::Ended,
                Ok(read) => read,
                Err(why) => return Cut::Read(why),
            };
            let mut so_far = lock(&self.partial.so_far);
            if so_far.bytes.saturating_add(read as u64) > whole {
                return Cut::Longer;
            }
            // Written at once, not on a task: nothing comes between the write and its count.
            if let Err(why) = self.file.write_all(&buffer[..read]) {
                return Cut::Write(why);
            }
            so_far.hash.update(&buffer[..read]);
            so_far.bytes += read as u64;
            so_far.written = Instant::now();
        }
    }
}

/// [`Partials::remove`], with the lock already held.
fn remove_from(held: &mut Held, partial: &Arc<Partial>) {
    partial.dropped.store(true, Ordering::SeqCst);
    if held
        .sends
        .get(&partial.id)
        .is_some_and(|kept| Arc::ptr_eq(kept, partial))
    {
        held.sends.remove(&partial.id);
        let _ = std::fs::remove_file(&partial.file);
    }
}

/// Removes the oldest partials of `repo` nothing holds, until one more may be kept of it.
fn make_room_for_one(held: &mut Held, repo: &Path) {
    loop {
        let of_it = || held.sends.values().filter(|partial| partial.repo == repo);
        if of_it().count() < MOST_OF_A_REPOSITORY {
            return;
        }
        let Some(oldest) = of_it()
            .filter(|partial| !partial.in_use())
            .min_by_key(|partial| lock(&partial.so_far).written)
            .map(|partial| partial.id)
        else {
            return;
        };
        if let Some(gone) = held.sends.remove(&oldest) {
            let _ = std::fs::remove_file(&gone.file);
        }
    }
}

/// The file of a partial, cut to the `bytes` counted of it and ready for the next.
fn reopened(path: &Path, bytes: u64) -> std::io::Result<File> {
    if !std::fs::symlink_metadata(path)?.is_file() {
        return Err(std::io::Error::other("the partial is not a file any more"));
    }
    let mut file = OpenOptions::new().write(true).open(path)?;
    file.set_len(bytes)?;
    file.seek(SeekFrom::Start(bytes))?;
    Ok(file)
}

/// Removes a link or a file standing where a folder of the host's goes.
fn clear_unless_a_folder(path: &Path) -> std::io::Result<()> {
    match std::fs::symlink_metadata(path) {
        Ok(there) if !there.is_dir() => std::fs::remove_file(path),
        _ => Ok(()),
    }
}

/// The folder at `path`, made if it is not, for this user alone.
fn make_private(path: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// The folder at `path` by its device and inode, where it is a folder and not a link to one.
fn identity(path: &Path) -> Option<(u64, u64)> {
    let there = std::fs::symlink_metadata(path).ok()?;
    if !there.is_dir() {
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Some((there.dev(), there.ino()))
    }
    #[cfg(not(unix))]
    {
        Some((0, 0))
    }
}
