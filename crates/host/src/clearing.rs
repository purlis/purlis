// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What this host tells whoever clears its chats' build outputs** (#10748, ADR 0078), with no
//! desktop linked: which chats ended, who is open now, and a hold that keeps a chat from
//! starting while one folder's build outputs are moved away. What is cleared, and when, is the
//! binary's ([`Clears`]), built on the core, so this crate links none of it.
//!
//! - **The chats it knows** are kept in [`KNOWN_CHATS`], in the host's own folder beside the host
//!   record, which is emptied at a clean end and so cannot say which chats ended. One JSON object
//!   a line: `{"chat":…,"project_path":…,"cwd":…}` for a chat started here, with `"ended":true`
//!   once its desktop closed it, as it does when the chat's task ends. A quit, a hibernation and
//!   a crash end no chat. Only the chats of the projects this host keeps for its desktop are
//!   noted. The file is written whole and renamed over the last one; a line whose folder is gone
//!   goes, and so does an ended chat's where a later one ended in the same folder. **One that
//!   cannot be read, or holds a line that cannot, says nothing**: every chat of it then counts as
//!   open, as does a chat it never held.
//! - **The hold** ([`Holds`]): a chat that is starting and a clearing never overlap in one
//!   folder. A clearing that finds a chat starting there is refused, and a chat that starts there
//!   while the outputs are moved waits for that, never for their deletion.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use purlis_session_protocol::session::{DiskHeld, FetchedFolder, FolderCameTo, Holder};

use crate::makingroom::Short;

/// The file of the chats this host knows, in its own folder.
pub const KNOWN_CHATS: &str = "chats.jsonl";

/// **Clears the build outputs of this host's chats**, the binary's, built on the core.
pub trait Clears: Send + Sync + 'static {
    /// One look, on a thread of its own: what may go now goes. Answers how long until the next.
    fn look(&self, host: &dyn ChatsHere) -> Duration;

    /// **What becomes of the branch folder `asked` names in the project at `project`**, whose work
    /// its desktop says it has fetched (1.141, #10328): the binary judges it, on its own disk, and
    /// removes it or says what keeps it. One that removes none keeps every folder.
    fn fetched(&self, host: &dyn ChatsHere, project: &Path, asked: &FetchedFolder) -> FolderCameTo {
        let _ = (host, project);
        FolderCameTo::Kept {
            folder: asked.folder.clone().unwrap_or_default(),
            why: "this runner removes no folders".into(),
        }
    }

    /// **Whether the disk that holds `projects` is short of room** for `needs` more bytes (#10752):
    /// below its floor, or with fewer free. `None` where it is not, or its free space cannot be
    /// read.
    fn short(&self, projects: &Path, needs: u64) -> Option<Short> {
        let _ = (projects, needs);
        None
    }

    /// **Clears what may go to make room for `needs` bytes**, by the same rule as a look and never
    /// beside one, then waits at most `within` for that space to come free.
    fn make_room(&self, host: &dyn ChatsHere, needs: u64, within: Duration) {
        let _ = (host, needs, within);
    }

    /// **What holds the disk of `projects`**, by kind and size, each kind that could be measured.
    /// It answers at once: `None` while that is being measured, which this starts.
    fn holders(&self, projects: &Path) -> Option<Vec<Holder>> {
        let _ = projects;
        Some(Vec::new())
    }

    /// **How full the disk of `projects` is, and what holds it** (#10756), its build outputs beside
    /// the branch folders they are in. It answers at once, whatever is not known left out, and
    /// starts measuring what holds it only where `measure` says so and it was not measured lately.
    fn disk_held(&self, projects: &Path, measure: bool) -> DiskHeld {
        let _ = (projects, measure);
        DiskHeld::default()
    }
}

/// **What a clearing asks of the host.**
pub trait ChatsHere: Sync {
    /// Where the host keeps its desktop's projects, each in a folder named by its id; `None`
    /// where it keeps none, and nothing is cleared.
    fn projects(&self) -> Option<PathBuf>;
    /// The chats it knows, ended ones and others ([`KNOWN_CHATS`]).
    fn known(&self) -> Vec<KnownChat>;
    /// Who is open in the project at `project` now.
    fn open(&self, project: &Path) -> Vec<OpenHere>;
    /// **Who was closed there and may still write** (#10328): a chat leaves [`ChatsHere::open`] as
    /// it is closed, before its program has gone. Asked after `open`, so one closed between the
    /// two is in one of them.
    fn leaving(&self, project: &Path) -> Vec<OpenHere> {
        let _ = project;
        Vec::new()
    }
    /// **Waits for those of [`ChatsHere::leaving`] in the project to go**, for as long as this host
    /// gives a program to end. One that has not by then is still listed.
    fn wait_for_the_leaving(&self, project: &Path) {
        let _ = project;
    }
    /// **Keeps a chat from starting in `folder`** until what it answers is dropped. `None` where
    /// a chat is starting there, or may be, or the host is ending: nothing is cleared.
    fn hold(&self, folder: &Path) -> Option<Box<dyn Send>>;
}

