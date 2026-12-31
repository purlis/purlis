// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What a newer read of a held request is against what the person was shown** (#10785): the
//! same, tighter or greener, changed, or not read.
//!
//! - **Not read is no change.** A fact the forge did not give this time keeps what the ask shows
//!   of it ([`Facts::kept`]). A press that finds one not read performs nothing and keeps the
//!   person's yes ([`Unread`]).
//! - **Tighter or greener asks nothing again**: whoever said yes to what was shown would say yes
//!   to this too. A ruleset read where none could be, a check more that the base requires, checks
//!   that passed, an approval gained.
//! - **Every other difference asks again**, in one line that says what changed
//!   ([`Facts::asks_again`]).

use super::{Facts, LandAs, Ruleset, Seen, method_word};
use crate::forge::checks::{Ci, Judged, Required};

/// The longest name of the forge's that a line of purlis's quotes, in characters.
const NAME_LIMIT: usize = 80;

/// **What of a request a press could not read** (#10785).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unread {
    /// The repo's lock: whether a ruleset protects the base.
    Lock,
    /// The checks at its head.
    Checks,
    /// Which checks its base requires.
    Required,
}

impl Unread {
    /// What was not read, as a refusal says it.
    pub fn what(self) -> &'static str {
        match self {
            Unread::Lock => "the rules that protect its base",
            Unread::Checks => "its checks",
            Unread::Required => "which checks its base requires",
        }
    }
}

/// **What the person is asked of, and what became of that question** (#10785).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Asking {
    /// **Which question the ask puts**: another number each time a fact changed that must be
    /// asked of again. A confirmation the window has open holds while this is the same, though
    /// the row under it shows checks that passed meanwhile.
    pub question: u64,
    /// What changed since the person was last asked, in one line of purlis's.
    pub changed: Option<String>,
    /// What a press's own read could not read. Nothing is performed while there is any, and
    /// **only a read that gave the fact takes it out** ([`Asking::read`]): another press's read
    /// that came late too says nothing of it.
    pub unread: Vec<Unread>,
    /// Why the last press's read did not give the lock, in the words of that read (#11165).
    pub(super) lock_why: Option<String>,
    /// The digests the ask showed since the person was asked, each of facts no worse than the
    /// one before: a press may hand back any of them.
    pub(super) shown: Vec<String>,
    /// When the newest read the ask took was made: an older one never replaces it.
    pub(super) newest: u64,
}

impl Asking {
    /// **What the read `newer`, of a request shown as `was`, says of the facts not read**: one it
    /// gave is unread no more, and one a `press`'s read did not give is.
    pub(super) fn read(&mut self, was: &Facts, newer: &Facts, press: bool) {
        // A read older than one the ask took is no news of a fact that one missed.
        if newer.read_at >= self.newest {
            self.unread.retain(|what| !newer.gave(*what));
        }
        if press {
            self.lock_why = newer.ruleset.unread_why().map(str::to_owned);
            for what in was.left_unread(newer) {
                if !self.unread.contains(&what) {
                    self.unread.push(what);
                }
            }
        }
    }
}

pub(super) fn named(name: &str) -> String {
    crate::shown::one_line(name, NAME_LIMIT)
}

pub(super) fn named_all(names: &[String]) -> String {
    let names: Vec<String> = names.iter().map(|name| named(name)).collect();
    names.join(", ")
}

/// **The checks a refusal is about, by name**, with the words that agree with how many they are
/// (#11058).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedChecks {
    names: String,
    one: bool,
}

impl NamedChecks {
    /// The checks named `names`, of which there is at least one.
    pub fn of(names: &[String]) -> Self {
        Self {
            names: named_all(names),
            one: names.len() == 1,
        }
    }

