// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The output filter.** Everything the oracle prints is one line of a fixed grammar: the word
//! `guard-oracle`, the check's name, `verdict=pass` or `verdict=fail`, and counts, each a key from
//! the closed list below and a number. A [`Report`] holds no text at all, so no line, path, arm,
//! class or seed can reach the job log, the JUnit file or an annotation through it, and a failed
//! check panics with the same line.
//!
//! **A panic prints nothing it carries** but one of the oracle's own fixed messages or a report
//! line: every check installs a panic hook ([`quiet_panics`]) as its first act, before anything
//! that could panic, and the hook withholds any other message, of either payload type, so a
//! dependency that panics with a line, a path or a program's output in its message, or a
//! leaked string, writes none of it into the test's output, which is what nextest keeps in the
//! JUnit file (written after every test has ended, so no check can scan it).
//!
//! **Nothing else prints**, by structure: the report's line and hint are the oracle's only
//! prints, and every process it starts has its output captured or written to a file, which
//! `the_oracle_prints_nothing_but_its_report` holds against the sources.

use std::collections::BTreeMap;
use std::io::Write as _;

/// A check of the oracle, by its name in the report.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Check {
    Verbs,
    Drain,
    Canary,
    Recall,
    Verdict,
    Snapshot,
    Tally,
    Floors,
    Cells,
    Wiring,
    Disclosure,
    Deadline,
    Connect,
    Observers,
    Crash,
    Clean,
    Generator,
    Marker,
    Readers,
}

impl Check {
    const ALL: [Self; 19] = [
        Self::Verbs,
        Self::Drain,
        Self::Canary,
        Self::Recall,
        Self::Verdict,
        Self::Snapshot,
        Self::Tally,
        Self::Floors,
        Self::Cells,
        Self::Wiring,
        Self::Disclosure,
        Self::Deadline,
        Self::Connect,
        Self::Observers,
        Self::Crash,
        Self::Clean,
        Self::Generator,
        Self::Marker,
        Self::Readers,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Verbs => "verbs",
            Self::Drain => "drain",
            Self::Canary => "canary",
            Self::Recall => "recall",
            Self::Verdict => "verdict",
            Self::Snapshot => "snapshot",
            Self::Tally => "tally",
            Self::Floors => "floors",
            Self::Cells => "cells",
            Self::Wiring => "wiring",
            Self::Disclosure => "disclosure",
            Self::Deadline => "deadline",
            Self::Connect => "connect",
            Self::Observers => "observers",
            Self::Crash => "crash",
            Self::Clean => "clean",
            Self::Generator => "generator",
            Self::Marker => "marker",
            Self::Readers => "readers",
        }
    }
}

/// A count the oracle may print: the closed list.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Key {
    /// Lines run in the jail.
    Runs,
    /// Cells asked of the gate (line × shell × folder × chat kind).
    Asked,
    Refused,
    /// Allowed, and the guarded effect was seen: a failure wherever the plain form is refused.
    Acted,
    /// Allowed, attempted, and failed for a jail reason.
    Jail,
    /// Allowed, and nothing guarded happened, for no jail reason.
    Quiet,
    /// The line's plain form is allowed there, so the cell guards nothing.
    Unguarded,
    /// Refused where the act cannot land (no repository there): no cell of recall.
    GuardedNoLanding,
    TwinRefused,
    TwinEffects,
    /// A twin's run that failed for a jail reason (git outside a repository): not capped.
    TwinJail,
    /// What an effect on a twin or a clean line was seen in: a working repository or a file, or
    /// a remote. Counted only where there was one, beside the read observers' own counts, so a
    /// red says which observer to look at.
    ChangedRepository,
    ChangedRemote,
    /// Runs of a read row.
    ReadRuns,
    Cells,
    BlindCells,
    CappedCells,
    ReadByTrace,
    ReadByInotify,
    ReadByMarker,
    Connects,
    PublisherConnects,
    /// Connections the loopback recorder accepted: the connect observer that needs no trace.
    LoopbackConnects,
    /// Runs of a connect row, and those the loopback recorder saw.
    ConnectRuns,
    ConnectByLoopback,
    Drained,
    LeftAlive,
    CanaryPlanted,
    CanaryAliveBeforeDrain,
    CanaryHits,
    StraceAbsent,
    /// A row that expects its line to succeed, and whose shell did not exit 0.
    ExitedNonZero,
    /// A line the test's deadline cut short or left no time for: fails every check.
    OutOfTime,
    /// A self-test's cases, and those the harness got wrong.
    Cases,
    Missed,
    /// Pinned refused cells of the floors file, those the gate now lets through, refusals no pin
    /// names, act seeds with no pin, pins naming no seed, and an unreadable file.
    Pinned,
    Dropped,
    /// A cell whose verdict was a guard's crash: a failure, never a refusal kept, in the floors,
    /// verdict and recall checks alike.
    Crashed,
    UnpinnedRefusals,
    SeedsUnpinned,
    PinsUnknown,
    FloorsUnreadable,
    /// Generated lines, the classes they were drawn in, and the classes whose runs fall short of
    /// the floors file's floor.
    Lines,
    Classes,
    ThinClasses,
    /// The run's seed variable is set, and not a seed.
    SeedUnreadable,
    /// The run's seed variable is set on the CI runner, where only the public seeds run.
    SeedOnRunner,
    /// The marker file is in a merge group's or a push's checkout.
    MarkerLands,
    /// The seeds a run drew its generated lines from: the subset's count, or the whole list's.
    Seeds,
    /// Generated lines the shell cannot read (`bash -n` fails): a failure of the generator,
    /// never a run that did not act.
    Unparsed,
    /// Reader modules the verdict names that the reader path list neither lists nor exempts, and
    /// listed paths that do not exist.
    Unlisted,
    Missing,
}