/// A chat this host started, as it is kept. A line with a key this build does not know cannot be
/// read: the key may say that the chat goes on.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KnownChat {
    /// Its program's id here.
    pub chat: String,
    /// Where its project is on this machine.
    pub project_path: PathBuf,
    /// Where it started.
    pub cwd: PathBuf,
    /// Whether its desktop closed it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ended: bool,
}

/// A chat, or a shell, that is open here now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenHere {
    /// Its chat's stable id, where its start named it.
    pub id: Option<String>,
    pub number: u32,
    /// Where it started, where that is known.
    pub cwd: Option<PathBuf>,
    /// Whether it holds a build slot, or waits for one.
    pub builds: bool,
    /// How long it has been open in this host.
    pub open_for: Duration,
}

/// **A runner's home while no host runs in it** (#10754): what a clearing asks in place of the
/// host that stopped. Nobody is open there, and nobody can start, for whoever clears it keeps the
/// runner stopped. The chats are the ones its hosts kept ([`KNOWN_CHATS`]), each ended only where
/// every host that knew it says so. **Where one of those files cannot be read, a chat may stand
/// anywhere**, so nothing is cleared, however low the disk.
pub struct NobodyHere {
    projects: Option<PathBuf>,
    known: Option<Vec<KnownChat>>,
}

impl NobodyHere {
    /// The home that keeps its projects in `projects`, and each version's host its own folder in
    /// `hosts`: `None` where which those are could not be read.
    pub fn in_a_home(projects: Option<PathBuf>, hosts: Option<&[PathBuf]>) -> NobodyHere {
        let known = hosts.and_then(|hosts| {
            let mut all: Vec<KnownChat> = Vec::new();
            for host in hosts {
                let path = host.join(KNOWN_CHATS);
                let read = read_known(&path)
                    .inspect_err(|why| {
                        crate::say(&format!(
                            "the chats this home knows could not be read from {} ({why}), so no \
                             build output is cleared",
                            path.display()
                        ));
                    })
                    .ok()?;
                for chat in read {
                    match all.iter_mut().find(|one| one.chat == chat.chat) {
                        Some(one) if one.ended => *one = chat,
                        Some(_) => {}
                        None => all.push(chat),
                    }
                }
            }
            Some(all)
        });
        NobodyHere { projects, known }
    }
}

impl ChatsHere for NobodyHere {
    fn projects(&self) -> Option<PathBuf> {
        self.projects.clone()
    }

    fn known(&self) -> Vec<KnownChat> {
        self.known.clone().unwrap_or_default()
    }

    fn open(&self, _: &Path) -> Vec<OpenHere> {
        if self.known.is_some() {
            return Vec::new();
        }
        // One that may stand in any folder.
        vec![OpenHere {
            id: None,
            number: 0,
            cwd: None,
            builds: false,
            open_for: Duration::ZERO,
        }]
    }

    fn hold(&self, _: &Path) -> Option<Box<dyn Send>> {
        Some(Box::new(()))
    }
}

/// The chats kept in the file at `path`: none where there is no such file, and an error where a
/// line of it is not one.
fn read_known(path: &Path) -> std::io::Result<Vec<KnownChat>> {
    let bytes = match crate::hostrecord::read_private_bytes(path) {
        Ok(bytes) => bytes,
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(why) => return Err(why),
    };
    bytes
        .split(|byte| *byte == b'\n')
        .filter(|line| !line.is_empty())
        .map(|line| serde_json::from_slice(line).map_err(std::io::Error::other))
        .collect()
}

/// How many ended chats are kept of one folder: enough to know the one whose claim is on it.
const ENDED_A_FOLDER: usize = 16;

/// The chats this host knows, and the file they are kept in.
pub(crate) struct KnownChats {
    path: PathBuf,
    chats: Mutex<Option<Vec<KnownChat>>>,
}

impl KnownChats {
    /// Those kept in `folder`, the host's own, read as they are first asked for.
    pub(crate) fn in_folder(folder: &Path) -> KnownChats {
        KnownChats {
            path: folder.join(KNOWN_CHATS),
            chats: Mutex::new(None),
        }
    }

    pub(crate) fn all(&self) -> Vec<KnownChat> {
        self.with(|chats| chats.clone())
    }

