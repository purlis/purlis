// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The projects this host is the home of** (#10618, ADR 0134): opened as the host starts, and
//! held with no window until a device says otherwise.
//!
//! The binary says whether each may open ([`crate::Homes`]), and only one it says is open is
//! held here. Holding one is what a window's hold is, less the link: its hook channel and its
//! decider are opened once, and a window that holds it too finds them as they are.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use purlis_session_protocol::session::{self, Answer, AtHome, HomeStands, Refusal};

use super::{Held, HeldAt, Hosting, Saving};

impl Held {
    /// Whether anything holds it: a link, or this host as its home. One held by neither is kept
    /// only for the programs in it, until its grace period passes.
    pub(super) fn is_held(&self) -> bool {
        self.home || !self.links.is_empty()
    }
}

/// How often a host that is not the home yet asks whether it is: another version's host drains
/// for as long as its last chat runs, and nothing tells this one that it ended.
const ASKS_AGAIN_AFTER: Duration = Duration::from_secs(1);

impl Hosting {
    /// Opens each project this host is the home of, as it starts and before it serves anyone.
    /// One that may not open stays closed, which is said here and to whoever asks
    /// ([`Self::home_projects`]).
    ///
    /// **One host is the home, whatever versions run side by side**: a project's hooks are heard
    /// at one socket, so a second home would leave the first one's chats unheard. While a host
    /// of another version is, this one opens nothing, and opens its projects once that one ends.
    pub fn open_its_projects(&self) {
        let Some(homes) = self.inner.homes.get() else {
            return;
        };
        match homes.is_the_home() {
            Ok(false) => {
                crate::say(
                    "a session host of another version is the home of this machine's projects, \
                     so this one opens them once that one has ended",
                );
                self.opens_them_once_it_is_the_home();
            }
            // Why it can be none is said of each project there is.
            Ok(true) | Err(_) => self.opens_each_that_may(homes.as_ref()),
        }
    }

    /// Waits, on a thread of its own, to be the home, and opens its projects then.
    fn opens_them_once_it_is_the_home(&self) {
        let host = Arc::downgrade(&self.inner);
        // What a project's channel asks of the runtime later is asked of the one opening it.
        let runtime = tokio::runtime::Handle::try_current().ok();
        let waits = std::thread::Builder::new()
            .name("purlisd-waits-to-be-home".into())
            .spawn(move || {
                loop {
                    std::thread::sleep(ASKS_AGAIN_AFTER);
                    // It ends with its host.
                    let Some(inner) = host.upgrade() else {
                        return;
                    };
                    let hosting = Hosting { inner };
                    let Some(homes) = hosting.inner.homes.get() else {
                        return;
                    };
                    if homes.is_the_home() == Ok(false) {
                        continue;
                    }
                    // Devices are served by now: none opens or leaves one meanwhile.
                    let _turn = hosting.inner.homes_turn.blocking_lock();
                    let _runtime = runtime.as_ref().map(tokio::runtime::Handle::enter);
                    hosting.opens_each_that_may(homes.as_ref());
                    return;
                }
            });
        if let Err(why) = waits {
            crate::say(&format!(
                "this host cannot wait to be the home of its projects, so they stay closed until \
                 it starts again: {why}"
            ));
        }
    }

    fn opens_each_that_may(&self, homes: &dyn crate::Homes) {
        let kept = match homes.kept() {
            Ok(kept) => kept,
            Err(why) => {
                crate::say(&format!(
                    "the projects this host is the home of could not be read, so it opens none: \
                     {why}"
                ));
                return;
            }
        };
        for one in kept {
            match &one.stands {
                HomeStands::Open => self.hold_at_home(&one),
                HomeStands::Asks { .. } => crate::say(&format!(
                    "project {} at {} is not opened: it must be approved first",
                    one.project, one.path
                )),
                HomeStands::Closed { why } => crate::say(&format!(
                    "project {} at {} is not opened: {why}",
                    one.project, one.path
                )),
            }
        }
    }

    /// Holds `one`, which may open, as its home.
    fn hold_at_home(&self, one: &AtHome) {
        let at = HeldAt {
            project: one.project.clone(),
            path: PathBuf::from(&one.path),
        };
        let mut state = self.state();
        if !state.projects.contains_key(&at) {
            // Opened under the hold, as a window's is: no place has two channels.
            let channel = self.opened_channel(&at);
            state.projects.insert(
                at.clone(),
                Held {
                    links: HashMap::new(),
                    home: false,
                    channel,
                },
            );
        }
        if let Some(held) = state.projects.get_mut(&at) {
            held.home = true;
        }
        state.unheld_since.remove(&at);
        drop(state);
        self.inner.changed.notify_one();
    }

    /// Opens the project at `path` with this host as its home, where it may open; else answers
    /// what the person is asked.
    pub(super) async fn open_at_home(
        &self,
        path: String,
        approving: Option<String>,
    ) -> Result<Answer, Refusal> {
        let _turn = self.inner.homes_turn.lock().await;
        let one = self
            .asks_its_homes(path, move |homes, path| {
                homes.open(path, approving.as_deref())
            })
            .await?;
        if one.stands == HomeStands::Open {
            // Opening a channel binds a socket and reads what the project kept.
            let (hosting, opened) = (self.clone(), one.clone());
            off_the_runtime(move || {
                hosting.hold_at_home(&opened);
                Ok(())
            })
            .await?;
        }
        Ok(Answer::AtHome(one))
    }

