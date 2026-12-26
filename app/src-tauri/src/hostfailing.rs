// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The window says its session host is failing** (#2007, ADR 0068 §3): the window's
//! supervisor starts its host again after each unexpected exit, and after three within five
//! minutes its breaker trips and it stops. Then this holds what the window says, with the last
//! lines the host wrote to its log, and **Try again**, which starts it once more. Until the host
//! runs, the window draws the plane and starts no chat, and each start says why.

use std::sync::{Arc, Mutex, PoisonError};

/// The event the window is sent when the breaker trips, and again, with nothing, when the host
/// is tried again.
pub const FAILING: &str = "session-host-failing";

/// The event the window is sent when the session host cannot be run in the background, and
/// so the window runs it as before (FD-17).
pub const NOT_IN_THE_BACKGROUND: &str = "session-host-not-in-the-background";

/// The event the window is sent when it goes on with a session host of another build, and again,
/// with nothing, once it links to one of its own (#10478).
pub const ANOTHER_BUILD: &str = "session-host-another-build";

/// Who stopped starting the session host again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum StoppedBy {
    /// purlis's own breaker: the window's, or the one it keeps for launchd.
    Purlis,
    /// The system's own limit on restarts (systemd's), which purlis read.
    System,
}

/// The session host is failing: the window's supervisor stopped starting it again.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct Failing {
    /// How many unexpected exits tripped the breaker.
    pub exits: u32,
    /// Within how many minutes.
    pub within_minutes: u32,
    /// The last lines the host wrote to its log, oldest first.
    pub said: Vec<String>,
    /// Whose limit it was.
    pub stopped_by: StoppedBy,
}

/// **The session host is not run in the background** (FD-17): something keeps it running, but
/// the system would not run it (purlis's background item switched off, or its service manager
/// failed), so the window runs it as before and it does not start at the next login.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct NotInTheBackground {
    /// What the system said, for the Notice's details.
    pub why: String,
}

/// **The window and the session host its chats run in are two builds of purlis** (#10478, ADR 0068
/// §2): the window goes on with it, as the host is still needed or cannot make way.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct AnotherBuild {
    /// The window's own version and commit.
    pub window: String,
    /// The host's version and commit, where it says one: none from a host older than saying it.
    pub host: Option<String>,
}

type TryAgain = Arc<dyn Fn() + Send + Sync>;
type Tell = Arc<dyn Fn(Option<Failing>) + Send + Sync>;
type TellAnotherBuild = Arc<dyn Fn(Option<AnotherBuild>) + Send + Sync>;
type TellNotInTheBackground = Arc<dyn Fn(NotInTheBackground) + Send + Sync>;

/// Whether the session host is failing now, what tries it again, and who is told; and whether
/// it could not be run in the background, or is of another build.
#[derive(Default)]
pub struct HostFailing {
    now: Mutex<Option<Failing>>,
    try_again: Mutex<Option<TryAgain>>,
    tell: Mutex<Option<Tell>>,
    not_in_the_background: Mutex<Option<NotInTheBackground>>,
    tell_not_in_the_background: Mutex<Option<TellNotInTheBackground>>,
    another_build: Mutex<Option<AnotherBuild>>,
    tell_another_build: Mutex<Option<TellAnotherBuild>>,
}

impl HostFailing {
    /// The system would not run the host in the background, so the window runs it: the window
    /// is told why.
    pub fn not_run_in_the_background(&self, why: String) {
        let said = NotInTheBackground { why };
        *lock(&self.not_in_the_background) = Some(said.clone());
        let tell = lock(&self.tell_not_in_the_background).clone();
        if let Some(tell) = tell {
            tell(said);
        }
    }

    /// Why the host is not run in the background, if it could not be.
    pub fn not_in_the_background(&self) -> Option<NotInTheBackground> {
        lock(&self.not_in_the_background).clone()
    }

    /// Who is told the host could not be run in the background: the window.
    pub fn telling_not_in_the_background(&self, tell: TellNotInTheBackground) {
        *lock(&self.tell_not_in_the_background) = Some(tell);
    }

    /// The window linked to a host and goes on with it: of another build, or, with nothing, of
    /// its own. The window is told where that changed.
    pub fn goes_on_with(&self, another: Option<AnotherBuild>) {
        let was = std::mem::replace(&mut *lock(&self.another_build), another.clone());
        if was == another {
            return;
        }
        let tell = lock(&self.tell_another_build).clone();
        if let Some(tell) = tell {
            tell(another);
        }
    }

    /// The other build of the host the window goes on with, while it is one.
    pub fn another_build(&self) -> Option<AnotherBuild> {
        lock(&self.another_build).clone()
    }

    /// Who is told the window goes on with a host of another build: the window.
    pub fn telling_another_build(&self, tell: TellAnotherBuild) {
        *lock(&self.tell_another_build) = Some(tell);
    }

