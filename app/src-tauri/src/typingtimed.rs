// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Settings › You › Diagnostics' **Time typing**, as the core holds it: which windows time the
//! keys typed in their chats (`app/src/typingTimes.ts`). A `key` span is opened for a key only
//! while one does (`Held::queue_operator_input`), so typing costs one read of a flag otherwise.
//!
//! In memory alone, so it is off as purlis starts, and off again for a window once it is closed
//! or its page loads again. **Closing the main window, and a quit that keeps purlis running in the
//! background, only hide a window** (`windows::put_away`): its page lives on, so it is told
//! ([`TYPING_NOT_TIMED`]). A window minimised or behind another was not closed, and times on.

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

use tauri::{Emitter, Manager, Runtime};

/// The event a window that timed typing is sent as it is closed: it times none from then on.
pub const TYPING_NOT_TIMED: &str = "typing-not-timed";

/// Whether any window times typing: all a key reads.
static TIMED: AtomicBool = AtomicBool::new(false);

/// Whether a key typed now is timed.
pub fn timed() -> bool {
    TIMED.load(Ordering::Relaxed)
}

/// The windows that time typing, by label: managed state.
pub struct TypingTimed {
    windows: Mutex<BTreeSet<String>>,
}

// Broken on purpose, to see its test fail: the main window starts out timing.
impl Default for TypingTimed {
    fn default() -> Self {
        TypingTimed {
            windows: Mutex::new(BTreeSet::from([crate::windows::MAIN.to_owned()])),
        }
    }
}

impl TypingTimed {
    /// `window` times typing from now on, or no longer. Answers whether it did until now.
    fn set(&self, window: &str, on: bool) -> bool {
        let mut windows = self.windows.lock().unwrap_or_else(PoisonError::into_inner);
        let did = if on {
            !windows.insert(window.to_owned())
        } else {
            windows.remove(window)
        };
        TIMED.store(!windows.is_empty(), Ordering::Relaxed);
        did
    }

    #[cfg(test)]
    pub fn times(&self, window: &str) -> bool {
        self.windows
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .contains(window)
    }
}

/// Times each key typed in this window's chats from now on, or no longer.
#[tauri::command]
#[specta::specta]
pub fn time_typing(window: tauri::Window, timing: tauri::State<'_, TypingTimed>, on: bool) {
    timing.set(window.label(), on);
}

/// `window` was closed, which only hid it: it times nothing from now on, and is told so.
pub fn window_closed<R: Runtime>(window: &tauri::Window<R>) {
    let Some(timing) = window.try_state::<TypingTimed>() else {
        return;
    };
    if timing.set(window.label(), false)
        && let Err(why) = window.emit_to(window.label(), TYPING_NOT_TIMED, ())
    {
        tracing::warn!("purlis: a closed window was not told it no longer times typing: {why}");
    }
}

/// The window `label` is gone or its page loads again: it times nothing.
pub fn window_gone<R: Runtime>(app: &impl Manager<R>, label: &str) {
    // Broken on purpose, to see its test fail: the window is never forgotten.
    if let Some(timing) = app.try_state::<TypingTimed>() {
        timing.set(label, true);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::AtomicUsize;

    use tauri::Listener;
    use tauri::test::MockRuntime;

    use super::*;
    use crate::windows::MAIN;

    /// An app whose main window times typing, and how often that window was told it no longer
    /// does.
    fn timing_in_the_main_window() -> (tauri::App<MockRuntime>, Arc<AtomicUsize>) {
        let app = tauri::test::mock_builder()
            .build(tauri_context!(test = true))
            .expect("the app builds");
        app.manage(TypingTimed::default());
        let window = tauri::WebviewWindowBuilder::new(&app, MAIN, tauri::WebviewUrl::default())
            .build()
            .expect("a window");
        let told = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&told);
        window.listen(TYPING_NOT_TIMED, move |_| {
            count.fetch_add(1, Ordering::SeqCst);
        });
        app.state::<TypingTimed>().set(MAIN, true);
        assert!(app.state::<TypingTimed>().times(MAIN), "it was turned on");
        (app, told)
    }

    #[test]
    fn typing_is_timed_nowhere_as_purlis_starts() {
        assert!(!TypingTimed::default().times(MAIN));
    }

    /// The main window's close button, by the close request the system sends: it hides the window
    /// and ends nothing, so what the page holds in memory outlives it.
    #[test]
    fn the_main_windows_close_button_turns_time_typing_off_and_tells_the_window() {
        let (app, told) = timing_in_the_main_window();
        let after = Arc::new(Mutex::new(None));
        let seen = Arc::clone(&after);
        app.run_return(move |app, event| match event {
            tauri::RunEvent::Ready => app.get_window(MAIN).expect("open").close().expect("asked"),
            tauri::RunEvent::WindowEvent {
                event: tauri::WindowEvent::CloseRequested { api, .. },
                ..
            } => {
                let window = app.get_window(MAIN).expect("open");
                crate::windows::close_requested(&window, &api);
                *seen.lock().unwrap() = Some(app.state::<TypingTimed>().times(MAIN));
                // The test's app ends with its last window.
                window.destroy().expect("ended");
            }
            _ => {}
        });

        let still_timed = after.lock().unwrap().expect("the close was asked for");
        assert_eq!((still_timed, told.load(Ordering::SeqCst)), (false, 1));
    }

    #[test]
    fn a_quit_to_the_background_turns_time_typing_off_and_tells_the_window() {
        let (app, told) = timing_in_the_main_window();

        crate::lifecycle::to_the_background(app.handle(), "a trigger".to_owned());

        let still_timed = app.state::<TypingTimed>().times(MAIN);
        assert_eq!((still_timed, told.load(Ordering::SeqCst)), (false, 1));
    }

    #[test]
    fn a_window_gone_no_longer_times_typing_and_another_still_does() {
        let (app, _told) = timing_in_the_main_window();
        app.state::<TypingTimed>().set("window-1", true);

        window_gone(app.handle(), "window-1");

        let timing = app.state::<TypingTimed>();
        assert!(!timing.times("window-1"));
        assert!(timing.times(MAIN));
    }
}