    /// This host is the home of the project at `path` no more. What is in it goes on: a window
    /// that holds it holds it still, and with none it is as one whose window went.
    pub(super) async fn leave_home(&self, path: String) -> Result<Answer, Refusal> {
        // Its folder may be gone or be a link now, so the path held is matched as it was said too.
        let said = PathBuf::from(&path);
        let _turn = self.inner.homes_turn.lock().await;
        let left = self
            .asks_its_homes(path, |homes, path| Ok(homes.leave(path)))
            .await?;
        let ended = self.is_home_no_more(&said, &left).await;
        match left.was {
            Ok(was) if was || ended => Ok(Answer::Done),
            Ok(_) => Err(Refusal {
                code: session::NO_SUCH_PROJECT.into(),
                why: "this session host is not the home of a project there".into(),
                data: None,
            }),
            Err(why) if ended => Err(refused(format!(
                "{why}. The project is held here no more, but may still be on the list, and is \
                 opened again as this session host next starts if it is"
            ))),
            Err(why) => Err(refused(why)),
        }
    }

    /// Ends every hold this host has, as its home, on the project `left` names or at the path it
    /// was `said` by: whether there was one.
    async fn is_home_no_more(&self, said: &Path, left: &crate::Left) -> bool {
        let (ended, gone, saving) = {
            let mut state = self.state();
            let state = &mut *state;
            let homes_at = |path: &Path| -> Vec<HeldAt> {
                state
                    .projects
                    .iter()
                    .filter(|(at, held)| held.home && at.path == path)
                    .map(|(at, _)| at.clone())
                    .collect()
            };
            let mut ends = homes_at(said);
            // Where the path is a link now, what it leads to may be another of its projects: that
            // one is left only where it is what came off the list, or nothing is held as said.
            if left.root != said && (ends.is_empty() || left.was == Ok(true)) {
                ends.extend(homes_at(&left.root));
            }
            let mut gone: Vec<Held> = Vec::new();
            let mut saving: Vec<Box<dyn Saving>> = Vec::new();
            for at in &ends {
                let in_it = state.programs.values().any(|hosted| hosted.at == *at);
                let Some(held) = state.projects.get_mut(at) else {
                    continue;
                };
                held.home = false;
                if !held.links.is_empty() {
                    continue;
                }
                if in_it {
                    state
                        .unheld_since
                        .entry(at.clone())
                        .or_insert(Instant::now());
                } else {
                    gone.extend(state.projects.remove(at));
                    // Nobody holds it now: it is saved no more, as after a let go.
                    saving.extend(state.saving.remove(at));
                    self.home_asks_let_go(state, [at]);
                }
            }
            (!ends.is_empty(), gone, saving)
        };
        // Its hook channel stops outside the hold, as a let go's does, and its saver off the
        // runtime.
        drop(gone);
        if !saving.is_empty() {
            let _ = tokio::task::spawn_blocking(move || drop(saving)).await;
        }
        self.inner.changed.notify_one();
        ended
    }

    /// The projects this host is the home of, each as it stands: open where it is held here now.
    pub(super) async fn home_projects(&self) -> Result<Answer, Refusal> {
        let Some(homes) = self.inner.homes.get().map(Arc::clone) else {
            return Ok(Answer::HomeProjects(Vec::new()));
        };
        let mut kept = off_the_runtime(move || homes.kept()).await?;
        let state = self.state();
        for one in &mut kept {
            let held = state.projects.iter().any(|(at, held)| {
                held.home && at.project == one.project && at.path == Path::new(&one.path)
            });
            if held {
                one.stands = HomeStands::Open;
            } else if one.stands == HomeStands::Open {
                one.stands = HomeStands::Closed {
                    why: "it could not be opened as this session host started, and can be now: \
                          open it again"
                        .into(),
                };
            }
        }
        Ok(Answer::HomeProjects(kept))
    }

    /// What this host's [`crate::Homes`] says of the project at `path`, asked off the runtime:
    /// it reads the project's folder.
    async fn asks_its_homes<T: Send + 'static>(
        &self,
        path: String,
        asks: impl FnOnce(&dyn crate::Homes, &Path) -> Result<T, String> + Send + 'static,
    ) -> Result<T, Refusal> {
        let Some(homes) = self.inner.homes.get().map(Arc::clone) else {
            return Err(refused(
                "this session host is the home of no project".into(),
            ));
        };
        let path = PathBuf::from(path);
        if !path.is_absolute() {
            return Err(refused(
                "a project is named to its home by its whole path on that machine".into(),
            ));
        }
        off_the_runtime(move || asks(homes.as_ref(), &path)).await
    }
}

fn refused(why: String) -> Refusal {
    Refusal {
        code: session::NOT_ALLOWED.into(),
        why,
        data: None,
    }
}

async fn off_the_runtime<T: Send + 'static>(
    does: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, Refusal> {
    tokio::task::spawn_blocking(does)
        .await
        .unwrap_or_else(|why| Err(format!("this session host could not do it: {why}")))
        .map_err(refused)
}
