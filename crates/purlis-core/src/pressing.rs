// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What a person's press waits for** (#10977): a press such as Push runs git and asks a forge
//! one step after another, and on a busy machine or a slow network each step can take long.
//! [`waits`] names a step: whoever [`watched`] the press is told whether it waits for git or for
//! a forge, and the step is timed as a phase of the press ([`crate::opening::phase`]).
//!
//! Kept on the press's own thread, as the phases are, so no signature carries it.

use std::cell::RefCell;
use std::rc::Rc;

use crate::forge::Kind;

type Tell = Rc<dyn Fn(On)>;

thread_local! {
    static WATCHED: RefCell<Option<Tell>> = const { RefCell::new(None) };
}

/// What a step waits for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum On {
    Git,
    Forge(Kind),
}

impl On {
    /// Its name, as the window says it.
    pub fn name(self) -> &'static str {
        match self {
            On::Git => "git",
            On::Forge(kind) => kind.display(),
        }
    }
}

/// Runs `work`, telling `tell` what each step it [`waits`] in on this thread waits for.
pub fn watched<T>(tell: impl Fn(On) + 'static, work: impl FnOnce() -> T) -> T {
    /// Puts back what was watching, however the work ends.
    struct Restore(Option<Tell>);
    impl Drop for Restore {
        fn drop(&mut self) {
            let before = self.0.take();
            WATCHED.with_borrow_mut(|watched| *watched = before);
        }
    }
    let _restore = Restore(WATCHED.with_borrow_mut(|watched| watched.replace(Rc::new(tell))));
    work()
}

/// Runs `work`, the step `name` of a press, which waits for `on`.
pub fn waits<T>(on: On, name: &str, work: impl FnOnce() -> T) -> T {
    // Taken out before it is told, so what it does may itself wait.
    if let Some(tell) = WATCHED.with_borrow(Clone::clone) {
        tell(on);
    }
    crate::opening::phase(name, work)
}
