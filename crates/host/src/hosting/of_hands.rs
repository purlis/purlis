// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What a held project's decider does to its chats, as this host carries it out** (#2226, ADR
//! 0134): by the calls a window's own commands are carried out by, and on that project's chats alone.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};
use std::time::Duration;

use purlis_session_protocol::session::{ProgramKind, Pushed, Whose};

use super::{HeldAt, Hosting, Inner, stopping_by};
use crate::deciding::Hands;
use crate::recording::Stopped;

/// The hands of the decider of the project held at `at`. They hold the host only weakly: its decider is the
/// host's.
struct OnItsChats {
    host: Weak<Inner>,
    at: HeldAt,
    /// The windows are about to be told that the home moved.
    says_so: Arc<AtomicBool>,
    runtime: Option<tokio::runtime::Handle>,
}

/// How long after a move of the home's its windows are told, once for all that moved meanwhile.
const SAID_AFTER: Duration = Duration::from_millis(100);

impl OnItsChats {
    /// The host, where `program` is a chat's of this project.
    fn host_of(&self, program: &str) -> Result<Hosting, String> {
        let gone = || "that chat's program is not here any more".to_owned();
        let inner = self.host.upgrade().ok_or_else(gone)?;
        let hosting = Hosting { inner };
        let its_own = hosting
            .state()
            .programs
            .get(program)
            .is_some_and(|hosted| hosted.at == self.at && is_a_chat(hosted.kind));
        its_own.then_some(hosting).ok_or_else(gone)
    }
}

fn is_a_chat(kind: ProgramKind) -> bool {
    matches!(kind, ProgramKind::Harness | ProgramKind::Shell)
}

impl Hands for OnItsChats {
    fn program_of(&self, number: u32) -> Option<String> {
        let hosting = Hosting {
            inner: self.host.upgrade()?,
        };
        let state = hosting.state();
        state
            .programs
            .iter()
            .find(|(_, hosted)| {
                hosted.at == self.at
                    && hosted.number == number
                    && is_a_chat(hosted.kind)
                    && !hosted.ended
            })
            .map(|(program, _)| program.clone())
    }

    fn types(&self, program: &str, bytes: &[u8]) -> Result<(), String> {
        self.host_of(program)?
            .write(program, bytes, Some(Whose::Purlis))
            .map_err(|why| why.why)
    }

    fn ends(&self, program: &str, told: bool) -> Result<(), String> {
        let hosting = self.host_of(program)?;
        let (running, ending) = {
            let state = hosting.state();
            let hosted = state
                .programs
                .get(program)
                .ok_or("that chat's program is not here any more")?;
            let by = if told {
                Stopped::Operator
            } else {
                Stopped::Untold
            };
            stopping_by(&hosted.stopping, by);
            let ending = super::at_home::ClosedRun::of(program, hosted);
            (Arc::clone(&hosted.running), ending)
        };
        hosting.is_no_more_to_run(vec![ending]);
        running.stop();
        Ok(())
    }

    fn keeps(&self, program: &str) {
        #[cfg(target_os = "linux")]
        if let Ok(hosting) = self.host_of(program) {
            hosting.keep_as_it_is_now(program);
        }
        #[cfg(not(target_os = "linux"))]
        let _ = program;
    }

    fn home_moved(&self) {
        let Some(runtime) = &self.runtime else { return };
        if self.says_so.swap(true, Ordering::SeqCst) {
            return;
        }
        let says_so = Arc::clone(&self.says_so);
        let (host, at) = (Weak::clone(&self.host), self.at.clone());
        runtime.spawn(async move {
            tokio::time::sleep(SAID_AFTER).await;
            // First, so what moves from here on is said again.
            says_so.store(false, Ordering::SeqCst);
            if let Some(inner) = host.upgrade() {
                let moved = Pushed::HomeMoved {
                    project: at.project.clone(),
                };
                Hosting::tell_holders(&mut Hosting { inner }.state(), &at, &moved, false);
            }
        });
    }
}

impl Hosting {
    /// What the decider of the project held at `at` may do to its chats.
    pub(super) fn hands_on(&self, at: &HeldAt) -> Arc<dyn Hands> {
        Arc::new(OnItsChats {
            host: Arc::downgrade(&self.inner),
            at: at.clone(),
            says_so: Arc::default(),
            runtime: tokio::runtime::Handle::try_current().ok(),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use tokio::sync::mpsc::{Receiver, channel};

    use super::super::{Held, Subscriber};
    use super::*;

    /// A host whose window holds the project at the place answered, with room for one push.
    fn a_window_with_room_for_one() -> (Hosting, HeldAt, Receiver<Pushed>) {
        let hosting = Hosting::new(crate::ComposesNothing);
        let at = HeldAt {
            project: "P".to_owned(),
            path: "/p".into(),
        };
        let (told, queued) = channel(1);
        {
            let mut state = hosting.state();
            state.projects.insert(
                at.clone(),
                Held {
                    links: HashMap::from([(1, 1)]),
                    links_came: 1,
                    home: false,
                    channel: None,
                },
            );
            state.subscribers.push(Subscriber {
                link: 1,
                told,
                confines: false,
                saves: false,
                runs_grades: false,
                downloads: false,
                phones: false,
                delivers: false,
                reads: false,
                converses: false,
                screens: false,
                follows: false,
                at_a_phone: false,
                marks: false,
                starts: false,
                home_moved: true,
            });
        }
        (hosting, at, queued)
    }

    #[test]
    fn a_window_with_no_room_to_hear_that_its_home_moved_keeps_its_link() {
        let (hosting, at, mut queued) = a_window_with_room_for_one();
        let moved = Pushed::HomeMoved {
            project: "P".to_owned(),
        };
        let tells = || Hosting::tell_holders(&mut hosting.state(), &at, &moved, false);

        assert!(tells());
        assert!(!tells(), "there is no room for it");
        assert!(queued.try_recv().is_ok());
        assert!(tells(), "its window is told as before");

        // One that has gone is let go of.
        drop(queued);
        assert!(!tells());
        assert!(hosting.state().subscribers.is_empty());
    }
}
