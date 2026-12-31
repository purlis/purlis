// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The host's part in clearing its chats' build outputs** (#10748, [`crate::clearing`]): the
//! chats it notes as they start and close, who is open now, and the thread that looks.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use purlis_session_protocol::session::{
    Answer, FetchedFolder, FolderCameTo, Peer, ProgramKind, Refusal, StartProgram,
};

use super::{HeldAt, Hosting, is_a_probe};
use crate::clearing::{ChatsHere, Clears, Hold, KnownChat, KnownChats, Leaves, Looking, OpenHere};

impl Hosting {
    /// **A host that clears its chats' build outputs by itself, with `clears`** (#10748), in the
    /// projects it keeps for its desktop ([`Hosting::keeping_projects_in`]). Said once, before the
    /// host serves; a host given none clears nothing.
    pub fn clearing_with(self, clears: impl Clears) -> Hosting {
        let _ = self.inner.clears.set(Arc::new(clears));
        self
    }

    /// Looks from now on, until what this answers is dropped: once as the host starts, then as
    /// often as the binary says.
    pub(crate) fn clears_as_it_serves(&self) -> Option<Looking> {
        let clears = Arc::clone(self.inner.clears.get()?);
        // Weak: a look keeps its host for as long as it lasts, and no longer.
        let host = Arc::downgrade(&self.inner);
        Some(Looking::with(move || {
            let host = Hosting {
                inner: host.upgrade()?,
            };
            Some(clears.look(&host))
        }))
    }

    /// **A branch folder whose work `peer`'s desktop has fetched** (1.141, #10328): what became of
    /// it, as the binary judged it ([`Clears::fetched`]). A host that clears nothing keeps it. It
    /// goes on where the link ends: what it began it finishes.
    pub(super) async fn let_folder_go(
        &self,
        project: &str,
        fetched: FetchedFolder,
        peer: &Peer,
    ) -> Result<Answer, Refusal> {
        let at = self.kept_project_held(project, peer)?;
        let Some(clears) = self.inner.clears.get().map(Arc::clone) else {
            return Ok(Answer::FolderLetGo {
                came_to: FolderCameTo::Kept {
                    folder: fetched.folder.unwrap_or_default(),
                    why: "this runner removes no folders".into(),
                },
            });
        };
        let host = self.clone();
        let came_to = tokio::task::spawn_blocking(move || clears.fetched(&host, &at, &fetched))
            .await
            .map_err(|why| {
                super::not_started(format!("what became of the folder is not known: {why}"))
            })?;
        Ok(Answer::FolderLetGo { came_to })
    }

    /// What clears its chats' build outputs, where something does.
    pub(crate) fn clears(&self) -> Option<Arc<dyn Clears>> {
        self.inner.clears.get().cloned()
    }

    /// The clearing that runs for a send or a start (#10752).
    pub(crate) fn making(&self) -> &Arc<crate::makingroom::Making> {
        &self.inner.making
    }

    /// The sends that wait for room now (#10752).
    pub(crate) fn waiting_for_room(&self) -> &crate::makingroom::Waiting {
        &self.inner.waiting_for_room
    }

    /// How long a send or a start waits for room.
    pub(crate) fn making_room_within(&self) -> std::time::Duration {
        self.inner
            .making_room_within
            .get()
            .copied()
            .unwrap_or(crate::makingroom::MAKING_ROOM_WITHIN)
    }

    /// A host that waits `within` for room: a test's, which cannot wait as long.
    #[cfg(test)]
    pub(crate) fn waiting_for_room_at_most(self, within: std::time::Duration) -> Hosting {
        let _ = self.inner.making_room_within.set(within);
        self
    }

    /// Whether the project at `path` is one this host keeps for its desktop.
    pub(crate) fn keeps(&self, path: &Path) -> bool {
        self.inner.projects.get().is_some_and(|projects| {
            std::fs::canonicalize(projects).is_ok_and(|projects| path.starts_with(projects))
        })
    }

    /// **`start` is starting at `at`**: nothing is cleared where it will stand until this is
    /// dropped. Waits while something is. `None` in a project whose outputs are never cleared
    /// here.
    pub(super) async fn is_starting(&self, at: &HeldAt, start: &StartProgram) -> Option<Hold> {
        if !self.keeps(&at.path) {
            return None;
        }
        let cwd = start
            .launch
            .as_ref()
            .and_then(|launch| launch.cwd.as_ref())
            .map(PathBuf::from);
        Some(self.inner.holds.starting(&at.path, cwd.as_deref()).await)
    }