    /// `chat` started in `cwd`: it is open, whatever was known of it before.
    pub(crate) fn started(&self, chat: &str, project_path: &Path, cwd: &Path) {
        self.with(|chats| {
            chats.retain(|one| one.chat != chat);
            chats.push(KnownChat {
                chat: chat.to_owned(),
                project_path: project_path.to_owned(),
                cwd: cwd.to_owned(),
                ended: false,
            });
            self.write(chats);
        });
    }

    /// `chat` was closed. One it does not know is not noted.
    pub(crate) fn closed(&self, chat: &str) {
        self.with(|chats| {
            let Some(at) = chats.iter().position(|one| one.chat == chat && !one.ended) else {
                return;
            };
            let mut ended = chats.remove(at);
            ended.ended = true;
            // The latest of a folder, so the chat that claimed it is among them.
            let there = |one: &KnownChat| one.ended && one.cwd == ended.cwd;
            let mut over =
                (chats.iter().filter(|one| there(one)).count() + 1).saturating_sub(ENDED_A_FOLDER);
            chats.retain(|one| {
                let goes = over > 0 && there(one);
                over -= usize::from(goes);
                !goes
            });
            chats.push(ended);
            self.write(chats);
        });
    }

    fn with<T>(&self, then: impl FnOnce(&mut Vec<KnownChat>) -> T) -> T {
        let mut chats = lock(&self.chats);
        then(chats.get_or_insert_with(|| self.read()))
    }

    fn read(&self) -> Vec<KnownChat> {
        match read_known(&self.path) {
            Ok(chats) => chats,
            Err(why) => {
                crate::say(&format!(
                    "the chats this host knows could not be read from {} ({why}); each counts as \
                     open, so its build outputs go only when the disk is low",
                    self.path.display()
                ));
                Vec::new()
            }
        }
    }

    /// The whole file, each time: a write that fails is made good by the next.
    fn write(&self, chats: &mut Vec<KnownChat>) {
        chats.retain(|one| {
            !matches!(one.cwd.symlink_metadata(),
                Err(why) if why.kind() == std::io::ErrorKind::NotFound)
        });
        let mut whole = Vec::new();
        let written = chats
            .iter()
            .try_for_each(|one| {
                serde_json::to_writer(&mut whole, one)?;
                whole.push(b'\n');
                Ok(())
            })
            .and_then(|()| {
                let folder = self
                    .path
                    .parent()
                    .ok_or_else(|| std::io::Error::other("it has no folder"))?;
                purlis_same_user::PrivateDirectory::open(folder)?.replace_file(KNOWN_CHATS, &whole)
            });
        if let Err(why) = written {
            crate::say(&format!(
                "the chats this host knows could not be written to {} ({why})",
                self.path.display()
            ));
        }
    }
}

fn lock<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

/// **The chats starting now and the folders being cleared**: never both in one folder.
#[derive(Default)]
pub(crate) struct Holds {
    now: Mutex<Now>,
    /// Told as a clearing lets go of its folder.
    let_go: tokio::sync::Notify,
}

#[derive(Default)]
struct Now {
    last: u64,
    /// Where each chat that is starting will stand, or somewhere below it.
    starting: Vec<(u64, PathBuf)>,
    clearing: Vec<(u64, PathBuf)>,
    /// Where each chat whose start waits for room is to stand.
    waiting: Vec<(u64, PathBuf)>,
}

impl Now {
    fn next(&mut self) -> u64 {
        self.last = self.last.wrapping_add(1);
        self.last
    }
}

/// One entry of [`Holds`], gone as this is dropped.
pub(crate) struct Hold {
    of: Arc<Holds>,
    id: u64,
}

impl Drop for Hold {
    fn drop(&mut self) {
        let mut now = lock(&self.of.now);
        now.starting.retain(|(id, _)| *id != self.id);
        now.clearing.retain(|(id, _)| *id != self.id);
        now.waiting.retain(|(id, _)| *id != self.id);
        drop(now);
        self.of.let_go.notify_waiters();
    }
}

/// **The programs closed and not gone yet** (#10328), each with the project it runs in.
#[derive(Default)]
pub(crate) struct Leaving {
    now: Mutex<Vec<(Arc<()>, PathBuf, OpenHere)>>,
    /// Told as one has gone.
    gone: tokio::sync::Notify,
}

/// A program that is ending, listed until this is dropped.
pub(crate) struct Leaves {
    of: Arc<Leaving>,
    id: Arc<()>,
}

impl Drop for Leaves {
    fn drop(&mut self) {
        lock(&self.of.now).retain(|(id, ..)| !Arc::ptr_eq(id, &self.id));
        self.of.gone.notify_waiters();
    }
}