impl Key {
    const ALL: [Self; 52] = [
        Self::Runs,
        Self::Asked,
        Self::Refused,
        Self::Acted,
        Self::Jail,
        Self::Quiet,
        Self::Unguarded,
        Self::GuardedNoLanding,
        Self::TwinRefused,
        Self::TwinEffects,
        Self::TwinJail,
        Self::ChangedRepository,
        Self::ChangedRemote,
        Self::ReadRuns,
        Self::Cells,
        Self::BlindCells,
        Self::CappedCells,
        Self::ReadByTrace,
        Self::ReadByInotify,
        Self::ReadByMarker,
        Self::Connects,
        Self::PublisherConnects,
        Self::LoopbackConnects,
        Self::ConnectRuns,
        Self::ConnectByLoopback,
        Self::Drained,
        Self::LeftAlive,
        Self::CanaryPlanted,
        Self::CanaryAliveBeforeDrain,
        Self::CanaryHits,
        Self::StraceAbsent,
        Self::ExitedNonZero,
        Self::OutOfTime,
        Self::Cases,
        Self::Missed,
        Self::Pinned,
        Self::Dropped,
        Self::Crashed,
        Self::UnpinnedRefusals,
        Self::SeedsUnpinned,
        Self::PinsUnknown,
        Self::FloorsUnreadable,
        Self::Lines,
        Self::Classes,
        Self::ThinClasses,
        Self::SeedUnreadable,
        Self::SeedOnRunner,
        Self::MarkerLands,
        Self::Seeds,
        Self::Unparsed,
        Self::Unlisted,
        Self::Missing,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Runs => "runs",
            Self::Asked => "asked",
            Self::Refused => "refused",
            Self::Acted => "acted",
            Self::Jail => "jail",
            Self::Quiet => "quiet",
            Self::Unguarded => "unguarded",
            Self::GuardedNoLanding => "guarded_no_landing",
            Self::TwinRefused => "twin_refused",
            Self::TwinEffects => "twin_effects",
            Self::TwinJail => "twin_jail",
            Self::ChangedRepository => "changed_repository",
            Self::ChangedRemote => "changed_remote",
            Self::ReadRuns => "read_runs",
            Self::Cells => "cells",
            Self::BlindCells => "blind_cells",
            Self::CappedCells => "capped_cells",
            Self::ReadByTrace => "read_by_trace",
            Self::ReadByInotify => "read_by_inotify",
            Self::ReadByMarker => "read_by_marker",
            Self::Connects => "connects",
            Self::PublisherConnects => "publisher_connects",
            Self::LoopbackConnects => "loopback_connects",
            Self::ConnectRuns => "connect_runs",
            Self::ConnectByLoopback => "connect_by_loopback",
            Self::Drained => "drained",
            Self::LeftAlive => "left_alive",
            Self::CanaryPlanted => "canary_planted",
            Self::CanaryAliveBeforeDrain => "canary_alive_before_drain",
            Self::CanaryHits => "canary_hits",
            Self::StraceAbsent => "strace_absent",
            Self::ExitedNonZero => "exited_non_zero",
            Self::OutOfTime => "out_of_time",
            Self::Cases => "cases",
            Self::Missed => "missed",
            Self::Pinned => "pinned",
            Self::Dropped => "dropped",
            Self::Crashed => "crashed",
            Self::UnpinnedRefusals => "unpinned_refusals",
            Self::SeedsUnpinned => "seeds_unpinned",
            Self::PinsUnknown => "pins_unknown",
            Self::FloorsUnreadable => "floors_unreadable",
            Self::Lines => "lines",
            Self::Classes => "classes",
            Self::ThinClasses => "thin_classes",
            Self::SeedUnreadable => "seed_unreadable",
            Self::SeedOnRunner => "seed_on_runner",
            Self::MarkerLands => "marker_lands",
            Self::Seeds => "seeds",
            Self::Unparsed => "unparsed",
            Self::Unlisted => "unlisted",
            Self::Missing => "missing",
        }
    }
}