    pub(super) fn required(&self) -> &'static str {
        if self.one {
            "a required check"
        } else {
            "required checks"
        }
    }

    pub(super) fn these(&self) -> &'static str {
        if self.one {
            "this required check"
        } else {
            "these required checks"
        }
    }

    pub(super) fn them(&self) -> &'static str {
        if self.one { "it" } else { "them" }
    }

    pub(super) fn they_pass(&self) -> &'static str {
        if self.one { "it passes" } else { "they pass" }
    }
}

impl std::fmt::Display for NamedChecks {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.names)
    }
}

impl Facts {
    /// **The checks as the row shows them**: judged by the checks the base requires, where the
    /// forge names any ([`crate::forge::checks::Checks::judged`]).
    pub fn judged(&self) -> Judged {
        self.checks.judged(&self.required)
    }

    /// **The required checks that a status alone passed where the forge would not check whose it
    /// is** (#10785): the rule names an app, the status does not say which posted it, and the
    /// sign-in can bypass the rule. While there is one, no press is offered.
    pub fn status_alone(&self) -> Vec<String> {
        if self.skips_checks == Some(true) {
            self.judged().unconfirmed
        } else {
            Vec::new()
        }
    }

    /// **Whether a fact of this read may be read by asking the forge once more**: one that came
    /// late, or that the forge failed on its own side.
    pub fn still_to_read(&self) -> bool {
        self.ruleset.still_to_read()
            || self.checks.total.is_none()
            || self.required == Required::Unread
    }

    /// Whether `self` and `other` show the person the same, whenever each was read: the one
    /// definition of it, the digest a press hands back.
    pub(super) fn shows_as(&self, other: &Facts) -> bool {
        self.digest(LandAs::Merge) == other.digest(LandAs::Merge)
    }

    /// Whether this read gave the fact `what`.
    fn gave(&self, what: Unread) -> bool {
        match what {
            Unread::Lock => !self.ruleset.still_to_read(),
            Unread::Checks => self.checks.total.is_some(),
            Unread::Required => self.required != Required::Unread,
        }
    }

    /// **What `newer` left unread that a press needs.** Checks that were unknown when the person was
    /// asked are no news where they are unknown still. The lock is needed whatever the row showed of
    /// it (#11165): a read of it that failed says nothing of whether the base is protected.
    fn left_unread(&self, newer: &Facts) -> impl Iterator<Item = Unread> {
        let shown = [
            (Unread::Lock, true),
            (Unread::Checks, self.checks.total.is_some()),
            (Unread::Required, self.required != Required::Unread),
        ];
        shown
            .into_iter()
            .filter(|(what, shown)| *shown && !newer.gave(*what))
            .map(|(what, _)| what)
    }

    /// **`newer`, with what it left unread as `self` shows it.** Checks kept so keep the time
    /// they were read too, since the row says "as of".
    pub fn kept(&self, mut newer: Facts) -> Facts {
        // A lock left unread on purpose, or failed again, is no news of one shown as unknown.
        let no_news = newer.ruleset == Ruleset::Unknown(super::LOCK_NOT_READ.to_owned())
            || matches!(self.ruleset, Ruleset::NotYet(_));
        if newer.ruleset.still_to_read() && (self.ruleset.seen() != Seen::Unknown || no_news) {
            newer.ruleset = self.ruleset.clone();
            newer.gaps.clone_from(&self.gaps);
        }
        if newer.required == Required::Unread {
            newer.required = self.required.clone();
        }
        newer.skips_checks = newer.skips_checks.or(self.skips_checks);
        if self.checks.total.is_some() && newer.checks.total.is_none() {
            newer.checks = self.checks.clone();
            newer.read_at = self.read_at;
        }
        if !newer.reviews_read {
            newer.approved_by.clone_from(&self.approved_by);
            newer.reviews_read = self.reviews_read;
        }
        newer
    }