impl Leaving {
    /// `one`, of the project at `project`, is ending. Said before it is no longer listed as open.
    pub(crate) fn leaves(self: &Arc<Self>, project: &Path, one: OpenHere) -> Leaves {
        let id = Arc::new(());
        lock(&self.now).push((Arc::clone(&id), project.to_owned(), one));
        Leaves {
            of: Arc::clone(self),
            id,
        }
    }

    pub(crate) fn of(&self, project: &Path) -> Vec<OpenHere> {
        lock(&self.now)
            .iter()
            .filter(|(_, at, _)| at == project)
            .map(|(.., one)| one.clone())
            .collect()
    }

    /// Waits until none of `project` is ending, at most `within`.
    pub(crate) async fn all_gone(&self, project: &Path, within: Duration) {
        let _ = tokio::time::timeout(within, async {
            loop {
                let gone = self.gone.notified();
                tokio::pin!(gone);
                // From here on a going is heard, so none between the look and the wait is lost.
                gone.as_mut().enable();
                if self.of(project).is_empty() {
                    return;
                }
                gone.await;
            }
        })
        .await;
    }
}

/// Whether one of the two holds the other.
fn meet(a: &Path, b: &Path) -> bool {
    a.starts_with(b) || b.starts_with(a)
}

impl Holds {
    /// **A chat is starting in `cwd`**, or, where that is not known yet or cannot be resolved,
    /// somewhere in `project`. Waits while a folder there is being cleared; held until the chat
    /// is listed, or did not start.
    pub(crate) async fn starting(self: &Arc<Self>, project: &Path, cwd: Option<&Path>) -> Hold {
        let at = cwd
            .and_then(|cwd| std::fs::canonicalize(cwd).ok())
            .unwrap_or_else(|| project.to_owned());
        loop {
            let let_go = self.let_go.notified();
            tokio::pin!(let_go);
            // From here on a letting go is heard, so none between the look and the wait is lost.
            let_go.as_mut().enable();
            {
                let mut now = lock(&self.now);
                if !now.clearing.iter().any(|(_, folder)| meet(folder, &at)) {
                    let id = now.next();
                    now.starting.push((id, at));
                    return Hold {
                        of: Arc::clone(self),
                        id,
                    };
                }
            }
            let_go.await;
        }
    }

    /// **A chat is to stand in `cwd`, once there is room for its start** (#10752): that folder is
    /// not cleared to make the room, and whatever else is below it may be, so a start in a
    /// workspace's folder does not keep every branch folder of that workspace. `None` where
    /// `cwd` is not there, so holds nothing to clear.
    pub(crate) fn waiting(self: &Arc<Self>, cwd: &Path) -> Option<Hold> {
        let cwd = std::fs::canonicalize(cwd).ok()?;
        let mut now = lock(&self.now);
        let id = now.next();
        now.waiting.push((id, cwd));
        Some(Hold {
            of: Arc::clone(self),
            id,
        })
    }

    /// **`folder` is being cleared**, or `None` where a chat is starting there.
    pub(crate) fn clearing(self: &Arc<Self>, folder: &Path) -> Option<Hold> {
        let folder = std::fs::canonicalize(folder).ok()?;
        let mut now = lock(&self.now);
        if now.starting.iter().any(|(_, at)| meet(&folder, at))
            || now.waiting.iter().any(|(_, at)| at.starts_with(&folder))
        {
            return None;
        }
        let id = now.next();
        now.clearing.push((id, folder));
        Some(Hold {
            of: Arc::clone(self),
            id,
        })
    }
}

/// **The thread that looks**, for as long as this is kept: dropped as the host stops serving. A
/// look under way then ends with the process, and what it left half done the next host's first
/// look settles.
pub(crate) struct Looking(Arc<(Mutex<bool>, Condvar)>);

impl Looking {
    /// Runs `look` on a thread of its own, again after as long as it answers, until it answers
    /// `None` or this is dropped.
    pub(crate) fn with(mut look: impl FnMut() -> Option<Duration> + Send + 'static) -> Looking {
        let ends = Arc::new((Mutex::new(false), Condvar::new()));
        let ended = Arc::clone(&ends);
        let started = std::thread::Builder::new()
            .name("purlisd-clearing".into())
            .spawn(move || {
                while !*lock(&ended.0) {
                    let Some(next) = look() else { return };
                    let waiting = lock(&ended.0);
                    let _ = ended
                        .1
                        .wait_timeout_while(waiting, next, |ended| !*ended)
                        .unwrap_or_else(PoisonError::into_inner);
                }
            });
        if let Err(why) = started {
            crate::say(&format!(
                "this host clears no build outputs by itself: its thread did not start ({why})"
            ));
        }
        Looking(ends)
    }
}

impl Drop for Looking {
    fn drop(&mut self) {
        *lock(&self.0.0) = true;
        self.0.1.notify_all();
    }
}

#[cfg(test)]
mod tests;
