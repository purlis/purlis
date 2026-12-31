// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A window gives its project's home what it masks, and says when that is all** (#10619, ADR
//! 0134): the window's half of [`super::word`].

use std::time::Duration;

use super::word::{A_WORD_STANDS_FOR, Said};
use super::{HomeHolds, Telling};
use crate::secrets::seen;
use crate::secrets::seen::given::{Masks, Part};

/// How often a window that is there says its word again: well inside [`A_WORD_STANDS_FOR`], so one
/// that is late once is still relied on.
pub const SAID_AGAIN_EVERY: Duration = Duration::from_secs(A_WORD_STANDS_FOR.as_secs() / 3);

/// What this process masks, as a window reads it.
pub trait Known {
    /// A number that is another each time what is masked changed.
    fn generation(&self) -> u64;
    /// What is masked now; none where a value could not be kept.
    fn masks(&self) -> Option<Masks>;
}

/// What this process masks.
pub struct Here;

impl Known for Here {
    fn generation(&self) -> u64 {
        seen::generation()
    }

    fn masks(&self) -> Option<Masks> {
        Masks::now()
    }
}

/// Tells the home, with one part of what is masked where there is one.
pub type Tell<'a> = &'a dyn Fn(Telling, Option<&Part>) -> Result<HomeHolds, String>;

/// **What a window has given one home.** Another home, or one that refused a telling, is given all
/// of it anew, by another of these.
#[derive(Debug, Default)]
pub struct Gives {
    /// [`HomeHolds::lines_ended`], as the home last said it.
    ended: Option<u64>,
    /// [`HomeHolds::since`], as the home said it.
    since: Option<u64>,
    given: Option<List>,
}

/// The list a home has now.
#[derive(Debug)]
struct List {
    name: String,
    masks: Masks,
    generation: u64,
}

impl Gives {
    /// The home answered `holds`.
    pub fn home_said(&mut self, holds: &HomeHolds) {
        self.ended = holds.lines_ended;
        self.since = holds.since;
    }

    /// When the home began, in milliseconds since 1970: none until one that takes masks said so,
    /// and no chat is said to be known to it before.
    pub fn since(&self) -> Option<u64> {
        self.ended.and(self.since)
    }

    /// What the home last said had ended, to be read **before** anything the word is about is
    /// ([`Self::says`]); none where it takes no masks.
    pub fn ended(&self) -> Option<u64> {
        self.ended
    }

    /// Whether the home has all this window masked when it was last given any.
    pub fn has_given(&self) -> bool {
        self.given.is_some()
    }

    /// **Gives the home what `known` masks that it was not given, then tells it `facts` and says
    /// that is all, in one telling**, as of `ended` ([`Self::ended`]), read before `facts` were. So
    /// no fact is told before the masks it relies on are there. Answers what the home holds, where
    /// it was told anything, and whether it is to be done again at once, as more has ended since.
    ///
    /// `facts` are told with no word where the home takes no masks, or this window could not keep
    /// a value: what it said before is then not said again.
    pub fn says(
        &mut self,
        ended: Option<u64>,
        facts: Telling,
        known: &dyn Known,
        tell: Tell<'_>,
    ) -> Result<(Option<HomeHolds>, bool), String> {
        let word = match ended {
            Some(ended) => self.word(ended, known, tell)?,
            None => None,
        };
        let telling = Telling { word, ..facts };
        if telling == Telling::default() {
            return Ok((None, false));
        }
        let holds = tell(telling, None)?;
        self.home_said(&holds);
        // One heard from for the first time is given the masks at once.
        let again = self.ended.is_some() && self.ended != ended;
        Ok((Some(holds), again))
    }

    /// The word that the home has all `known` masks, once it was given it; none where that cannot
    /// be said.
    fn word(
        &mut self,
        ended: u64,
        known: &dyn Known,
        tell: Tell<'_>,
    ) -> Result<Option<Said>, String> {
        // Before the masks: what is learned as they are read is given the next time.
        let generation = known.generation();
        if self.given.as_ref().map(|given| given.generation) != Some(generation) {
            let Some(masks) = known.masks() else {
                self.given = None;
                return Ok(None);
            };
            self.gives(masks, generation, tell)?;
        }
        Ok(self.given.as_ref().map(|given| Said {
            list: given.name.clone(),
            ended,
            last: false,
        }))
    }

    /// Gives what of `masks` the home was not given.
    fn gives(&mut self, masks: Masks, generation: u64, tell: Tell<'_>) -> Result<(), String> {
        let (onto, more) = match &self.given {
            None => (None, masks.clone()),
            Some(given) => (Some(given.name.clone()), masks.without(&given.masks)),
        };
        let name = match onto {
            Some(name) if more.is_empty() => name,
            onto => {
                let list = more.as_a_list(onto);
                for part in &list.parts {
                    tell(Telling::default(), Some(part))?;
                }
                list.name
            }
        };
        self.given = Some(List {
            name,
            masks,
            generation,
        });
        Ok(())
    }
}

#[cfg(test)]
#[path = "gives_tests.rs"]
mod tests;