    /// **`start` waits for room at `at`** (#10752): the folder it is to stand in is not cleared
    /// for it until this is dropped. That is its launch's, else the one this host composes it in,
    /// the branch folder or workspace it names.
    pub(super) fn is_to_stand(&self, at: &HeldAt, start: &StartProgram) -> Option<Hold> {
        if !self.keeps(&at.path) {
            return None;
        }
        let launched = start.launch.as_ref().and_then(|launch| launch.cwd.as_ref());
        let cwd = launched.map(PathBuf::from).unwrap_or_else(|| {
            let mut cwd = at.path.clone();
            if let Some(workspace) = &start.workspace {
                cwd.extend(["workspaces", workspace.as_str()]);
                if let Some(folder) = &start.branch_folder {
                    cwd.extend([".worktrees", folder.repo.as_str(), folder.piece.as_str()]);
                }
            }
            cwd
        });
        self.inner.holds.waiting(&cwd)
    }

    /// Notes that the chat `program` stands in `cwd`, open.
    pub(super) fn note_open(
        &self,
        program: &str,
        kind: ProgramKind,
        at: &HeldAt,
        cwd: Option<&Path>,
    ) {
        if let (Some(known), Some(cwd)) = (&self.inner.known_chats, cwd)
            && matches!(kind, ProgramKind::Harness | ProgramKind::Shell)
            && self.keeps(&at.path)
        {
            known.started(program, &at.path, cwd);
        }
    }

    /// `hosted` is closed and its program not gone yet: listed so until this is dropped.
    pub(super) fn is_leaving(&self, hosted: &super::Hosted) -> Leaves {
        self.inner.leaving.leaves(
            &hosted.at.path,
            OpenHere {
                id: None,
                number: hosted.number,
                cwd: hosted.cwd.clone(),
                builds: false,
                open_for: hosted.since.elapsed(),
            },
        )
    }

    /// Notes that its desktop closed the chat `program`, whichever host ran it last.
    pub(super) fn note_closed(&self, program: &str) {
        if let Some(known) = &self.inner.known_chats {
            known.closed(program);
        }
    }
}

impl ChatsHere for Hosting {
    fn projects(&self) -> Option<PathBuf> {
        self.projects_kept_in()
    }

    fn known(&self) -> Vec<KnownChat> {
        self.inner
            .known_chats
            .as_ref()
            .map(KnownChats::all)
            .unwrap_or_default()
    }

    fn open(&self, project: &Path) -> Vec<OpenHere> {
        // Before the lock: the pool is another's.
        let slots = self.inner.hear.build_slots();
        // A build whose project or chat is not named may be any chat's.
        let builds = |of: &HeldAt, number: u32| {
            slots.iter().flat_map(|slots| &slots.builds).any(|build| {
                build.project.as_ref().is_none_or(|id| *id == of.project)
                    && build.chat.is_none_or(|chat| chat == number)
            })
        };
        let real = std::fs::canonicalize(project).unwrap_or_else(|_| project.to_owned());
        self.state()
            .programs
            .iter()
            .filter(|(_, hosted)| {
                // One that exited works no more, though it is listed until its desktop closes it.
                hosted.at.path == real
                    && !hosted.ended
                    && hosted.kind != ProgramKind::Browser
                    && !is_a_probe(hosted.kind)
            })
            .map(|(id, hosted)| OpenHere {
                id: hosted.named.then(|| id.clone()),
                number: hosted.number,
                cwd: hosted.cwd.clone(),
                builds: builds(&hosted.at, hosted.number),
                open_for: hosted.since.elapsed(),
            })
            .collect()
    }

    fn leaving(&self, project: &Path) -> Vec<OpenHere> {
        let real = std::fs::canonicalize(project).unwrap_or_else(|_| project.to_owned());
        self.inner.leaving.of(&real)
    }

    /// Asked on a thread that may block, which [`Clears::fetched`] is given.
    fn wait_for_the_leaving(&self, project: &Path) {
        let real = std::fs::canonicalize(project).unwrap_or_else(|_| project.to_owned());
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.block_on(self.inner.leaving.all_gone(&real, super::ENDS_WITHIN));
        }
    }

    fn hold(&self, folder: &Path) -> Option<Box<dyn Send>> {
        let hold = self.inner.holds.clearing(folder)?;
        // A host ending its programs no longer lists them, though they have not all gone.
        if self.state().ending_all {
            return None;
        }
        Some(Box::new(hold))
    }
}