    /// The supervisor's breaker tripped: the window is told.
    pub fn failing(&self, failing: Failing) {
        *lock(&self.now) = Some(failing.clone());
        self.told(Some(failing));
    }

    /// The host is being tried again: the window is told it is not failing any more.
    pub fn not_failing(&self) {
        if lock(&self.now).take().is_some() {
            self.told(None);
        }
    }

    /// What the window is told the host's failing is, now.
    pub fn now(&self) -> Option<Failing> {
        lock(&self.now).clone()
    }

    /// What Try again does: the supervisor's.
    pub fn tried_again_by(&self, try_again: TryAgain) {
        *lock(&self.try_again) = Some(try_again);
    }

    /// Who is told each change: the window.
    pub fn telling(&self, tell: Tell) {
        *lock(&self.tell) = Some(tell);
    }

    /// The person pressed Try again: refused where there is nothing to try again.
    pub fn try_again(&self) -> Result<(), String> {
        if lock(&self.now).is_none() {
            return Err(
                "purlis's session host is not failing, so there is nothing to try again".into(),
            );
        }
        let try_again = lock(&self.try_again).clone();
        match try_again {
            Some(try_again) => {
                try_again();
                Ok(())
            }
            None => Err("purlis's session host cannot be started from this window".into()),
        }
    }

    fn told(&self, failing: Option<Failing>) {
        let tell = lock(&self.tell).clone();
        if let Some(tell) = tell {
            tell(failing);
        }
    }
}

/// Whether the session host is failing, and what the window says of it.
#[tauri::command]
#[specta::specta]
pub fn session_host_failing(failing: tauri::State<'_, Arc<HostFailing>>) -> Option<Failing> {
    failing.now()
}

/// Why the session host could not be run in the background, if it could not (FD-17).
#[tauri::command]
#[specta::specta]
pub fn session_host_not_in_the_background(
    failing: tauri::State<'_, Arc<HostFailing>>,
) -> Option<NotInTheBackground> {
    failing.not_in_the_background()
}

/// The other build of the session host this window goes on with, while it is one (#10478).
#[tauri::command]
#[specta::specta]
pub fn session_host_another_build(
    failing: tauri::State<'_, Arc<HostFailing>>,
) -> Option<AnotherBuild> {
    failing.another_build()
}

/// **Try again**: the supervisor starts the session host once more, its breaker's count
/// started over.
#[tauri::command]
#[specta::specta]
pub fn start_the_session_host_again(
    failing: tauri::State<'_, Arc<HostFailing>>,
) -> Result<(), String> {
    failing.try_again()
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn three_exits() -> Failing {
        Failing {
            exits: 3,
            within_minutes: 5,
            said: vec!["purlisd: the last line".into()],
            stopped_by: StoppedBy::Purlis,
        }
    }

    #[test]
    fn the_window_is_told_when_the_host_fails_and_when_it_is_tried_again() {
        let failing = HostFailing::default();
        let told = Arc::new(Mutex::new(Vec::new()));
        failing.telling({
            let told = Arc::clone(&told);
            Arc::new(move |now| told.lock().unwrap().push(now))
        });
        let tried = Arc::new(Mutex::new(0));
        failing.tried_again_by({
            let tried = Arc::clone(&tried);
            Arc::new(move || *tried.lock().unwrap() += 1)
        });

        failing.failing(three_exits());
        assert_eq!(failing.now(), Some(three_exits()));
        failing.try_again().expect("tried again");
        failing.not_failing();

        assert_eq!(*tried.lock().unwrap(), 1);
        assert_eq!(*told.lock().unwrap(), [Some(three_exits()), None]);
        assert_eq!(failing.now(), None);
    }

    #[test]
    fn the_window_is_told_once_of_a_host_of_another_build_and_once_it_has_one_of_its_own() {
        let failing = HostFailing::default();
        let told = Arc::new(Mutex::new(Vec::new()));
        failing.telling_another_build({
            let told = Arc::clone(&told);
            Arc::new(move |now| told.lock().unwrap().push(now))
        });
        let another = AnotherBuild {
            window: "0.5.3".into(),
            host: Some("0.5.2".into()),
        };

        failing.goes_on_with(None);
        failing.goes_on_with(Some(another.clone()));
        failing.goes_on_with(Some(another.clone()));
        assert_eq!(failing.another_build(), Some(another.clone()));
        failing.goes_on_with(None);

        assert_eq!(*told.lock().unwrap(), [Some(another), None]);
        assert_eq!(failing.another_build(), None);
    }

    #[test]
    fn try_again_is_refused_while_the_host_is_not_failing() {
        let failing = HostFailing::default();
        failing.tried_again_by(Arc::new(|| panic!("started while not failing")));

        assert!(failing.try_again().is_err());
    }
}
