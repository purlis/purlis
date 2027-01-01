// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **An open project's held acts and push gate, over a stand-in forge** (#10642):
//! [`super::AppHeldSinks`] for a test that holds its own [`Planes`], where the app's are in its
//! `tauri::AppHandle`. The sink, the gate, the floors and what waits of a merge are the app's
//! own, over the project's own `Held`. Only the forge as the person is the test's
//! ([`super::ProjectContext::as_the_person`], as journey J4 sets it).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError, Weak};

use fake_forge::FakeForge;
use purlis_core::forge::accounts::{ForgeAccount, Method, State};
use purlis_core::forge::confirmed::ConfirmedRepo;
use purlis_core::forge::mergestance::ChatFloors;
use purlis_core::forge::proxy::listener::PushGate;
use purlis_core::forge::proxy::{ForgeProxy, HeldSink, MergeWaits};

use super::{
    AsThePerson, CiPushGate, ProjectContext, Quarantines, Served, merge_waits_in, sink_of,
};
use crate::forgeroute::stand_in::{ACCOUNT, OnTheFake};
use crate::forgeroute::{ChatSession, HeldSinks, SessionOfRun};
use crate::mergeholds::journey::OverTheFake;
use crate::planes::{Held, Planes};

/// The folders the gate and the record write in, each the test's own.
pub(crate) struct Folders {
    pub(crate) config: PathBuf,
    pub(crate) quarantines: PathBuf,
    pub(crate) caches: PathBuf,
}

/// The held acts of whatever project the test's window holds.
pub(crate) struct OverAFake {
    folders: Folders,
    quarantines: Arc<Quarantines>,
    person: Arc<AsThePerson>,
    /// The window's projects now: another after a restart. Weak, so a test's quit lets go of them.
    planes: Mutex<Weak<Planes>>,
}

impl OverAFake {
    /// `fake`'s repository `at`, served to the person from the clone beside it. No project is open
    /// until [`Self::window_is`] says so.
    pub(crate) fn new(
        fake: &Arc<FakeForge>,
        (clone, at): (&Path, OnTheFake),
        folders: Folders,
    ) -> Self {
        let account = ForgeAccount {
            id: ACCOUNT.into(),
            kind: at.kind,
            host: at.host.into(),
            login: "octocat".into(),
            method: Method::Device,
            state: State::SignedIn,
            scopes: Some(vec!["repo".into(), "read:org".into()]),
            client_id: None,
        };
        let served = Served {
            repo: ConfirmedRepo {
                clone_key: "clone".into(),
                kind: at.kind,
                host: at.host.into(),
                path: at.path.into(),
                repo_id: at.repo_id,
                account: account.id.clone(),
                client_id: String::new(),
            },
            account,
            clone: clone.to_path_buf(),
        };
        Self {
            folders,
            quarantines: Arc::new(Quarantines::default()),
            person: Arc::new(AsThePerson {
                served,
                transport: Arc::new(OverTheFake(Arc::clone(fake))),
                git_url: fake.bare().display().to_string(),
            }),
            planes: Mutex::new(Weak::new()),
        }
    }

    /// The window holds `planes` from now on: at its launch, and again after a restart.
    pub(crate) fn window_is(&self, planes: &Arc<Planes>) {
        *self.planes.lock().unwrap_or_else(PoisonError::into_inner) = Arc::downgrade(planes);
    }

    fn planes(&self) -> Option<Arc<Planes>> {
        self.planes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .upgrade()
    }

    /// The project the window holds at `project`, and its held acts' context, put in place.
    fn context_of(
        &self,
        project: &Path,
        sessions: Arc<dyn SessionOfRun>,
    ) -> Option<(Arc<Held>, Arc<ProjectContext>)> {
        let held = self.planes()?.held_at(project)?;
        let context = Arc::new(ProjectContext {
            as_the_person: Some(Arc::clone(&self.person)),
            ..ProjectContext::new(
                project,
                self.folders.config.clone(),
                sessions,
                Arc::clone(&self.quarantines),
                Some(self.folders.caches.clone()),
                Arc::downgrade(&held),
            )
        });
        super::put_in_place(&held, &context);
        Some((held, context))
    }
}

impl HeldSinks for OverAFake {
    fn sink(&self, project: &Path, sessions: Arc<dyn SessionOfRun>) -> Option<Box<dyn HeldSink>> {
        let (held, _) = self.context_of(project, sessions)?;
        sink_of(&held)
    }

    fn forget(&self, session: &ChatSession) {
        self.quarantines.forget(session);
    }

    fn floors(&self, project: &Path, chat: &str, chain: Option<&str>) -> ChatFloors {
        let held = self.planes().and_then(|planes| planes.held_at(project));
        super::floors_in(held, chat, chain)
    }

    fn merge_waits(
        &self,
        project: &Path,
        host: &str,
        port: u16,
        repo: &str,
        number: u64,
    ) -> Option<MergeWaits> {
        merge_waits_in(&*self.planes()?, project, host, port, repo, number)
    }

    fn head_waits(
        &self,
        project: &Path,
        host: &str,
        port: u16,
        repo: &str,
        oid: &str,
    ) -> Option<purlis_core::forge::proxy::HeadWaits> {
        super::head_waits_in(&*self.planes()?, project, host, port, repo, oid)
    }

    fn on_its_way(
        &self,
        project: &Path,
        host: &str,
        port: u16,
        repo: &str,
        oid: &str,
    ) -> purlis_core::forge::proxy::OnItsWay {
        match self.planes() {
            Some(planes) => super::on_its_way_in(&planes, project, host, port, repo, oid),
            // With no window, nothing lists an enqueue.
            None => purlis_core::forge::proxy::OnItsWay::holding(()),
        }
    }

    fn queue_list(&self, project: &Path) -> Option<std::path::PathBuf> {
        super::queue_list_in(&*self.planes()?, project)
    }

    fn said_not_ready(&self, project: &Path, host: &str, repo: &str, request: u64, head: &str) {
        if let Some(held) = self.planes().and_then(|planes| planes.held_at(project)) {
            crate::carriedmerges::said_not_ready(&held, host, repo, request, head);
        }
    }

    fn push_gate(
        &self,
        project: &Path,
        sessions: Arc<dyn SessionOfRun>,
        proxy: Arc<ForgeProxy>,
    ) -> Option<Arc<dyn PushGate>> {
        let (_, context) = self.context_of(project, sessions)?;
        Some(Arc::new(CiPushGate {
            context,
            proxy,
            quarantines: Arc::clone(&self.quarantines),
            parent: self.folders.quarantines.clone(),
            cache_parent: Some(self.folders.caches.clone()),
        }))
    }

    fn open_chats(&self, project: &Path) -> Option<Vec<purlis_core::reopen::Chat>> {
        super::open_chats_in(&*self.planes()?, project)
    }
}
