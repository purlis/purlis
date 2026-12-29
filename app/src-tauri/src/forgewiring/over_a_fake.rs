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
use purlis_core::forge::Kind;
use purlis_core::forge::accounts::{ForgeAccount, Method, State};
use purlis_core::forge::confirmed::ConfirmedRepo;
use purlis_core::forge::mergestance::ChatFloors;
use purlis_core::forge::proxy::listener::PushGate;
use purlis_core::forge::proxy::{ForgeProxy, HeldSink, MergeWaits};

use super::{
    AsThePerson, CiPushGate, ProjectContext, Quarantines, Served, merge_waits_in, sink_of,
};
use crate::forgeroute::stand_in::{ACCOUNT, REPO_ID};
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
    /// `fake`'s `acme/app`, served to the person from `clone`. No project is open until
    /// [`Self::window_is`] says so.
    pub(crate) fn new(fake: &Arc<FakeForge>, clone: &Path, folders: Folders) -> Self {
        let account = ForgeAccount {
            id: ACCOUNT.into(),
            kind: Kind::GitHub,
            host: "github.com".into(),
            login: "octocat".into(),
            method: Method::Device,
            state: State::SignedIn,
            scopes: Some(vec!["repo".into(), "read:org".into()]),
            client_id: None,
        };
        let served = Served {
            repo: ConfirmedRepo {
                clone_key: "clone".into(),
                kind: Kind::GitHub,
                host: "github.com".into(),
                path: "acme/app".into(),
                repo_id: REPO_ID,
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
        match self.planes().and_then(|planes| planes.held_at(project)) {
            Some(held) => held.chats().route_floors(chat, chain),
            None => ChatFloors::fixed(chain),
        }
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