    /// **Why the person must be asked again where the request reads as `newer`**, in one line, or
    /// `None` where whoever said yes to `self` would say yes to it: nothing changed, or only for
    /// the tighter or the greener. `newer` has what it left unread filled in ([`Self::kept`]).
    pub(super) fn asks_again(&self, newer: &Facts) -> Option<String> {
        if self.title != newer.title {
            return Some("its title changed".to_owned());
        }
        if self.author != newer.author {
            return Some("its author changed".to_owned());
        }
        if self.squash != newer.squash {
            return Some(format!(
                "the repo now merges by {}, not by {}",
                method_word(newer.squash),
                method_word(self.squash)
            ));
        }
        self.lock_asks_again(newer)
            .or_else(|| self.checks_ask_again(newer))
            .or_else(|| match (&self.approved_by, &newer.approved_by) {
                (Some(by), now) if now.as_ref() != Some(by) => {
                    Some(format!("the approval by {} no longer stands", named(by)))
                }
                _ => None,
            })
    }

    fn lock_asks_again(&self, newer: &Facts) -> Option<String> {
        let said = match (&self.ruleset, &newer.ruleset) {
            (Ruleset::Protects, Ruleset::None) => "a ruleset no longer protects its base",
            (Ruleset::None, Ruleset::Protects) => "a ruleset now protects its base",
            (Ruleset::Unknown(_) | Ruleset::NotYet(_), Ruleset::None) => {
                "no ruleset protects its base, which could not be read before"
            }
            (Ruleset::Protects | Ruleset::None, Ruleset::Unknown(_) | Ruleset::NotYet(_)) => {
                "purlis can no longer read whether a ruleset protects its base"
            }
            (Ruleset::Protects, Ruleset::Protects) | (Ruleset::None, Ruleset::None)
                if self.gaps != newer.gaps =>
            {
                "the repo's lock changed"
            }
            _ => return None,
        };
        Some(said.to_owned())
    }

    fn checks_ask_again(&self, newer: &Facts) -> Option<String> {
        if let Required::Named(was) = &self.required {
            let now: &[_] = match &newer.required {
                Required::Named(now) => now,
                Required::Unnamed | Required::Unread => &[],
                Required::Refused(_) | Required::Unreadable(_) => {
                    let said = "purlis can no longer read which checks its base requires";
                    return Some(said.to_owned());
                }
            };
            let dropped: Vec<String> = was
                .iter()
                .filter(|one| !now.contains(one))
                .map(|one| one.name.clone())
                .collect();
            if !dropped.is_empty() {
                return Some(format!(
                    "its base no longer requires {}",
                    named_all(&dropped)
                ));
            }
        }
        let (was, now) = (self.judged(), newer.judged());
        // A row that judges every check alike names none of them: its word said one had failed.
        if was.by_required || was.ci != Ci::Failed {
            let red: Vec<String> = now
                .red()
                .filter(|name| !was.red().any(|had| had == *name))
                .cloned()
                .collect();
            if !red.is_empty() {
                return Some(format!("{} failed", named_all(&red)));
            }
        }
        // One waited for offered no press, so no yes was given over it.
        let unconfirmed: Vec<String> = now
            .unconfirmed
            .iter()
            .filter(|name| !was.unconfirmed.contains(name) && !was.waiting.contains(name))
            .cloned()
            .collect();
        if !unconfirmed.is_empty() {
            let had_passed = |name: &String| {
                let required = matches!(&self.required, Required::Named(named)
                    if named.iter().any(|one| one.name == *name));
                required && self.checks.total.is_some() && !was.failed.contains(name)
            };
            let tells = if unconfirmed.iter().all(had_passed) {
                "can no longer tell"
            } else {
                "can't tell"
            };
            return Some(format!(
                "purlis {tells} which app passed {}",
                named_all(&unconfirmed)
            ));
        }
        (was.ci != now.ci && now.ci != Ci::Passed).then(|| {
            format!(
                "its checks went from {} to {}",
                was.ci.word(),
                now.ci.word()
            )
        })
    }
}