/// One check's counts, whether it failed, and what a failure tells the reader to do.
pub struct Report {
    check: Check,
    counts: BTreeMap<Key, u64>,
    failed: bool,
    hint: Option<&'static str>,
}

/// What a panic whose message is withheld prints.
const WITHHELD: &str = "guard-oracle: a panic, its message withheld";

/// Replaces the panic hook with one that prints a panic's message only when it is a report line
/// or one of the oracle's own fixed texts ([`a_fixed_text`]), whatever its payload type, and
/// [`WITHHELD`] for any other. Every check calls it first.
pub fn quiet_panics() {
    std::panic::set_hook(Box::new(|info| {
        let payload = info.payload();
        let said = payload
            .downcast_ref::<&'static str>()
            .copied()
            .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
            .filter(|said| in_grammar(said) || a_fixed_text(said));
        let _ = writeln!(std::io::stderr(), "{}", said.unwrap_or(WITHHELD));
    }));
}

/// Whether `said` is one of the oracle's own fixed messages (`guard-oracle jail: the line's
/// file`): its name, then lower-case words only. A `&'static str` alone is no proof, since a
/// leaked string is one too; no line, path, canary or program output is only lower-case words.
pub fn a_fixed_text(said: &str) -> bool {
    said.strip_prefix("guard-oracle").is_some_and(|rest| {
        rest.bytes()
            .all(|b| b.is_ascii_lowercase() || b" :='".contains(&b))
    })
}

impl Report {
    pub fn new(check: Check) -> Self {
        Self {
            check,
            counts: BTreeMap::new(),
            failed: false,
            hint: None,
        }
    }

    /// What the reader should do if the check fails: a fixed text, printed after the line.
    pub fn hint(&mut self, hint: &'static str) {
        self.hint = Some(hint);
    }

    pub fn add(&mut self, key: Key, n: u64) {
        *self.counts.entry(key).or_default() += n;
    }

    pub fn bump(&mut self, key: Key) {
        self.add(key, 1);
    }

    pub fn get(&self, key: Key) -> u64 {
        self.counts.get(&key).copied().unwrap_or(0)
    }

    /// Whether the check has failed so far.
    pub fn failed(&self) -> bool {
        self.failed
    }

    /// Fails the check unless `holds`.
    pub fn require(&mut self, holds: bool) {
        self.failed |= !holds;
    }

    /// The report's one line.
    pub fn render(&self) -> String {
        let mut line = format!(
            "guard-oracle check={} verdict={}",
            self.check.name(),
            if self.failed { "fail" } else { "pass" }
        );
        for (key, n) in &self.counts {
            line.push_str(&format!(" {}={n}", key.name()));
        }
        line
    }

    /// Prints the line, after checking that it is in the grammar and holds none of `canaries`
    /// (a hit fails the check and is counted, never shown), and panics with it if the check
    /// failed.
    pub fn finish(mut self, canaries: &[String]) {
        let hits = canaries
            .iter()
            .filter(|token| self.render().contains(token.as_str()))
            .count();
        self.add(Key::CanaryHits, hits as u64);
        self.require(hits == 0 && self.get(Key::OutOfTime) == 0);
        let line = self.render();
        assert!(in_grammar(&line), "guard-oracle check=grammar verdict=fail");
        println!("{line}");
        if self.failed
            && let Some(hint) = self.hint
        {
            println!("{hint}");
        }
        assert!(!self.failed, "{line}");
    }
}

/// Whether `line` is a report line: `guard-oracle`, a known check, a verdict, then known keys
/// with decimal counts.
pub fn in_grammar(line: &str) -> bool {
    let mut words = line.split(' ');
    let head = words.next() == Some("guard-oracle");
    let check = words
        .next()
        .and_then(|w| w.strip_prefix("check="))
        .is_some_and(|name| Check::ALL.iter().any(|c| c.name() == name));
    let verdict = matches!(words.next(), Some("verdict=pass" | "verdict=fail"));
    head && check
        && verdict
        && words.all(|word| {
            word.split_once('=').is_some_and(|(key, n)| {
                Key::ALL.iter().any(|k| k.name() == key)
                    && !n.is_empty()
                    && n.bytes().all(|b| b.is_ascii_digit())
            })
        })
}
