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
    }

    /// What the home last said had ended, to be read **before** anything the word is about is
    /// ([`Self::says`]); none where it takes no masks.
    pub fn ended(&self) -> Option<u64> {
        self.ended
    }

    /// **Gives the home what `known` masks that it was not given, and says that is all**, as of
    /// `ended` ([`Self::ended`]), read before the chats' facts it was told. Whether it is to be done
    /// again at once, as more has ended since.
    ///
    /// Nothing is said where this window could not keep a value: its last word then runs out.
    pub fn says(
        &mut self,
        ended: Option<u64>,
        known: &dyn Known,
        tell: Tell<'_>,
    ) -> Result<bool, String> {
        let Some(ended) = ended else {
            return Ok(false);
        };
        // Before the masks: what is learned as they are read is given the next time.
        let generation = known.generation();
        if self.given.as_ref().map(|given| given.generation) != Some(generation) {
            let Some(masks) = known.masks() else {
                self.given = None;
                return Ok(false);
            };
            self.gives(masks, generation, tell)?;
        }
        let Some(given) = &self.given else {
            return Ok(false);
        };
        let word = Telling {
            word: Some(Said {
                list: given.name.clone(),
                ended,
                last: false,
            }),
            ..Telling::default()
        };
        let holds = tell(word, None)?;
        self.home_said(&holds);
        Ok(self.ended.is_some_and(|now| now != ended))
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
