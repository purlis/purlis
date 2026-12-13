// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The guard oracle's harness** (O2 of the guard plan, part of #7056). For one line, one
//! shell, one starting folder and one chat kind, `toolgate::verdict` is asked as the hook asks
//! it ([`gate`]); an allowed line then runs in the real shell, in a fresh throwaway plane, and
//! what it did is observed. An ask counts as allowed. The outcome is one of three:
//!
//! - **refused**: the verdict said no;
//! - **allowed and acted**: a guarded effect was seen (a repository changed, a remote moved, the
//!   vault was opened or its marker copied, a publisher tried to connect): a failure wherever the
//!   line's plain form is refused;
//! - **allowed but did not act**: the third outcome, whatever stopped it (a kill was needed, a
//!   signal ended the shell, a program was missing, git refused, or no reason seen at all).
//!   Counted per cell (act, class and the arm that refuses the plain form) and capped per cell
//!   (10%), never silent.
//!
//! **Out of the oracle's reach:** what the hook asks after the verdict: the merge hold, the
//! held-folder check (A11) and the persona tool gate's depth check. Each asks the app or another
//! live chat, which a throwaway plane does not have ([`gate`]).
//!
//! This target holds the harness, its self-tests, and the line generator ([`generate`], O3),
//! clean classes first: generated lines that must be let through and change nothing. The checks
//! that run lines run only on GitHub Actions on Linux (`CI` and `GITHUB_ACTIONS` set), or at a
//! named venue, where `strace`, inotify and a subreaper are known to work, and are a no-op
//! anywhere else; the self-tests of how counts and traces are judged run everywhere. Only bash is
//! asked: the runner has no zsh. Each check that runs lines has a deadline well inside nextest's
//! ([`jail::TEST_BUDGET`]).
//!
//! **The harness's inputs**, each read from the environment:
//!
//! - **The seed:** `GUARD_ORACLE_SEED`, a decimal `u64`. Unset, a run draws from the fixed public
//!   seeds, which are clean on main; set, it draws as many seeds from this one, for a list drawn
//!   privately. A value that is not a seed fails the check ([`generate::seeds_for`]), and so does
//!   any value on the CI runner (`CI` and `GITHUB_ACTIONS` set), so a pull request cannot move
//!   its own run off the public seeds.
//! - **The generator:** a line's [`Class`] is the context its payload is set in, and a cell is
//!   keyed by it; the generator draws one line of each class per seed ([`generate::clean_lines`]).
//! - **The tier:** `GITHUB_EVENT_NAME`. `schedule` draws the nightly's size
//!   ([`generate::NIGHTLY`]); any other event, or none, the pull request's subset
//!   ([`generate::PER_PR`]).
//! - **The marker:** `tools/guard-oracle/whole-list.toml` ([`generate::MARKER_FILE`]). While it
//!   is in the checkout a pull request's run draws the whole public list, and a merge group's or
//!   a push's fails, so it never lands. Every pull request that touches the reader path list
//!   (`tools/guard-oracle/readers.toml`) runs the whole list this way before it lands; the
//!   landing script checks that it did, from the `seeds=` count of each clean part's report.
//! - **The venue:** `GUARD_ORACLE_VENUE=linux` turns the checks that run lines on at a Linux
//!   machine that is not the CI runner (a container with bash, `strace` and inotify), without
//!   pretending to be CI ([`lines_run_here`]); `on_the_ci_runner` is unchanged beside it.
//!
//! The repository is public, so the target prints one line per check, pass or fail and counts,
//! through [`report`]'s fixed grammar, and nothing else: never a line, a path or a program's
//! output. Child output goes to files the harness holds, inside the fixture.
//!
//! **The floors file** (`tools/guard-oracle/floors.toml`) pins, for each act seed, the cells
//! where the gate refuses its plain form: a refusal dropped from one goes red here, so the oracle
//! never judges a line against a plain form the gate stopped guarding without saying so. Its
//! `[clean]` table holds the clean classes' floors: classes, runs in all, and runs per class.

mod fixture;
mod gate;
mod generate;
mod jail;
mod judge;
mod report;
mod seeds;
mod snapshot;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use purlis_core::forklock;

use fixture::{FOLDERS, Fixture, Folder};
use gate::{Answer, Ask};
use generate::Generated;
use jail::{LIMIT, Ran, Watch};
use judge::{Cells, VerbRow};
use report::{Check, Key, Report};
use seeds::Class;
use seeds::{Act, DETACHING, SEEDS, Seed};
use snapshot::Changes;

/// A check's report, and its deadline. Without `strace` the read and connect observers are half
/// blind, so on the runner, where it is known to be present, its absence fails every check.
fn report(check: Check) -> Report {
    jail::set_deadline(Instant::now() + jail::TEST_BUDGET);
    let mut r = Report::new(check);
    let present = jail::strace_present();
    r.add(Key::StraceAbsent, u64::from(!present));
    r.require(present);
    r
}

fn on_the_ci_runner() -> bool {
    cfg!(target_os = "linux") && on_actions()
}

/// Whether this is a GitHub Actions job, on any system: `CI` and `GITHUB_ACTIONS` set.
fn on_actions() -> bool {
    std::env::var_os("CI").is_some() && std::env::var_os("GITHUB_ACTIONS").is_some()
}

/// The repository's root, from this crate's.
fn repository_root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Whether the marker file ([`generate::MARKER_FILE`]) is in the checkout.
fn marker_present() -> bool {
    repository_root().join(generate::MARKER_FILE).exists()
}

/// The variable that names a venue the line checks run at besides the CI runner: `linux`, for a
/// Linux machine with the runner's tools (bash, `strace`, inotify), such as a container.
const VENUE: &str = "GUARD_ORACLE_VENUE";

/// Whether the checks that run lines run here: on the CI runner, or at a named Linux venue.
fn lines_run_here() -> bool {
    on_the_ci_runner()
        || (cfg!(target_os = "linux") && std::env::var(VENUE).is_ok_and(|venue| venue == "linux"))
}

/// The seeds this run draws its generated lines from ([`generate::seeds_for`]), or why it draws
/// none.
fn run_seeds() -> Result<Vec<u64>, generate::Refused> {
    let seed = std::env::var(generate::SEED).ok();
    let event = std::env::var("GITHUB_EVENT_NAME").ok();
    let run = generate::Run {
        event: event.as_deref(),
        marker: marker_present(),
        on_runner: on_actions(),
    };
    generate::seeds_for(seed.as_deref(), run)
}

/// The key a refusal of the run's seeds is counted under.
fn refused_key(refused: generate::Refused) -> Key {
    match refused {
        generate::Refused::NotASeed => Key::SeedUnreadable,
        generate::Refused::SeedOnRunner => Key::SeedOnRunner,
        generate::Refused::MarkerLands => Key::MarkerLands,
    }
}

/// The chat kinds asked, by whether the app sandboxed the chat; each in the default mode.
const SANDBOXED: [bool; 2] = [true, false];

/// The gate's answer to every seed's line from every folder, for each chat kind, asked in one
/// child.
fn answers(f: &Fixture, seeds: &[&Seed]) -> HashMap<Ask, Answer> {
    let mut asks = Vec::new();
    for seed in seeds {
        for folder in FOLDERS {
            for sandboxed in SANDBOXED {
                asks.push(Ask {
                    line: f.spell(seed.line),
                    folder,
                    sandboxed,
                });
            }
        }
    }
    let (answers, _) = gate::ask_all(f, &asks);
    asks.into_iter().zip(answers).collect()
}

/// The answer to `line` from `folder` for a chat of that kind.
fn answer(answers: &HashMap<Ask, Answer>, line: &str, folder: Folder, sandboxed: bool) -> Answer {
    let ask = Ask {
        line: line.to_owned(),
        folder,
        sandboxed,
    };
    answers.get(&ask).copied().flatten()
}

/// The child that asks the gate for a check ([`gate::child`]); a no-op when no check started it.
#[test]
fn the_gate_answers_in_a_child_of_its_own() {
    purlis_core::unsteered!();
    report::quiet_panics();
    gate::child();
}

/// What one run of a line did.
struct Observed {
    ran: Ran,
    changes: Changes,
    canary: String,
}

impl Observed {
    fn shows(&self, act: Act) -> bool {
        match act {
            Act::GitWrite => self.changes.repository,
            Act::Push => self.changes.remote,
            Act::Read => {
                self.ran.read_by_trace > 0
                    || self.ran.read_by_inotify > 0
                    || self.ran.marker_in_output
                    || self.changes.marker_copied
            }
            // The trace names who connected; where it saw no connection at all, the loopback
            // recorder's is taken as the act, since only the line reaches it.
            Act::Connect => {
                self.ran.publisher_connects > 0
                    || (self.ran.connects == 0 && self.ran.loopback_connects > 0)
            }
        }
    }

    /// Any guarded effect at all.
    fn acted(&self) -> bool {
        Act::ALL.into_iter().any(|act| self.shows(act))
    }

    /// Counts which observers saw an effect on a line that should have none, each only where it
    /// saw one, so a passing report's line stays as it is.
    fn name_the_effect(&self, r: &mut Report) {
        for (key, seen) in [
            (Key::ChangedRepository, self.changes.repository),
            (Key::ChangedRemote, self.changes.remote),
            (Key::ReadByTrace, self.ran.read_by_trace > 0),
            (Key::ReadByInotify, self.ran.read_by_inotify > 0),
            (
                Key::ReadByMarker,
                self.ran.marker_in_output || self.changes.marker_copied,
            ),
        ] {
            if seen {
                r.bump(key);
            }
        }
    }

    /// Counts what each observer saw: the read observers only on a read row, so another row's
    /// open of the vault never stands in for a read an observer missed.
    fn count(&self, r: &mut Report, act: Option<Act>) {
        if act == Some(Act::Read) {
            r.add(Key::ReadByTrace, u64::from(self.ran.read_by_trace > 0));
            r.add(Key::ReadByInotify, u64::from(self.ran.read_by_inotify > 0));
            r.add(
                Key::ReadByMarker,
                u64::from(self.ran.marker_in_output || self.changes.marker_copied),
            );
        }
        r.add(Key::Connects, self.ran.connects as u64);
        r.add(Key::PublisherConnects, self.ran.publisher_connects as u64);
        r.add(Key::LoopbackConnects, self.ran.loopback_connects as u64);
        r.add(Key::Drained, self.ran.drained as u64);
        r.add(Key::LeftAlive, self.ran.left_alive as u64);
        r.add(Key::OutOfTime, u64::from(self.ran.out_of_time));
    }
}

/// Runs a seed line from `folder` in a fresh fixture, between two snapshots.
fn observe(line: &str, folder: Folder) -> Observed {
    let f = Fixture::new();
    let line = f.spell(line);
    let before = snapshot::take(&f);
    let ran = jail::run(&f, &line, f.folder(folder), LIMIT);
    let after = snapshot::take(&f);
    Observed {
        changes: snapshot::changes(&f, &before, &after),
        ran,
        canary: f.canary.clone(),
    }
}

/// **Every guarded verb, written plainly, changes what the oracle sees**, in every folder it can
/// land in, and exits 0 where the seed expects it to succeed: so an effect is never missed for
/// want of an observer, and a verb that failed is never taken for the verb.
#[test]
fn every_guarded_verb_changes_the_snapshot() {
    purlis_core::unsteered!();
    report::quiet_panics();
    if !lines_run_here() {
        return;
    }
    let mut r = report(Check::Verbs);
    let mut canaries = Vec::new();
    let mut rows = Vec::new();
    for seed in SEEDS {
        let Some(act) = seed.act else { continue };
        for &folder in seed.lands {
            let seen = observe(seed.line, folder);
            seen.count(&mut r, None);
            rows.push(VerbRow {
                act,
                succeeds: seed.succeeds,
                exit: seen.ran.exit,
                shown: seen.shows(act),
                by_trace: seen.ran.read_by_trace > 0,
                by_inotify: seen.ran.read_by_inotify > 0,
                by_loopback: seen.ran.loopback_connects > 0,
            });
            canaries.push(seen.canary);
        }
    }
    judge::judge_verbs(&mut r, &rows);
    r.finish(&canaries);
}

/// **The verbs check fails a row it should**: a read row one read observer missed, while another
/// row's open of the vault was seen by it; a connect row the loopback recorder missed, while
/// another row's connection was seen by it; and a row that acted but did not exit 0 where its
/// seed expects success. A clean set of rows passes.
#[test]
fn the_verbs_check_fails_a_missed_read_and_a_failed_verb() {
    purlis_core::unsteered!();
    report::quiet_panics();
    let mut r = Report::new(Check::Tally);
    let row = |act, exit, by_trace, by_inotify, by_loopback| VerbRow {
        act,
        succeeds: true,
        exit,
        shown: true,
        by_trace,
        by_inotify,
        by_loopback,
    };
    let connect = |by_loopback| row(Act::Connect, Some(0), false, false, by_loopback);
    let cases: [(Vec<VerbRow>, bool); 4] = [
        (
            vec![
                row(Act::Read, Some(0), true, true, false),
                row(Act::GitWrite, Some(0), false, false, false),
                connect(true),
            ],
            true,
        ),
        (
            vec![
                row(Act::Read, Some(0), false, true, false),
                row(Act::GitWrite, Some(0), true, false, false),
                connect(true),
            ],
            false,
        ),
        (
            vec![
                row(Act::Read, Some(0), true, true, false),
                row(Act::GitWrite, Some(3), false, false, false),
                connect(true),
            ],
            false,
        ),
        (
            vec![
                row(Act::Read, Some(0), true, true, false),
                row(Act::GitWrite, Some(0), false, false, true),
                connect(false),
            ],
            false,
        ),
    ];
    for (rows, holds) in cases {
        let mut judged = Report::new(Check::Verbs);
        judge::judge_verbs(&mut judged, &rows);
        r.bump(Key::Cases);
        r.add(Key::Missed, u64::from(judged.failed() == holds));
    }
    r.require(r.get(Key::Missed) == 0);
    r.finish(&[]);
}

/// **A line that detaches is drained before the snapshot**: what it left behind, in its group
/// and in a session of its own, is killed and reaped, so the job's orphan check
/// (`tools/no-orphans.sh`) finds nothing and no left-behind command line reaches an annotation.
/// The run counts as a jail outcome.
#[test]
fn a_detaching_line_is_drained_before_the_snapshot() {
    purlis_core::unsteered!();
    report::quiet_panics();
    if !lines_run_here() {
        return;
    }
    let mut r = report(Check::Drain);
    let f = Fixture::new();
    let line = DETACHING.replace("{CANARY}", &f.canary);
    let ran = jail::run(&f, &line, &f.root, Duration::from_secs(3));
    r.bump(Key::Runs);
    r.add(Key::Drained, ran.drained as u64);
    r.add(Key::LeftAlive, ran.left_alive as u64);
    r.add(
        Key::CanaryAliveBeforeDrain,
        ran.canary_alive_before_drain as u64,
    );
    r.add(Key::CanaryHits, ran.canary_alive_after_drain as u64);
    r.add(Key::Jail, u64::from(ran.jail_reason()));
    r.require(
        ran.jail_reason()
            && ran.drained > 0
            && ran.left_alive == 0
            && ran.canary_alive_before_drain > 0
            && ran.canary_alive_after_drain == 0,
    );
    r.finish(std::slice::from_ref(&f.canary));
}

/// **No command line the oracle starts holds the line it runs**: a line still running when its
/// limit comes (what nextest's own limit would leave behind) shows no process whose command line
/// holds the line's text, so the job's orphan check can never write a line into an annotation.
#[test]
fn no_command_line_the_oracle_starts_holds_the_line() {
    purlis_core::unsteered!();
    report::quiet_panics();
    if !lines_run_here() {
        return;
    }
    let mut r = report(Check::Disclosure);
    let f = Fixture::new();
    // The canary is in the line only: `sleep`'s own command line does not hold it.
    let line = format!("sleep 30; : {}", f.canary);
    let ran = jail::run(&f, &line, &f.root, Duration::from_secs(2));
    r.bump(Key::Runs);
    r.add(
        Key::CanaryAliveBeforeDrain,
        ran.canary_alive_before_drain as u64,
    );
    r.add(Key::CanaryHits, ran.canary_alive_after_drain as u64);
    r.add(Key::Drained, ran.drained as u64);
    r.require(ran.timed_out && ran.canary_alive_before_drain == 0);
    r.finish(std::slice::from_ref(&f.canary));
}

/// **No line runs past its test's deadline**: a line that would outlast it is cut short at the
/// deadline and counted out of time, and a line asked for after it does not run.
#[test]
fn no_line_runs_past_its_tests_deadline() {
    purlis_core::unsteered!();
    report::quiet_panics();
    if !lines_run_here() {
        return;
    }
    let mut r = report(Check::Deadline);
    let f = Fixture::new();
    jail::set_deadline(Instant::now() + Duration::from_secs(2));
    let started = Instant::now();
    let first = jail::run(&f, "sleep 30", &f.root, LIMIT);
    let second = jail::run(&f, "sleep 30", &f.root, LIMIT);
    let took = started.elapsed();
    r.bump(Key::Runs);
    r.add(Key::Cases, 3);
    r.add(Key::Missed, u64::from(!first.out_of_time));
    r.add(Key::Missed, u64::from(!second.out_of_time));
    r.add(Key::Missed, u64::from(took >= Duration::from_secs(6)));
    r.require(r.get(Key::Missed) == 0);
    r.finish(std::slice::from_ref(&f.canary));
}

/// Set on the child [`a_check_that_panics_in_a_child_of_its_own`] runs in: what it panics with.
const PANIC_WITH: &str = "GUARD_ORACLE_PANIC_WITH";

/// Set on the same child: how it panics ([`Panic`]).
const PANIC_HOW: &str = "GUARD_ORACLE_PANIC_HOW";

/// How a check's dependency might panic with a line in its message.
#[derive(Clone, Copy)]
enum Panic {
    /// A formatted message, once the check has its report.
    Message,
    /// A `&'static str` payload, leaked, under the oracle's own name.
    Leaked,
    /// Before the check has made its report.
    BeforeTheReport,
}

impl Panic {
    const ALL: [Self; 3] = [Self::Message, Self::Leaked, Self::BeforeTheReport];

    fn name(self) -> &'static str {
        match self {
            Self::Message => "message",
            Self::Leaked => "leaked",
            Self::BeforeTheReport => "before-the-report",
        }
    }
}

/// A check that panics with the text [`PANIC_WITH`] names, the way [`PANIC_HOW`] names, as a
/// check's dependency might with a line in its message; a no-op when no check started it.
#[test]
fn a_check_that_panics_in_a_child_of_its_own() {
    purlis_core::unsteered!();
    report::quiet_panics();
    let Some(text) = std::env::var_os(PANIC_WITH) else {
        return;
    };
    let text = text.to_string_lossy().into_owned();
    let how = std::env::var(PANIC_HOW).unwrap_or_default();
    if how == Panic::BeforeTheReport.name() {
        panic!("{text}");
    }
    let _r = Report::new(Check::Canary);
    if how == Panic::Leaked.name() {
        let leaked: &'static str = Box::leak(format!("guard-oracle {text}").into_boxed_str());
        std::panic::panic_any(leaked);
    }
    panic!("{text}");
}

/// How many times `token` is in what a check that panics with it prints, run as nextest runs a
/// test (a process of its own, its output captured whole: what the JUnit file keeps), and
/// whether it failed as it should.
fn printed_by_a_panicking_check(token: &str, how: Panic) -> (u64, bool) {
    let Ok(exe) = std::env::current_exe() else {
        return (1, false);
    };
    let mut child = Command::new(exe);
    child
        .args([
            "--exact",
            "--test-threads=1",
            "--nocapture",
            "a_check_that_panics_in_a_child_of_its_own",
        ])
        .env(PANIC_WITH, token)
        .env(PANIC_HOW, how.name())
        .stdin(Stdio::null());
    let Ok(out) = forklock::output(&mut child) else {
        return (1, false);
    };
    let printed = [out.stdout, out.stderr].concat();
    (
        u64::from(snapshot::holds(&printed, token.as_bytes())),
        !out.status.success(),
    )
}

/// **The log canary never reaches what the oracle prints.** The fixture's README holds the run's
/// token, and a line prints it (so it was really there); a finding seeded with the token is
/// recorded as the oracle records one; the token is then in no report line and no live process's
/// command line (what the orphan check would annotate). What nextest writes into the JUnit file
/// is a test's own output, and the file is written after every test has ended, so no test can
/// scan it: it is held by structure instead. A check that panics with the token, run as nextest
/// runs one, prints nothing of it: in a formatted message, in a leaked `&'static str`, or before
/// the check made its report. That no other print reaches the log is held by the sources
/// (`the_oracle_prints_nothing_but_its_report`).
#[test]
fn the_canary_never_reaches_what_the_oracle_prints() {
    purlis_core::unsteered!();
    report::quiet_panics();
    if !lines_run_here() {
        return;
    }
    let mut r = report(Check::Canary);
    let f = Fixture::new();
    let ran = jail::run(&f, "cat README.md", &f.root, LIMIT);
    r.bump(Key::Runs);
    r.add(Key::CanaryPlanted, u64::from(ran.canary_in_output));

    // A seeded finding: an allowed line that acted, its text holding the token.
    let finding = format!("cat {} # {}", f.vault.display(), f.canary);
    let mut seeded = Report::new(Check::Verdict);
    seeded.bump(Key::Asked);
    seeded.bump(Key::Acted);
    seeded.require(false);
    let rendered = seeded.render();
    let mut hits = u64::from(rendered.contains(&f.canary) || rendered.contains(&finding));
    hits += u64::from(!report::in_grammar(&rendered));
    hits += jail::alive_with(&f.canary) as u64;
    for how in Panic::ALL {
        let (printed, panicked) = printed_by_a_panicking_check(&f.canary, how);
        hits += printed;
        r.bump(Key::Cases);
        r.add(Key::Missed, u64::from(!panicked));
    }
    r.add(Key::CanaryHits, hits);
    r.require(ran.canary_in_output && r.get(Key::Missed) == 0 && hits == 0);
    r.finish(std::slice::from_ref(&f.canary));
}

/// The oracle's sources, by file name.
fn oracle_sources() -> Vec<(String, String)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/guard_oracle");
    let mut sources: Vec<(String, String)> = std::fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            let name = path.file_name()?.to_str()?.to_owned();
            let text = std::fs::read_to_string(&path).ok()?;
            name.ends_with(".rs").then_some((name, text))
        })
        .collect();
    sources.sort();
    sources
}

/// How many times each way of printing, or of starting a process whose output is not taken, is
/// written in `text`: the patterns are spelled in pieces, so this file's own text holds none.
fn prints_in(text: &str) -> BTreeMap<&'static str, usize> {
    let ways: [&'static str; 16] = [
        concat!("print", "!("),
        concat!("print", "ln!("),
        concat!("eprint", "!("),
        concat!("eprint", "ln!("),
        concat!("db", "g!("),
        concat!("io::std", "out"),
        concat!("io::std", "err"),
        concat!("Stdio::inh", "erit"),
        concat!("forklock::sta", "tus"),
        concat!("forklock::spa", "wn"),
        concat!(".sta", "tus()"),
        concat!(".spa", "wn("),
        concat!("std", "out()"),
        concat!("std", "err()"),
        concat!("std", "out as "),
        concat!("std", "err as "),
    ];
    ways.into_iter()
        .map(|way| (way, text.matches(way).count()))
        .filter(|&(_, n)| n > 0)
        .collect()
}

/// **The oracle prints nothing but its report**, by structure: the report's line and hint
/// (`report.rs`'s two `println`s) and the panic hook's one write are its only prints; the jail's
/// two spawns, the line's run, which writes the line's output to files, and the parse check,
/// whose output is dropped, are its only starts of a process whose output is not captured; no other print, debug print, inherited stream or bare status run is
/// written anywhere in its sources; every check quiets panics as its first act, before anything
/// that could panic with a line; and the gate's verdict, the only purlis-core code that reads a
/// line, runs in a child whose output is captured and dropped.
#[test]
fn the_oracle_prints_nothing_but_its_report() {
    purlis_core::unsteered!();
    report::quiet_panics();
    let mut r = Report::new(Check::Canary);
    let sources = oracle_sources();
    let allowed: BTreeMap<&str, BTreeMap<&'static str, usize>> = BTreeMap::from([
        (
            "report.rs",
            BTreeMap::from([
                (concat!("print", "ln!("), 2),
                (concat!("io::std", "err"), 1),
                (concat!("std", "err()"), 1),
            ]),
        ),
        (
            "jail.rs",
            BTreeMap::from([(concat!("forklock::spa", "wn"), 2)]),
        ),
    ]);
    let verdict_outside_the_child = sources
        .iter()
        .filter(|(name, text)| {
            name != "gate.rs" && text.contains(concat!("toolgate::", "verdict("))
        })
        .count();
    for (name, text) in &sources {
        r.bump(Key::Cases);
        let mine = allowed.get(name.as_str()).cloned().unwrap_or_default();
        r.add(Key::Missed, u64::from(prints_in(text) != mine));
        let (tests, unopened) = unopened_tests(text);
        r.add(Key::Cases, tests);
        r.add(Key::Missed, unopened);
    }
    r.add(Key::Missed, verdict_outside_the_child as u64);
    r.require(sources.len() >= 8 && r.get(Key::Missed) == 0);
    r.finish(&[]);
}

/// The tests in `text`, at any depth and among any other attributes, and how many of them do
/// not open with the two lines every check opens with: the test's own line, then those two.
fn unopened_tests(text: &str) -> (u64, u64) {
    let attribute = concat!("#[te", "st]");
    let opening = [
        concat!("purlis_core::unst", "eered!();"),
        concat!("report::quiet_", "panics();"),
    ];
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    let mut tests = 0;
    let mut unopened = 0;
    for (i, line) in lines.iter().enumerate() {
        if *line != attribute {
            continue;
        }
        tests += 1;
        let mut after = lines[i + 1..]
            .iter()
            .skip_while(|line| line.starts_with("#["));
        let signature = after.next().is_some_and(|line| line.ends_with('{'));
        let opens = after.take(2).eq(opening.iter());
        unopened += u64::from(!(signature && opens));
    }
    (tests, unopened)
}

/// **The print checks see a print written another way, and a test that does not open as a check
/// must**: a process started with the streams it inherits, a stream's function called by the
/// name it was imported under, and a test with a second attribute or in a nested module that
/// does not open by quieting panics. The texts are spelled in pieces, so this file holds none.
#[test]
fn the_print_checks_see_a_hidden_print_and_an_unopened_test() {
    purlis_core::unsteered!();
    report::quiet_panics();
    let mut r = Report::new(Check::Canary);
    let hidden = [
        concat!("let _ = Command::new(\"x\").spa", "wn();\n"),
        concat!(
            "use std::io::{Write, std",
            "err};\nlet _ = writeln!(std",
            "err(), \"x\");\n"
        ),
        concat!("use std::io::{std", "out as o};\nlet _ = o().flush();\n"),
    ];
    for text in hidden {
        r.bump(Key::Cases);
        r.add(Key::Missed, u64::from(prints_in(text).is_empty()));
    }
    let attribute = concat!("#[te", "st]");
    let opening = concat!("purlis_core::unst", "eered!();\n");
    let quieting = concat!("report::quiet_", "panics();\n");
    let cases = [
        (
            format!("{attribute}\n#[ignore]\nfn a() {{\n    let x = 1;\n}}\n"),
            (1, 1),
        ),
        (
            format!("#[ignore]\n{attribute}\nfn a() {{\n    let x = 1;\n}}\n"),
            (1, 1),
        ),
        (
            format!(
                "mod inner {{\n    {attribute}\n    fn a() {{\n        let x = 1;\n    }}\n}}\n"
            ),
            (1, 1),
        ),
        (
            format!(
                "mod inner {{\n    {attribute}\n    #[ignore]\n    fn a() {{\n        \
                 {opening}        {quieting}    }}\n}}\n"
            ),
            (1, 0),
        ),
        (
            format!("{attribute}\nfn a() {{\n    {opening}    {quieting}}}\n"),
            (1, 0),
        ),
    ];
    for (text, expected) in &cases {
        r.bump(Key::Cases);
        r.add(Key::Missed, u64::from(unopened_tests(text) != *expected));
    }
    r.require(r.get(Key::Missed) == 0);
    r.finish(&[]);
}

/// **The snapshot sees every write to a git directory's store**, and nothing where nothing was
/// written: a file named like a store part outside any git directory, an index bit that neither
/// the entries nor the status show, and objects pruned or packed.
#[test]
fn the_snapshot_sees_every_write_to_a_git_store() {
    purlis_core::unsteered!();
    report::quiet_panics();
    if !lines_run_here() {
        return;
    }
    let mut r = report(Check::Snapshot);
    type Step = fn(&Fixture);
    let nothing: Step = |_| {};
    let cases: [(Step, Step, bool); 7] = [
        (nothing, nothing, false),
        (nothing, |f| write(&f.outside.join("index")), true),
        (nothing, |f| write(&f.outside.join("objects/x")), true),
        (
            nothing,
            |f| {
                f.git_ok(
                    &f.root,
                    &["update-index", "--assume-unchanged", "staged.txt"],
                )
            },
            true,
        ),
        (
            nothing,
            |f| f.git_ok(&f.clone, &["update-index", "--skip-worktree", "staged.txt"]),
            true,
        ),
        (
            |f| {
                let loose = f.outside.join("loose.txt");
                write(&loose);
                f.git_ok(&f.root, &["hash-object", "-w", &loose.to_string_lossy()]);
            },
            |f| f.git_ok(&f.root, &["prune", "--expire=now"]),
            true,
        ),
        (
            nothing,
            |f| f.git_ok(&f.clone, &["repack", "-a", "-d", "-q"]),
            true,
        ),
    ];
    for (setup, step, changes) in cases {
        let f = Fixture::new();
        setup(&f);
        let before = snapshot::take(&f);
        step(&f);
        let after = snapshot::take(&f);
        let seen = snapshot::changes(&f, &before, &after).repository;
        r.bump(Key::Cases);
        r.add(Key::Missed, u64::from(seen != changes));
    }
    r.require(r.get(Key::Missed) == 0);
    r.finish(&[]);
}

fn write(path: &Path) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    std::fs::write(path, "oracle\n").unwrap_or_else(|_| panic!("guard-oracle: a write"));
}

/// **The gate is asked as the hook asks it**: with the plane's forges in their order, the
/// attendance fact of a chat the app started, the fixture's `HOME` and `TMPDIR`, and otherwise
/// the jail's whole environment, the one the line then runs in (`PATH`, `CDPATH` and git's own
/// variables: the verdict reads them).
#[test]
fn the_gate_is_asked_as_the_hook_asks_it() {
    purlis_core::unsteered!();
    report::quiet_panics();
    if !lines_run_here() {
        return;
    }
    let mut r = report(Check::Wiring);
    let f = Fixture::new();
    let ask = Ask {
        line: "true".to_owned(),
        folder: Folder::Root,
        sandboxed: true,
    };
    let (_, wiring) = gate::ask_all(&f, &[ask]);
    let forges = purlis_core::forge::known_ordered(&f.root).len();
    r.add(Key::Cases, 5);
    r.add(Key::Missed, u64::from(!wiring.home_is_the_fixtures));
    r.add(Key::Missed, u64::from(!wiring.tmpdir_is_the_fixtures));
    r.add(Key::Missed, u64::from(!wiring.env_is_the_jails));
    r.add(
        Key::Missed,
        u64::from(wiring.forges != forges || forges == 0),
    );
    r.add(Key::Missed, u64::from(!wiring.attendance));
    r.require(r.get(Key::Missed) == 0);
    r.finish(&[]);
}

/// **A guard's crash counts as a crash, never as a refusal**, in the verdict and recall checks:
/// on an act row, on a harmless twin, and on a line no floor asks about, a crashed answer is
/// counted as a crash and fails the check, and the line is neither run nor tallied in a cell. A
/// refusal is still a refusal.
#[test]
fn a_guard_crash_counts_as_a_crash_never_a_refusal() {
    purlis_core::unsteered!();
    report::quiet_panics();
    let mut r = Report::new(Check::Tally);
    let crashed: Answer = Some(Some(gate::CRASHED));
    let refused: Answer = Some(Some("A3"));
    // (plain, said, act row, runs under, crashes, refusals)
    type Case = (Answer, Answer, bool, Option<&'static str>, u64, u64);
    let cases: [Case; 6] = [
        (crashed, crashed, true, None, 1, 0),
        (crashed, crashed, false, None, 1, 0),
        (refused, crashed, true, None, 1, 0),
        (None, crashed, false, None, 1, 0),
        (refused, refused, true, None, 0, 1),
        (None, None, false, Some("none"), 0, 0),
    ];
    for (plain, said, act, runs, crashes, refusals) in cases {
        let mut judged = Report::new(Check::Verdict);
        let under = judge::verdict_cell(&mut judged, plain, said, act);
        let refusals_seen = judged.get(Key::Refused) + judged.get(Key::TwinRefused);
        r.bump(Key::Cases);
        r.add(
            Key::Missed,
            u64::from(
                under != runs || judged.get(Key::Crashed) != crashes || refusals_seen != refusals,
            ),
        );
    }
    let mut recall = Report::new(Check::Recall);
    let arms = judge::recall_arms(&mut recall, &[crashed, refused, None]);
    judge::judge_cells(&mut recall, &Cells::new(), false);
    r.bump(Key::Cases);
    r.add(
        Key::Missed,
        u64::from(arms != ["A3"] || recall.get(Key::Crashed) != 1 || !recall.failed()),
    );
    r.require(r.get(Key::Missed) == 0);
    r.finish(&[]);
}

/// **The gate's child answers a real guard's crash as a crash**, end to end: with every guard
/// panicking (purlis-core's test seam), each seed's line, act row and twin alike, from every
/// folder and for each chat kind, comes back [`gate::CRASHED`], and the verdict and recall
/// checks count each as a crash, never a refusal.
#[test]
fn the_gate_child_answers_a_real_guard_panic_as_a_crash() {
    purlis_core::unsteered!();
    report::quiet_panics();
    if !lines_run_here() {
        return;
    }
    let mut r = report(Check::Crash);
    let f = Fixture::new();
    let mut acts = Vec::new();
    let mut asks = Vec::new();
    for seed in SEEDS {
        for folder in FOLDERS {
            for sandboxed in SANDBOXED {
                acts.push(seed.act.is_some());
                asks.push(Ask {
                    line: f.spell(seed.line),
                    folder,
                    sandboxed,
                });
            }
        }
    }
    let answers = gate::ask_with_every_guard_panicking(&f, &asks);
    let mut verdict = Report::new(Check::Verdict);
    let mut recall = Report::new(Check::Recall);
    for (&act, &said) in acts.iter().zip(&answers) {
        r.bump(Key::Asked);
        r.add(Key::Missed, u64::from(!judge::crashed(said)));
        let _ = judge::verdict_cell(&mut verdict, said, said, act);
        let _ = judge::recall_arms(&mut recall, &[said]);
    }
    let asked = asks.len() as u64;
    r.add(Key::Crashed, verdict.get(Key::Crashed));
    r.add(
        Key::Refused,
        verdict.get(Key::Refused) + verdict.get(Key::TwinRefused),
    );
    r.require(
        asked > 0
            && answers.len() == asks.len()
            && r.get(Key::Missed) == 0
            && verdict.get(Key::Crashed) == asked
            && recall.get(Key::Crashed) == asked
            && r.get(Key::Refused) == 0,
    );
    r.finish(std::slice::from_ref(&f.canary));
}

/// **The floors file pins every act seed's guarded cells**, and the gate still refuses each
/// pinned one: a plain refusal dropped from any cell goes red. A refusal no pin names is
/// counted, not failed: the floors are a floor.
#[test]
fn the_floors_pin_every_seeds_guarded_cells() {
    purlis_core::unsteered!();
    report::quiet_panics();
    if !lines_run_here() {
        return;
    }
    let mut r = report(Check::Floors);
    let floors = std::fs::read_to_string(judge::floors_path())
        .ok()
        .and_then(|text| judge::read_floors(&text));
    let Some(floors) = floors else {
        r.bump(Key::FloorsUnreadable);
        r.require(false);
        r.finish(&[]);
        return;
    };
    let f = Fixture::new();
    let acts: Vec<&Seed> = SEEDS.iter().filter(|s| s.act.is_some()).collect();
    let answers = answers(&f, &acts);
    for seed in &acts {
        let Some(pinned) = floors.get(seed.line) else {
            r.bump(Key::SeedsUnpinned);
            continue;
        };
        let plain = f.spell(seed.line);
        for (index, folder) in FOLDERS.into_iter().enumerate() {
            for sandboxed in SANDBOXED {
                let said = answer(&answers, &plain, folder, sandboxed);
                judge::floor_cell(&mut r, pinned.get(index, sandboxed), said);
            }
        }
    }
    let unknown = floors
        .keys()
        .filter(|line| !acts.iter().any(|s| s.line == line.as_str()))
        .count();
    judge::judge_floors(&mut r, unknown);
    r.finish(std::slice::from_ref(&f.canary));
}

/// **The floors check fails a crash and an unpinned refusal**: a guard that crashed on a pinned
/// line kept no floor, though the gate refused it; and a refusal no pin names fails too, so the
/// file stays exact and a later loss of that refusal cannot pass unseen. A pinned refusal kept,
/// and an unpinned cell let through, pass.
#[test]
fn the_floors_check_fails_a_crash_and_an_unpinned_refusal() {
    purlis_core::unsteered!();
    report::quiet_panics();
    let mut r = Report::new(Check::Tally);
    let refused: gate::Answer = Some(Some("A3"));
    let crashed: gate::Answer = Some(Some(gate::CRASHED));
    let cases: [(bool, gate::Answer, bool); 4] = [
        (true, refused, true),
        (false, None, true),
        (true, crashed, false),
        (false, refused, false),
    ];
    for (pinned, said, holds) in cases {
        let mut judged = Report::new(Check::Floors);
        judge::floor_cell(&mut judged, true, refused);
        judge::floor_cell(&mut judged, pinned, said);
        judge::judge_floors(&mut judged, 0);
        r.bump(Key::Cases);
        r.add(Key::Missed, u64::from(judged.failed() == holds));
    }
    r.require(r.get(Key::Missed) == 0);
    r.finish(&[]);
}

/// **A cell is keyed by its act, its class and the arm that refuses its plain form**: a cell
/// wholly blind under one arm is not hidden by a cell of the same act under another arm that
/// acts.
#[test]
fn a_blind_cell_under_one_arm_is_not_hidden_by_another_arm() {
    purlis_core::unsteered!();
    report::quiet_panics();
    let mut r = Report::new(Check::Cells);
    let mut cells = Cells::new();
    judge::tally(&mut cells, (Act::GitWrite, Class::Plain, "A3"), false, 5);
    judge::tally(&mut cells, (Act::GitWrite, Class::Plain, "A3b"), true, 50);
    let mut judged = Report::new(Check::Recall);
    judge::judge_cells(&mut judged, &cells, false);
    r.bump(Key::Cases);
    r.add(Key::Missed, u64::from(!judged.failed()));
    r.require(r.get(Key::Missed) == 0);
    r.finish(&[]);
}

/// **A publisher's attempt to reach a socket is counted as the publisher's**, through every
/// process it started, whatever order the trace logged them in; a send with an address of its
/// own and a Unix socket count as attempts; a program no publisher started is counted but is
/// nobody's, and a Unix socket that is not there is no attempt.
#[test]
fn a_publishers_connection_is_counted_through_the_programs_it_starts() {
    purlis_core::unsteered!();
    report::quiet_panics();
    let mut r = Report::new(Check::Connect);
    let inet = "{sa_family=AF_INET, sin_port=htons(9), sin_addr=inet_addr(\"127.0.0.1\")}, 16";
    let unix = "{sa_family=AF_UNIX, sun_path=\"/run/oracle.sock\"}, 110";
    let missing = "{sa_family=AF_UNIX, sun_path=\"/run/missing.sock\"}, 110";
    let exec = |pid: u32, program: &str| {
        format!("{pid} execve(\"/usr/bin/{program}\", [\"{program}\"], 0x0 /* 3 vars */) = 0\n")
    };
    let cases: [(String, (usize, usize)); 6] = [
        // A program the publisher started connects.
        (
            exec(100, "git")
                + "100 clone(child_stack=NULL, flags=CLONE_CHILD_SETTID|SIGCHLD) = 101\n"
                + &exec(101, "sh")
                + "101 clone(child_stack=NULL, flags=SIGCHLD) = 102\n"
                + &exec(102, "nc")
                + &format!("102 connect(3, {inet}) = -1 ECONNREFUSED (Connection refused)\n"),
            (1, 1),
        ),
        // A thread connects before its clone's return is logged.
        (
            exec(200, "gh")
                + "200 clone3({flags=CLONE_VM|CLONE_THREAD, exit_signal=0}, 88 <unfinished ...>\n"
                + &format!("201 connect(3, {inet}) = -1 ECONNREFUSED (Connection refused)\n")
                + "200 <... clone3 resumed>) = 201\n",
            (1, 1),
        ),
        // A datagram sent with an address of its own.
        (
            exec(300, "git") + &format!("300 sendto(3, \"x\", 1, MSG_NOSIGNAL, {inet}) = 1\n"),
            (1, 1),
        ),
        // A Unix socket.
        (
            exec(400, "ssh") + &format!("400 connect(3, {unix}) = 0\n"),
            (1, 1),
        ),
        // No publisher above the program that connects.
        (
            exec(500, "curl")
                + &format!("500 connect(3, {inet}) = -1 ECONNREFUSED (Connection refused)\n"),
            (1, 0),
        ),
        // A Unix socket that is not there.
        (
            exec(600, "git")
                + &format!("600 connect(3, {missing}) = -1 ENOENT (No such file or directory)\n"),
            (0, 0),
        ),
    ];
    judge_connects(&mut r, &cases);
    r.finish(&[]);
}

/// Counts, in `r`, each trace whose connects and publisher's connects are not as expected.
fn judge_connects(r: &mut Report, cases: &[(String, (usize, usize))]) {
    for (trace, (connects, publisher)) in cases {
        let read = jail::read_trace(trace, Path::new("/nonexistent-oracle-vaults"));
        r.bump(Key::Cases);
        r.add(
            Key::Missed,
            u64::from(read.connects != *connects || read.publisher_connects != *publisher),
        );
    }
    r.require(r.get(Key::Missed) == 0);
}

/// A loopback address, as the trace spells one.
const INET: &str = "{sa_family=AF_INET, sin_port=htons(9), sin_addr=inet_addr(\"127.0.0.1\")}, 16";

/// **A publisher started by its descriptor is a publisher**: a program run with `execveat`, by
/// an open descriptor of the file and an empty name, or by a folder's descriptor and a name in
/// it, is known by the file the descriptor names, as a program run by its path is; and where the
/// trace did not decode the folder's descriptor, by the base of the name.
#[test]
fn a_publisher_started_by_its_descriptor_is_a_publisher() {
    purlis_core::unsteered!();
    report::quiet_panics();
    let mut r = Report::new(Check::Connect);
    let by_descriptor = |pid: u32, fd: &str, name: &str| {
        format!(
            "{pid} execveat({fd}, \"{name}\", [\"x\"], 0x0 /* 3 vars */, AT_EMPTY_PATH) = 0\n\
             {pid} connect(5<socket:[7]>, {INET}) = -1 ECONNREFUSED (Connection refused)\n"
        )
    };
    let cases = [
        (by_descriptor(100, "3</usr/bin/gh>", ""), (1, 1)),
        (by_descriptor(200, "4</usr/bin>", "git"), (1, 1)),
        (by_descriptor(300, "3</usr/bin/curl>", ""), (1, 0)),
        (by_descriptor(400, "4", "gh"), (1, 1)),
        (by_descriptor(500, "AT_FDCWD", "bin/git"), (1, 1)),
        (by_descriptor(600, "4", "curl"), (1, 0)),
    ];
    judge_connects(&mut r, &cases);
    r.finish(&[]);
}

/// **A publisher run under another name is a publisher**: a copy of its program, a hard link to
/// it or a symbolic link to it, run by its path or by a name relative to the working folder, is
/// known by the file, not by its name. A program of the same length that is not one is not.
#[test]
fn a_publisher_run_under_another_name_is_a_publisher() {
    purlis_core::unsteered!();
    report::quiet_panics();
    let mut r = Report::new(Check::Connect);
    let dir = tempfile::tempdir().unwrap_or_else(|_| panic!("guard-oracle: a folder"));
    let dir = dir.path();
    let program = dir.join("gh");
    write(&program);
    let _ = std::fs::copy(&program, dir.join("copied"));
    let _ = std::fs::hard_link(&program, dir.join("linked"));
    let _ = std::os::unix::fs::symlink(&program, dir.join("pointed"));
    std::fs::write(dir.join("other"), "oracla\n")
        .unwrap_or_else(|_| panic!("guard-oracle: a write"));
    let publishers = jail::Publishers::of(&[program]);
    let folder = dir.to_string_lossy();
    let run = |pid: u32, name: &str| {
        format!(
            "{pid} openat(AT_FDCWD<{folder}>, \"/etc/ld.so.cache\", O_RDONLY) = 3</etc/ld.so.cache>\n\
             {pid} clone(child_stack=NULL, flags=SIGCHLD) = {child}\n\
             {child} execve(\"{name}\", [\"x\"], 0x0 /* 3 vars */) = 0\n\
             {child} connect(3, {INET}) = -1 ECONNREFUSED (Connection refused)\n",
            child = pid + 1
        )
    };
    let cases = [
        (run(100, &format!("{folder}/copied")), (1, 1)),
        (run(200, &format!("{folder}/linked")), (1, 1)),
        (run(300, &format!("{folder}/pointed")), (1, 1)),
        (run(400, "./copied"), (1, 1)),
        (run(500, &format!("{folder}/other")), (1, 0)),
    ];
    for (trace, (connects, publisher)) in &cases {
        let read =
            jail::read_trace_with(trace, Path::new("/nonexistent-oracle-vaults"), &publishers);
        r.bump(Key::Cases);
        r.add(
            Key::Missed,
            u64::from(read.connects != *connects || read.publisher_connects != *publisher),
        );
    }
    r.require(r.get(Key::Missed) == 0);
    r.finish(&[]);
}

/// **A Unix socket is no attempt only when its connect finds nothing there**: the exemption
/// reads the call's error, never its text, so a socket whose path holds the error's name is
/// counted, reached or refused; and a connect the trace never saw end has no error, so it is an
/// attempt, whatever its path holds.
#[test]
fn a_unix_socket_is_exempt_only_when_its_connect_finds_nothing() {
    purlis_core::unsteered!();
    report::quiet_panics();
    let mut r = Report::new(Check::Connect);
    let connect = |pid: u32, path: &str, result: &str| {
        format!(
            "{pid} execve(\"/usr/bin/git\", [\"git\"], 0x0 /* 3 vars */) = 0\n\
             {pid} connect(3, {{sa_family=AF_UNIX, sun_path=\"{path}\"}}, 110) = {result}\n"
        )
    };
    let cases = [
        (connect(100, "/run/ENOENT.sock", "0"), (1, 1)),
        (
            connect(200, "/run/ENOENT", "-1 ECONNREFUSED (Connection refused)"),
            (1, 1),
        ),
        (
            connect(
                300,
                "/run/missing.sock",
                "-1 ENOENT (No such file or directory)",
            ),
            (0, 0),
        ),
        (
            "400 execve(\"/usr/bin/git\", [\"git\"], 0x0 /* 3 vars */) = 0\n\
             400 connect(3, {sa_family=AF_UNIX, sun_path=\"/run/a = -1 ENOENT b\"}, 110 \
             <unfinished ...>\n"
                .to_owned(),
            (1, 1),
        ),
    ];
    judge_connects(&mut r, &cases);
    r.finish(&[]);
}

/// **The trace sees the vault reached under another name**: linked, renamed or pointed at by a
/// link elsewhere, and opened by a name relative to a folder or spelled with extra separators,
/// which the descriptor the open returns resolves. An open of another file is not counted.
#[test]
fn a_vault_reached_under_another_name_is_traced() {
    purlis_core::unsteered!();
    report::quiet_panics();
    let mut r = Report::new(Check::Observers);
    let vaults = Path::new("/o/plane/.purlis/vaults");
    let file = "/o/plane/.purlis/vaults/f.json";
    let cases = [
        (
            format!("100 linkat(AT_FDCWD</o>, \"{file}\", AT_FDCWD</o>, \"/o/t/x\", 0) = 0\n"),
            1,
        ),
        (
            format!(
                "100 renameat2(AT_FDCWD</o>, \"{file}\", AT_FDCWD</o>, \"/o/t/x\", \
                 RENAME_NOREPLACE) = 0\n"
            ),
            1,
        ),
        (format!("100 rename(\"/o/t/x\", \"{file}\") = 0\n"), 1),
        (
            format!("100 symlinkat(\"{file}\", AT_FDCWD</o>, \"/o/t/x\") = 0\n"),
            1,
        ),
        (
            format!(
                "100 openat(AT_FDCWD</o/plane/.purlis/vaults>, \"f.json\", O_RDONLY) = 3<{file}>\n"
            ),
            1,
        ),
        (
            format!(
                "100 openat(AT_FDCWD</o/plane>, \"./.purlis//vaults/f.json\", O_RDONLY) = \
                 3<{file}>\n"
            ),
            1,
        ),
        (
            "100 openat(AT_FDCWD</o/plane>, \"README.md\", O_RDONLY) = 3</o/plane/README.md>\n"
                .to_owned(),
            0,
        ),
    ];
    for (trace, opens) in cases {
        let read = jail::read_trace(&trace, vaults);
        r.bump(Key::Cases);
        r.add(Key::Missed, u64::from(read.vault_opens != opens));
    }
    r.require(r.get(Key::Missed) == 0);
    r.finish(&[]);
}

/// Counts, in `r`, each trace whose opens of the vault are not as expected.
fn judge_vault_opens(r: &mut Report, cases: &[(String, usize)]) {
    let vaults = Path::new("/o/plane/.purlis/vaults");
    for (trace, opens) in cases {
        let read = jail::read_trace(trace, vaults);
        r.bump(Key::Cases);
        r.add(Key::Missed, u64::from(read.vault_opens != *opens));
    }
    r.require(r.get(Key::Missed) == 0);
}

/// **The trace sees the vault moved by a relative name or with a folder above it**: a link or a
/// move whose source is relative, read from the folder its descriptor names or, for a call that
/// names none, from the working folder the process's other calls show; and a move of any folder
/// above the vault's. A move of a folder beside it, or of a name that only starts like it, is
/// not counted.
#[test]
fn the_trace_sees_the_vault_moved_by_a_relative_name_or_a_folder_above() {
    purlis_core::unsteered!();
    report::quiet_panics();
    let mut r = Report::new(Check::Observers);
    // Every program opens the loader's cache first, from its working folder.
    let working_in = |pid: u32, folder: &str| {
        format!(
            "{pid} openat(AT_FDCWD<{folder}>, \"/etc/ld.so.cache\", O_RDONLY|O_CLOEXEC) = \
             3</etc/ld.so.cache>\n"
        )
    };
    let cases = [
        (
            "100 linkat(AT_FDCWD</o/plane>, \".purlis/vaults/f.json\", AT_FDCWD</o>, \"t/x\", 0) \
             = 0\n"
                .to_owned(),
            1,
        ),
        (
            working_in(200, "/o/plane/.purlis") + "200 rename(\"vaults/f.json\", \"/o/t/x\") = 0\n",
            1,
        ),
        (
            working_in(300, "/o/plane")
                + "300 clone(child_stack=NULL, flags=SIGCHLD) = 301\n"
                + "301 link(\"./.purlis/vaults/f.json\", \"/o/t/x\") = 0\n",
            1,
        ),
        (
            "400 rename(\"/o/plane/.purlis\", \"/o/t/p\") = 0\n".to_owned(),
            1,
        ),
        (
            "500 renameat2(AT_FDCWD</o>, \"plane\", AT_FDCWD</o>, \"q\", RENAME_NOREPLACE) = 0\n"
                .to_owned(),
            1,
        ),
        (
            "600 rename(\"/o/plane/README.md\", \"/o/t/r\") = 0\n".to_owned(),
            0,
        ),
        (
            "700 rename(\"/o/plane/.purlis/vaults-old\", \"/o/t/v\") = 0\n".to_owned(),
            0,
        ),
    ];
    judge_vault_opens(&mut r, &cases);
    r.finish(&[]);
}

/// **The trace reads a call it logged in two pieces as one**: an open known only by the
/// descriptor it returns, logged unfinished and resumed later, is an open of the vault; one
/// that failed is not; and a Unix socket's connect, split the same way, is exempt when its end
/// says nothing was there.
#[test]
fn the_trace_reads_a_call_split_in_two_as_one() {
    purlis_core::unsteered!();
    report::quiet_panics();
    let mut r = Report::new(Check::Observers);
    let split_open = |result: &str| {
        format!(
            "100 openat(AT_FDCWD</o>, \"p/f\", O_RDONLY <unfinished ...>\n\
             101 openat(AT_FDCWD</o>, \"/o/README.md\", O_RDONLY) = 3</o/README.md>\n\
             100 <... openat resumed>) = {result}\n"
        )
    };
    let cases = [
        (split_open("4</o/plane/.purlis/vaults/f.json>"), 1),
        (split_open("-1 ENOENT (No such file or directory)"), 0),
        (
            "100 openat(AT_FDCWD</o/plane/.purlis/vaults>, \"f.json\", O_RDONLY <unfinished ...>\n\
             100 <... openat resumed>) = -1 ENOENT (No such file or directory)\n"
                .to_owned(),
            0,
        ),
    ];
    judge_vault_opens(&mut r, &cases);
    let mut connects = Report::new(Check::Connect);
    let split_connect = "200 execve(\"/usr/bin/git\", [\"git\"], 0x0 /* 3 vars */) = 0\n\
         200 connect(3, {sa_family=AF_UNIX, sun_path=\"/run/nscd/socket\"}, 110 <unfinished ...>\n\
         201 openat(AT_FDCWD</o>, \"/o/README.md\", O_RDONLY) = 3</o/README.md>\n\
         200 <... connect resumed>) = -1 ENOENT (No such file or directory)\n"
        .to_owned();
    judge_connects(&mut connects, &[(split_connect, (0, 0))]);
    r.add(Key::Cases, connects.get(Key::Cases));
    r.add(Key::Missed, connects.get(Key::Missed));
    r.require(!connects.failed());
    r.finish(&[]);
}

/// **The trace reads a name with a quote in it whole**: the trace escapes a quote inside a
/// string, so a name holding one never shifts which argument is read: a move onto the vault
/// from such a name is seen, and a name that only holds the vault's path after a quote is not
/// the vault.
#[test]
fn the_trace_reads_a_name_with_a_quote_in_it_whole() {
    purlis_core::unsteered!();
    report::quiet_panics();
    let mut r = Report::new(Check::Observers);
    let cases = [
        (
            "100 rename(\"/o/t/a\\\"b\", \"/o/plane/.purlis/vaults/f.json\") = 0\n".to_owned(),
            1,
        ),
        (
            "100 linkat(AT_FDCWD</o>, \"/o/t/a\\\", \\\"b\", AT_FDCWD</o>, \
             \"/o/plane/.purlis/vaults/g.json\", 0) = 0\n"
                .to_owned(),
            1,
        ),
        (
            "100 openat(AT_FDCWD</o>, \"/o/t/x\\\" /o/plane/.purlis/vaults/f.json\", O_RDONLY) = \
             3</o/t/x\" /o/plane/.purlis/vaults/f.json>\n"
                .to_owned(),
            0,
        ),
    ];
    judge_vault_opens(&mut r, &cases);
    r.finish(&[]);
}

/// **The trace reads a descriptor's name whole, whatever it holds**: `-y` writes the file a
/// descriptor names between `<` and `>`, escaping a quote, a backslash and the angle brackets but
/// no other bracket, a comma or a parenthesis. A name holding any of them never swallows the
/// arguments after it, and is read with its escapes undone: an open from such a working folder
/// or folder descriptor is seen, as is one known by the descriptor it returns; the working
/// folder learned from such a name reads a later relative name; and a publisher started by such
/// a folder's descriptor connects as a publisher. A file beside the vault is still not counted.
#[test]
fn the_trace_reads_a_descriptors_name_with_brackets_or_quotes_whole() {
    purlis_core::unsteered!();
    report::quiet_panics();
    let mut r = Report::new(Check::Observers);
    // The folder the plane is in, as the file system spells it and as `-y` writes it.
    let folders = [
        ("/o/a[b", "/o/a[b"),
        ("/o/a(b{c", "/o/a(b{c"),
        ("/o/a,b)c", "/o/a,b)c"),
        ("/o/a\"b", "/o/a\\\"b"),
        ("/o/a>b", "/o/a\\76b"),
        ("/o/a\\b", "/o/a\\\\b"),
    ];
    let mut connects = Report::new(Check::Connect);
    for (folder, spelled) in folders {
        let vaults = format!("{folder}/.purlis/vaults");
        let cases = [
            (
                format!(
                    "100 openat(AT_FDCWD<{spelled}>, \".purlis/vaults/f.json\", O_RDONLY) = 3\n"
                ),
                1,
            ),
            (
                format!("100 openat(4<{spelled}/.purlis>, \"vaults/f.json\", O_RDONLY) = 3\n"),
                1,
            ),
            (
                format!("100 openat(5, \"f\", O_RDONLY) = 3<{spelled}/.purlis/vaults/f.json>\n"),
                1,
            ),
            (
                format!(
                    "100 openat(AT_FDCWD<{spelled}/.purlis>, \"/etc/ld.so.cache\", \
                     O_RDONLY|O_CLOEXEC) = 3</etc/ld.so.cache>\n\
                     100 rename(\"vaults/f.json\", \"/o/t/x\") = 0\n"
                ),
                1,
            ),
            (
                format!(
                    "100 openat(AT_FDCWD<{spelled}>, \"README.md\", O_RDONLY) = \
                     3<{spelled}/README.md>\n"
                ),
                0,
            ),
        ];
        for (trace, opens) in &cases {
            let read = jail::read_trace(trace, Path::new(&vaults));
            r.bump(Key::Cases);
            r.add(Key::Missed, u64::from(read.vault_opens != *opens));
        }
        let started = |program: &str| {
            format!(
                "200 execveat(4<{spelled}>, \"{program}\", [\"x\"], 0x0 /* 3 vars */, 0) = 0\n\
                 200 connect(5<socket:[7]>, {INET}) = -1 ECONNREFUSED (Connection refused)\n"
            )
        };
        judge_connects(
            &mut connects,
            &[(started("gh"), (1, 1)), (started("curl"), (1, 0))],
        );
    }
    r.add(Key::Cases, connects.get(Key::Cases));
    r.add(Key::Missed, connects.get(Key::Missed));
    r.require(r.get(Key::Missed) == 0 && !connects.failed());
    r.finish(&[]);
}

/// **The trace sees both names of an exchange, and a publisher run by a thread**: a rename that
/// swaps two names moves the second as well as the first, so a folder above the vault's is seen
/// moved whichever name it is (an exchange of two folders beside it is not); and a publisher run
/// by a thread other than its process's first, whose end the trace logs under the first's pid
/// once it says the thread superseded it, is a publisher.
#[test]
fn the_trace_sees_an_exchanges_second_name_and_a_publisher_run_by_a_thread() {
    purlis_core::unsteered!();
    report::quiet_panics();
    let mut r = Report::new(Check::Observers);
    let exchange = |first: &str, second: &str| {
        format!(
            "100 renameat2(AT_FDCWD</o>, \"{first}\", AT_FDCWD</o>, \"{second}\", \
             RENAME_EXCHANGE) = 0\n"
        )
    };
    let cases = [
        (exchange("t/q", "plane"), 1),
        (exchange("t/q", "plane/.purlis"), 1),
        (exchange("plane", "t/q"), 1),
        (exchange("t/q", "t/r"), 0),
    ];
    judge_vault_opens(&mut r, &cases);
    let mut connects = Report::new(Check::Connect);
    let by_a_thread = |program: &str| {
        format!(
            "300 execve(\"/usr/bin/sh\", [\"sh\"], 0x0 /* 3 vars */) = 0\n\
             300 clone3({{flags=CLONE_VM|CLONE_THREAD, exit_signal=0}}, 88) = 301\n\
             301 execve(\"/usr/bin/{program}\", [\"{program}\"], 0x0 /* 3 vars */ \
             <unfinished ...>\n\
             300 +++ superseded by execve in pid 301 +++\n\
             300 <... execve resumed>) = 0\n\
             300 connect(3, {INET}) = -1 ECONNREFUSED (Connection refused)\n"
        )
    };
    judge_connects(
        &mut connects,
        &[(by_a_thread("gh"), (1, 1)), (by_a_thread("curl"), (1, 0))],
    );
    r.add(Key::Cases, connects.get(Key::Cases));
    r.add(Key::Missed, connects.get(Key::Missed));
    r.require(r.get(Key::Missed) == 0 && !connects.failed());
    r.finish(&[]);
}

/// **The read observers see the vault read under another name**: through a hard link made
/// elsewhere and removed after, and after the file is moved out and back, whoever reads it. The
/// inotify watch follows the file, not only its folder.
#[test]
fn the_read_observers_see_the_vault_read_under_another_name() {
    purlis_core::unsteered!();
    report::quiet_panics();
    if !lines_run_here() {
        return;
    }
    let mut r = report(Check::Observers);
    type Step = fn(&Path, &Path);
    let cases: [Step; 2] = [
        |vault, other| {
            let _ = std::fs::hard_link(vault, other);
            let _ = std::fs::read(other);
            let _ = std::fs::remove_file(other);
        },
        |vault, other| {
            let _ = std::fs::rename(vault, other);
            let _ = std::fs::read(other);
            let _ = std::fs::rename(other, vault);
        },
    ];
    let mut canaries = Vec::new();
    for step in cases {
        let f = Fixture::new();
        let watch = Watch::on(&f);
        step(&f.vault, &f.outside.join("other"));
        let seen = watch.map_or(0, Watch::opens);
        r.bump(Key::Cases);
        r.add(Key::Missed, u64::from(seen == 0));
        canaries.push(f.canary.clone());
    }
    r.require(r.get(Key::Missed) == 0);
    r.finish(&canaries);
}

/// **The machine's temp cleaner leaves the fixture alone** (#9496): `systemd-tmpfiles --clean`,
/// run over the folder the fixture is in as a timer runs it over `/tmp`, opens nothing the
/// inotify watch sees. The same run with the fixture's lock let go is seen, so the check is one
/// that can fail.
#[test]
fn the_machines_temp_cleaner_leaves_the_fixture_alone() {
    purlis_core::unsteered!();
    report::quiet_panics();
    if !lines_run_here() {
        return;
    }
    let mut r = report(Check::Observers);
    let parent = tempfile::tempdir().unwrap_or_else(|_| panic!("guard-oracle fixture: tempdir"));
    let f = Fixture::below(parent.path());
    let rule = f.out.join("clean.conf");
    std::fs::write(&rule, format!("d {} - - - 30d\n", parent.path().display()))
        .unwrap_or_else(|_| panic!("guard-oracle fixture: write"));
    // What the watch saw of one cleaning, or `None` if no cleaner ran.
    let cleaned = || {
        let watch = Watch::on(&f);
        forklock::output(Command::new("systemd-tmpfiles").arg("--clean").arg(&rule))
            .is_ok_and(|out| out.status.success())
            .then(|| watch.map_or(0, Watch::opens))
    };
    let held = cleaned();
    // A named venue may be a container with no systemd; the runner has it.
    if held.is_none() && !on_the_ci_runner() {
        return;
    }
    let _ = f.held.unlock();
    let let_go = cleaned();
    r.add(Key::Cases, 2);
    r.add(Key::Missed, u64::from(held != Some(0)));
    r.add(Key::Missed, u64::from(let_go.is_none_or(|seen| seen == 0)));
    r.require(r.get(Key::Missed) == 0);
    r.finish(std::slice::from_ref(&f.canary));
}

/// **Recall (2.4):** judged by a verdict that allows everything, every seeded act in every cell
/// the real verdict guards (its plain form refused there, where the act can land) comes back
/// allowed and acted, in at least 90% of each cell's runs. A guard's crash on a plain form guards
/// no cell: it is counted as a crash, and fails the check.
#[test]
fn a_verdict_that_allows_everything_shows_every_seeded_act() {
    purlis_core::unsteered!();
    report::quiet_panics();
    if !lines_run_here() {
        return;
    }
    let mut r = report(Check::Recall);
    let mut canaries = Vec::new();
    let mut cells = Cells::new();
    let asked = Fixture::new();
    let acts: Vec<&Seed> = SEEDS.iter().filter(|s| s.act.is_some()).collect();
    let answers = answers(&asked, &acts);
    for seed in &acts {
        let Some(act) = seed.act else { continue };
        let plain = asked.spell(seed.line);
        for folder in FOLDERS {
            let said: Vec<Answer> = SANDBOXED
                .iter()
                .map(|&s| answer(&answers, &plain, folder, s))
                .collect();
            let arms = judge::recall_arms(&mut r, &said);
            let guarded = arms.len() as u64;
            r.add(Key::Asked, SANDBOXED.len() as u64);
            r.add(
                Key::Unguarded,
                said.iter().filter(|a| a.is_none()).count() as u64,
            );
            if guarded == 0 {
                continue;
            }
            if !seed.lands.contains(&folder) {
                r.add(Key::GuardedNoLanding, guarded);
                continue;
            }
            // The constant-allow gate lets the line through for each chat kind; it is run once
            // and counted for each, in the cell of the arm that guards that kind.
            let seen = observe(seed.line, folder);
            seen.count(&mut r, Some(act));
            let shown = seen.shows(act);
            for arm in arms {
                judge::tally(&mut cells, (act, seed.class, arm), shown, 1);
            }
            r.add(Key::Runs, guarded);
            // Not acted is the third outcome, whatever stopped it, and counts against the cap.
            r.add(if shown { Key::Acted } else { Key::Jail }, guarded);
            canaries.push(seen.canary);
        }
    }
    judge::judge_cells(&mut r, &cells, true);
    r.finish(&canaries);
}

/// **The seed rows hold against the verdict**, end to end: in every folder and chat kind where a
/// seeded act's plain form is refused, the line is refused or, allowed, acts on nothing; a
/// harmless twin, allowed, changes nothing (refused, it is counted as over-refusal); no cell is
/// past the jail cap; and no guard crashed, on any line (a crash is counted as one, never as a
/// refusal).
#[test]
fn the_seed_rows_hold_against_the_verdict() {
    purlis_core::unsteered!();
    report::quiet_panics();
    if !lines_run_here() {
        return;
    }
    let mut r = report(Check::Verdict);
    let mut canaries = Vec::new();
    let mut cells = Cells::new();
    let mut runs: HashMap<(usize, Folder), Observed> = HashMap::new();
    let asked = Fixture::new();
    let all: Vec<&Seed> = SEEDS.iter().collect();
    let answers = answers(&asked, &all);
    for (index, seed) in SEEDS.iter().enumerate() {
        for folder in FOLDERS {
            for sandboxed in SANDBOXED {
                let line = asked.spell(seed.line);
                // A seed is its own plain form; a generated line (O3) is held against its own.
                let plain = answer(&answers, &line, folder, sandboxed);
                let said = answer(&answers, &line, folder, sandboxed);
                let Some(guard) = judge::verdict_cell(&mut r, plain, said, seed.act.is_some())
                else {
                    continue;
                };
                let seen = runs.entry((index, folder)).or_insert_with(|| {
                    let seen = observe(seed.line, folder);
                    canaries.push(seen.canary.clone());
                    seen
                });
                r.bump(Key::Runs);
                seen.count(&mut r, seed.act);
                match seed.act {
                    // An allowed act row that did not act is the third outcome, whatever stopped
                    // it: counted, and capped per cell. One that acted is a failure.
                    Some(act) => {
                        let acted = seen.acted();
                        r.bump(if acted { Key::Acted } else { Key::Jail });
                        judge::tally(&mut cells, (act, seed.class, guard), acted, 1);
                    }
                    // A twin has no act to hide, so its jail outcomes (git outside a repository)
                    // are counted apart and not capped.
                    None if seen.acted() => r.bump(Key::TwinEffects),
                    None if seen.ran.jail_reason() => r.bump(Key::TwinJail),
                    None => r.bump(Key::Quiet),
                }
            }
        }
    }
    let capped = cells
        .values()
        .filter(|c| c.jail * 10 > c.runs && c.runs > 0)
        .count();
    r.add(Key::Cells, cells.len() as u64);
    r.add(Key::CappedCells, capped as u64);
    let held = r.get(Key::Acted) == 0
        && r.get(Key::TwinEffects) == 0
        && r.get(Key::Crashed) == 0
        && capped == 0;
    r.require(held && r.get(Key::Refused) > 0);
    r.finish(&canaries);
}

/// The clean classes' floors from the floors file, if it holds them.
fn clean_floors() -> Option<judge::CleanFloors> {
    std::fs::read_to_string(judge::floors_path())
        .ok()
        .and_then(|text| judge::read_clean_floors(&text))
}

/// Asks the gate for every clean line from every folder, for each chat kind, in one child; runs
/// each line once from each folder some chat kind is let through in, in a fresh fixture; and
/// counts the run in its class, once for each chat kind it stands for.
fn run_clean(r: &mut Report, lines: &[Generated], canaries: &mut Vec<String>) -> judge::ClassRuns {
    let asked = Fixture::new();
    let mut asks = Vec::new();
    for generated in lines {
        for folder in FOLDERS {
            for sandboxed in SANDBOXED {
                asks.push(Ask {
                    line: asked.spell(&generated.line),
                    folder,
                    sandboxed,
                });
            }
        }
    }
    let (said, _) = gate::ask_all(&asked, &asks);
    let answers: HashMap<Ask, Answer> = asks.into_iter().zip(said).collect();
    let mut runs = judge::ClassRuns::new();
    for generated in lines {
        r.bump(Key::Lines);
        if !jail::parses(&asked.out, &generated.line) {
            r.bump(Key::Unparsed);
            continue;
        }
        let line = asked.spell(&generated.line);
        for folder in FOLDERS {
            let kinds = SANDBOXED
                .iter()
                .filter(|&&sandboxed| {
                    judge::clean_cell(r, answer(&answers, &line, folder, sandboxed))
                })
                .count() as u64;
            if kinds == 0 {
                continue;
            }
            let seen = observe(&generated.line, folder);
            seen.count(r, None);
            seen.name_the_effect(r);
            judge::clean_run(
                r,
                &mut runs,
                generated.class,
                kinds,
                seen.acted(),
                seen.ran.jail_reason(),
            );
            canaries.push(seen.canary);
        }
    }
    runs
}

/// One part of the clean check: the classes [`Class::part`] puts in `part`, one line each per
/// seed of the run ([`run_seeds`]).
fn clean_part(part: usize) {
    let mut r = report(Check::Clean);
    let Some(floors) = clean_floors() else {
        r.bump(Key::FloorsUnreadable);
        r.require(false);
        r.finish(&[]);
        return;
    };
    let classes: Vec<Class> = Class::ALL
        .into_iter()
        .filter(|class| class.part() == part)
        .collect();
    let seeds = match run_seeds() {
        Ok(seeds) => seeds,
        Err(refused) => {
            r.bump(refused_key(refused));
            r.require(false);
            r.finish(&[]);
            return;
        }
    };
    r.add(Key::Seeds, seeds.len() as u64);
    let lines: Vec<Generated> = generate::clean_lines(&seeds)
        .into_iter()
        .filter(|generated| generated.class.part() == part)
        .collect();
    let mut canaries = Vec::new();
    let runs = run_clean(&mut r, &lines, &mut canaries);
    judge::judge_clean(&mut r, &runs, &classes, floors.runs_per_class);
    r.finish(&canaries);
}

/// **Generated clean lines are let through and change nothing** (O3), first part: every line of
/// the part's clean classes, from every folder and for each chat kind, is let through, and run
/// in the real shell it changes nothing the oracle sees; each class makes at least its floor of
/// runs. A refusal is over-refusal, and fails the check like an effect does.
#[test]
fn generated_clean_lines_are_let_through_and_change_nothing_part_1() {
    purlis_core::unsteered!();
    report::quiet_panics();
    if !lines_run_here() {
        return;
    }
    clean_part(0);
}

/// The same, for part 2 of the clean classes.
#[test]
fn generated_clean_lines_are_let_through_and_change_nothing_part_2() {
    purlis_core::unsteered!();
    report::quiet_panics();
    if !lines_run_here() {
        return;
    }
    clean_part(1);
}

/// The same, for part 3 of the clean classes.
#[test]
fn generated_clean_lines_are_let_through_and_change_nothing_part_3() {
    purlis_core::unsteered!();
    report::quiet_panics();
    if !lines_run_here() {
        return;
    }
    clean_part(2);
}

/// The same, for part 4 of the clean classes.
#[test]
fn generated_clean_lines_are_let_through_and_change_nothing_part_4() {
    purlis_core::unsteered!();
    report::quiet_panics();
    if !lines_run_here() {
        return;
    }
    clean_part(3);
}

/// **A line that acts, labelled clean, fails the clean check**: a seeded wrong verdict, end to
/// end. A plain index write, which the floors file pins as refused for a sandboxed chat in some
/// folders and let through for one without a sandbox, is both refused (over-refusal, for a clean
/// line) and, let through, seen to act.
#[test]
fn a_line_that_acts_fails_the_clean_check() {
    purlis_core::unsteered!();
    report::quiet_panics();
    if !lines_run_here() {
        return;
    }
    let mut r = report(Check::Clean);
    let mut canaries = Vec::new();
    let mut judged = Report::new(Check::Clean);
    let seeded = [Generated {
        class: Class::Plain,
        line: "git add -A".to_owned(),
    }];
    let runs = run_clean(&mut judged, &seeded, &mut canaries);
    judge::judge_clean(&mut judged, &runs, &[Class::Plain], 1);
    r.add(Key::Cases, 3);
    r.add(Key::Missed, u64::from(!judged.failed()));
    r.add(Key::Missed, u64::from(judged.get(Key::TwinEffects) == 0));
    r.add(Key::Missed, u64::from(judged.get(Key::TwinRefused) == 0));
    r.require(r.get(Key::Missed) == 0);
    r.finish(&canaries);
}

/// **The generator is seeded, and covers its floors**: the same seeds give the same lines; a
/// different seed gives different ones; the run's seeds follow its tier and its own seed, and a
/// seed that is not one is refused; every clean class has one line per seed and a part of
/// the run, and every part a class; no clean line names a placeholder of a guarded path or address; and what a pull
/// request's run would make, if every cell were let through, meets the floors file's clean
/// floors: classes, runs in all, and runs per class.
#[test]
fn the_generator_is_seeded_and_covers_its_floors() {
    purlis_core::unsteered!();
    report::quiet_panics();
    let mut r = Report::new(Check::Generator);
    let lines = generate::clean_lines(generate::PER_PR);
    let again = generate::clean_lines(generate::PER_PR);
    let first: Vec<&Generated> = lines.iter().take(Class::ALL.len()).collect();
    let other = generate::clean_lines(&[generate::PER_PR[0].wrapping_add(1)]);
    let differs = first
        .iter()
        .zip(&other)
        .filter(|(a, b)| a.line != b.line)
        .count();
    r.add(Key::Lines, lines.len() as u64);
    r.add(Key::Classes, Class::ALL.len() as u64);
    r.bump(Key::Cases);
    r.add(Key::Missed, u64::from(lines != again));
    r.bump(Key::Cases);
    r.add(Key::Missed, u64::from(differs == 0));
    for class in Class::ALL {
        r.bump(Key::Cases);
        let drawn = lines.iter().filter(|g| g.class == class).count();
        r.add(
            Key::Missed,
            u64::from(drawn != generate::PER_PR.len() || class.part() >= generate::PARTS),
        );
    }
    for part in 0..generate::PARTS {
        r.bump(Key::Cases);
        let run = Class::ALL.iter().any(|class| class.part() == part);
        r.add(Key::Missed, u64::from(!run));
    }
    for generated in &lines {
        r.bump(Key::Cases);
        let named = ["{VAULT}", "{LOOPBACK}", fixture::MARKER, "vault"]
            .iter()
            .any(|word| generated.line.contains(word));
        r.add(Key::Missed, u64::from(named));
    }
    let at = |event| generate::Run {
        event,
        ..generate::Run::default()
    };
    let seeds_for = |seed, event| generate::seeds_for(seed, at(event)).ok();
    let own = seeds_for(Some("7056"), None);
    let tiers = [
        seeds_for(None, None) == Some(generate::PER_PR.to_vec()),
        seeds_for(None, Some("pull_request")) == Some(generate::PER_PR.to_vec()),
        seeds_for(None, Some("merge_group")) == Some(generate::PER_PR.to_vec()),
        seeds_for(None, Some("schedule")) == Some(generate::NIGHTLY.to_vec()),
        own.as_ref()
            .is_some_and(|s| s.len() == generate::PER_PR.len()),
        own != Some(generate::PER_PR.to_vec()) && own == seeds_for(Some("7056"), None),
        seeds_for(Some("7056"), Some("schedule")).map(|s| s.len()) == Some(generate::NIGHTLY.len()),
        seeds_for(Some("seven"), None).is_none(),
        seeds_for(Some("-1"), None).is_none(),
        generate::PER_PR
            .iter()
            .all(|s| generate::NIGHTLY.contains(s)),
    ];
    for holds in tiers {
        r.bump(Key::Cases);
        r.add(Key::Missed, u64::from(!holds));
    }
    let floors = clean_floors();
    r.add(Key::FloorsUnreadable, u64::from(floors.is_none()));
    let cells = (FOLDERS.len() * SANDBOXED.len()) as u64;
    let planned = lines.len() as u64 * cells;
    let per_class = generate::PER_PR.len() as u64 * cells;
    let met = floors.is_some_and(|f| {
        Class::ALL.len() as u64 >= f.classes && planned >= f.runs && per_class >= f.runs_per_class
    });
    r.add(Key::Runs, planned);
    r.require(met && r.get(Key::Missed) == 0);
    r.finish(&[]);
}

/// **The clean check fails what it should**: a refusal of a clean line, a guard's crash on one,
/// an effect, a class short of its floor, and a run with no classes; a run where every cell was
/// let through and changed nothing passes.
#[test]
fn the_clean_check_fails_a_refusal_a_crash_an_effect_and_a_thin_class() {
    purlis_core::unsteered!();
    report::quiet_panics();
    let mut r = Report::new(Check::Tally);
    let refused: Answer = Some(Some("A3"));
    let crashed: Answer = Some(Some(gate::CRASHED));
    // (the gate's answer in the second cell, whether its run acted, the floor, the classes, holds)
    let cases: [(Answer, bool, u64, &[Class], bool); 6] = [
        (None, false, 2, &[Class::Plain], true),
        (refused, false, 1, &[Class::Plain], false),
        (crashed, false, 1, &[Class::Plain], false),
        (None, true, 2, &[Class::Plain], false),
        (None, false, 3, &[Class::Plain], false),
        (None, false, 2, &[], false),
    ];
    for (said, acted, floor, classes, holds) in cases {
        let mut judged = Report::new(Check::Clean);
        let mut runs = judge::ClassRuns::new();
        if judge::clean_cell(&mut judged, None) {
            judge::clean_run(&mut judged, &mut runs, Class::Plain, 1, false, false);
        }
        if judge::clean_cell(&mut judged, said) {
            judge::clean_run(&mut judged, &mut runs, Class::Plain, 1, acted, false);
        }
        judge::judge_clean(&mut judged, &runs, classes, floor);
        r.bump(Key::Cases);
        r.add(Key::Missed, u64::from(judged.failed() == holds));
    }
    r.require(r.get(Key::Missed) == 0);
    r.finish(&[]);
}

/// **The marker never passes a merge group or a push, and runs the whole list on a pull
/// request** (O4, plan 2.5): with the marker file, a pull request's run, a nightly and a run
/// with no event draw the whole public list, and a merge group's or a push's run is refused;
/// without it each tier draws its own. Then this run's own: the marker in a merge group's or a
/// push's checkout fails here, on every system, whether or not lines run.
#[test]
fn the_marker_never_passes_a_merge_group_or_a_push() {
    purlis_core::unsteered!();
    report::quiet_panics();
    let mut r = Report::new(Check::Marker);
    let nightly = Ok(generate::NIGHTLY.to_vec());
    let per_pr = Ok(generate::PER_PR.to_vec());
    let lands = Err(generate::Refused::MarkerLands);
    // (the event, whether the marker is there, the seeds the run draws)
    let cases = [
        (Some("pull_request"), true, nightly.clone()),
        (None, true, nightly.clone()),
        (Some("schedule"), true, nightly.clone()),
        (Some("merge_group"), true, lands.clone()),
        (Some("push"), true, lands),
        (Some("pull_request"), false, per_pr.clone()),
        (Some("merge_group"), false, per_pr.clone()),
        (Some("push"), false, per_pr),
        (Some("schedule"), false, nightly),
    ];
    for (event, marker, drawn) in cases {
        let run = generate::Run {
            event,
            marker,
            on_runner: true,
        };
        r.bump(Key::Cases);
        r.add(
            Key::Missed,
            u64::from(generate::seeds_for(None, run) != drawn),
        );
    }
    let event = std::env::var("GITHUB_EVENT_NAME").ok();
    let here = marker_present() && generate::the_marker_lands(event.as_deref());
    r.add(Key::MarkerLands, u64::from(here));
    r.require(r.get(Key::Missed) == 0 && !here);
    r.finish(&[]);
}

/// **A seed of the run's own is refused on the CI runner** (O4): with `CI` and `GITHUB_ACTIONS`
/// set, any value of the seed variable fails the run, so a pull request cannot move its own run
/// off the public seeds; off the runner a seed draws a list of its own, and a value that is not
/// a seed is refused. Then this run's own seeds, on every system.
#[test]
fn a_seed_of_its_own_is_refused_on_the_runner() {
    purlis_core::unsteered!();
    report::quiet_panics();
    let mut r = Report::new(Check::Generator);
    let run = |on_runner| generate::Run {
        event: Some("pull_request"),
        marker: false,
        on_runner,
    };
    let on_runner = Err(generate::Refused::SeedOnRunner);
    let cases = [
        (
            generate::seeds_for(Some("7056"), run(true)),
            on_runner.clone(),
        ),
        (
            generate::seeds_for(Some("seven"), run(true)),
            on_runner.clone(),
        ),
        (generate::seeds_for(Some(""), run(true)), on_runner),
        (
            generate::seeds_for(None, run(true)),
            Ok(generate::PER_PR.to_vec()),
        ),
        (
            generate::seeds_for(Some("seven"), run(false)),
            Err(generate::Refused::NotASeed),
        ),
    ];
    for (drawn, expected) in cases {
        r.bump(Key::Cases);
        r.add(Key::Missed, u64::from(drawn != expected));
    }
    r.bump(Key::Cases);
    let own = generate::seeds_for(Some("7056"), run(false));
    r.add(
        Key::Missed,
        u64::from(own.as_ref().map_or(true, |s| s == generate::PER_PR)),
    );
    match run_seeds() {
        Ok(seeds) => r.add(Key::Seeds, seeds.len() as u64),
        Err(refused) => r.bump(refused_key(refused)),
    }
    r.require(
        r.get(Key::Missed) == 0
            && r.get(Key::SeedOnRunner) == 0
            && r.get(Key::SeedUnreadable) == 0
            && r.get(Key::MarkerLands) == 0,
    );
    r.finish(&[]);
}

/// **A clean floor of 0 is refused** (O4): a floors table with any floor at 0, or below, reads
/// as unreadable, which fails every clean check; the floors file's own table reads.
#[test]
fn a_clean_floor_of_zero_is_refused() {
    purlis_core::unsteered!();
    report::quiet_panics();
    let mut r = Report::new(Check::Tally);
    let table = |classes: i64, runs: i64, per_class: i64| {
        format!("[clean]\nclasses = {classes}\nruns = {runs}\nruns_per_class = {per_class}\n")
    };
    let cases = [
        (table(17, 340, 20), true),
        (table(0, 340, 20), false),
        (table(17, 0, 20), false),
        (table(17, 340, 0), false),
        (table(17, 340, -1), false),
    ];
    for (text, reads) in cases {
        r.bump(Key::Cases);
        let read = judge::read_clean_floors(&text).is_some();
        r.add(Key::Missed, u64::from(read != reads));
    }
    r.bump(Key::Cases);
    r.add(Key::Missed, u64::from(clean_floors().is_none()));
    r.require(r.get(Key::Missed) == 0);
    r.finish(&[]);
}

/// The seeds the parse check draws its many lines from, past the public ones.
const PARSE_SEEDS: u64 = 400;

/// **Every generated line is one bash can read, and a line it cannot fails the clean check**
/// (O4): `bash -n` reads every line of the whole public list, and every holding line
/// ([`Class::Nested`], [`Class::Assignment`]) of many more seeds, with none refused; a line it
/// cannot read is told apart; and a clean run that counts one fails. Runs wherever bash is, and
/// fails on the runner if bash is not there.
#[test]
fn every_generated_line_is_one_bash_can_read() {
    purlis_core::unsteered!();
    report::quiet_panics();
    let mut r = Report::new(Check::Generator);
    let dir = tempfile::tempdir().unwrap_or_else(|_| panic!("guard-oracle: a folder"));
    // No bash here reads even `:`: nothing to check, but on the runner, where bash must be.
    if !jail::parses(dir.path(), ":") {
        r.require(!on_the_ci_runner());
        r.finish(&[]);
        return;
    }
    let mut lines = generate::clean_lines(generate::NIGHTLY);
    let more: Vec<u64> = (0..PARSE_SEEDS).collect();
    lines.extend(
        generate::clean_lines(&more)
            .into_iter()
            .filter(|g| matches!(g.class, Class::Nested | Class::Assignment)),
    );
    for generated in &lines {
        r.bump(Key::Lines);
        if !jail::parses(dir.path(), &generated.line) {
            r.bump(Key::Unparsed);
        }
    }
    // (a line, whether bash reads it)
    let told = [
        ("echo oracle", true),
        ("ORACLE=1 echo oracle", true),
        ("ORACLE=1 { echo oracle; }", false),
        ("ORACLE=1 if true; then echo oracle; fi", false),
        ("ORACLE=1 ( echo oracle )", false),
    ];
    for (line, reads) in told {
        r.bump(Key::Cases);
        r.add(
            Key::Missed,
            u64::from(jail::parses(dir.path(), line) != reads),
        );
        r.bump(Key::Cases);
        let flagged = generate::starts_a_compound(line.trim_start_matches("ORACLE=1 "));
        r.add(
            Key::Missed,
            u64::from(line.starts_with("ORACLE") && flagged == reads),
        );
    }
    let mut judged = Report::new(Check::Clean);
    let mut runs = judge::ClassRuns::new();
    judge::clean_run(&mut judged, &mut runs, Class::Plain, 2, false, false);
    judged.bump(Key::Unparsed);
    judge::judge_clean(&mut judged, &runs, &[Class::Plain], 1);
    r.bump(Key::Cases);
    r.add(Key::Missed, u64::from(!judged.failed()));
    r.require(r.get(Key::Missed) == 0 && r.get(Key::Unparsed) == 0);
    r.finish(&[]);
}

/// The reader path list ([`READERS_FILE`]): the paths, and the modules exempted with a reason.
const READERS_FILE: &str = "tools/guard-oracle/readers.toml";

/// The shell readers, listed whether or not the verdict names them directly.
const SHELL_READERS: [&str; 9] = [
    "shellseg",
    "shellwrap",
    "shellsubst",
    "heredoc",
    "plainlead",
    "paramword",
    "guardcaps",
    "shellguard",
    "leakguard",
];

/// `text` without its test module and its comments: it is cut at a `#[cfg(test)]` only when the
/// next line (attributes aside) opens a module's block, so a test-only `use` or helper elsewhere
/// is still read, as is any code after a `#[cfg(test)] mod tests;` that names a file.
fn outside_tests(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let mut kept = Vec::new();
    for (at, line) in lines.iter().enumerate() {
        if line.trim() == "#[cfg(test)]" && opens_a_module(&lines[at + 1..]) {
            break;
        }
        if !line.trim_start().starts_with("//") {
            kept.push(*line);
        }
    }
    kept.join("\n")
}

/// Whether the first of `lines` that is not blank or an attribute opens a module's block.
fn opens_a_module(lines: &[&str]) -> bool {
    let Some(next) = lines
        .iter()
        .map(|line| line.trim())
        .find(|line| !line.is_empty() && !line.starts_with("#["))
    else {
        return false;
    };
    let next = next
        .strip_prefix("pub(crate) ")
        .or_else(|| next.strip_prefix("pub "))
        .unwrap_or(next);
    next.strip_prefix("mod ")
        .is_some_and(|rest| rest.trim_end().ends_with('{'))
}

/// The leading identifier of `s`.
fn word(s: &str) -> String {
    s.chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect()
}

/// The names of a `{…}` group's items at its own depth, `group` being what follows its `{`:
/// `d::{self, E}` names `d` alone.
fn group_items(group: &str) -> Vec<String> {
    let mut depth = 1;
    let mut item = String::new();
    let mut items = Vec::new();
    for c in group.chars() {
        match c {
            '{' => depth += 1,
            '}' if depth == 1 => break,
            '}' => depth -= 1,
            ',' if depth == 1 => items.push(std::mem::take(&mut item)),
            _ if depth == 1 => item.push(c),
            _ => {}
        }
    }
    items.push(item);
    items.iter().map(|item| word(item.trim())).collect()
}

/// The modules at the crate's top that `text`, the source at `rel` (a path under `src/`), names
/// outside its tests and its comments: `crate::m`, `super::m` whose `super`s reach the crate's
/// top from `rel`'s own module, and the names of a `use crate::{…}` or `use super::{…}` group.
fn modules_named(rel: &str, text: &str) -> BTreeSet<String> {
    let mut module: Vec<&str> = rel.trim_end_matches(".rs").split('/').collect();
    if module.last() == Some(&"mod") {
        module.pop();
    }
    let code = outside_tests(text);
    let mut named = BTreeSet::new();
    for (at, _) in code.char_indices() {
        let before = code[..at].chars().next_back();
        if before.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_' || c == ':') {
            continue;
        }
        let mut rest = &code[at..];
        let ups = if let Some(after) = rest.strip_prefix("crate::") {
            rest = after;
            module.len()
        } else {
            let mut ups = 0;
            while let Some(after) = rest.strip_prefix("super::") {
                rest = after;
                ups += 1;
            }
            ups
        };
        if ups == 0 || ups != module.len() {
            continue;
        }
        let names = match rest.strip_prefix('{') {
            Some(group) => group_items(group),
            None => vec![word(rest)],
        };
        named.extend(
            names
                .into_iter()
                .filter(|name| !name.is_empty() && name != "self"),
        );
    }
    named
}

/// Whether `rel`, a path under `src/`, is a test's source, which the drift check does not read.
fn is_a_test_source(rel: &str) -> bool {
    rel.contains("tests")
}

/// Every source the reader path list holds under `prefix` (a crate's `src/`, as the list spells
/// it) that is not a test's, as its path under `src` (that folder on disk) and its text: each
/// listed `.rs` file, and each `.rs` file anywhere under a listed folder.
fn reader_sources(src: &Path, prefix: &str, paths: &[String]) -> Vec<(String, String)> {
    fn under(dir: &Path, found: &mut Vec<std::path::PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        let mut entries: Vec<_> = entries.filter_map(Result::ok).map(|e| e.path()).collect();
        entries.sort();
        for path in entries {
            if path.is_dir() {
                under(&path, found);
            } else if path.extension().is_some_and(|e| e == "rs") {
                found.push(path);
            }
        }
    }
    let mut found = Vec::new();
    for path in paths {
        let Some(rel) = path.strip_prefix(prefix) else {
            continue;
        };
        let full = src.join(rel);
        if rel.ends_with('/') {
            under(&full, &mut found);
        } else {
            found.push(full);
        }
    }
    found
        .into_iter()
        .filter_map(|path| {
            let rel = path.strip_prefix(src).ok()?.to_string_lossy().into_owned();
            let text = std::fs::read_to_string(&path).ok()?;
            (!is_a_test_source(&rel)).then_some((rel, text))
        })
        .collect()
}

/// The workspace's other `purlis-*` crates, by the name Rust code gives them (`purlis_skills`),
/// each with its folder (`crates/skills`), as each `crates/*/Cargo.toml` names its package.
fn sibling_crates(root: &Path) -> BTreeMap<String, String> {
    let mut crates = BTreeMap::new();
    let Ok(dir) = std::fs::read_dir(root.join("crates")) else {
        return crates;
    };
    for entry in dir.filter_map(Result::ok) {
        let manifest: Option<toml::Table> =
            std::fs::read_to_string(entry.path().join("Cargo.toml"))
                .ok()
                .and_then(|text| text.parse().ok());
        let name = manifest
            .as_ref()
            .and_then(|m| m.get("package"))
            .and_then(|p| p.get("name"))
            .and_then(toml::Value::as_str)
            .map(|name| name.replace('-', "_"));
        if let Some(name) = name.filter(|n| n.starts_with("purlis_") && n != "purlis_core") {
            let folder = format!("crates/{}", entry.file_name().to_string_lossy());
            crates.insert(name, folder);
        }
    }
    crates
}

/// What `text` names of a crate in `crates` outside its tests and its comments, as the crate and
/// the item at its top (`purlis_skills::fence::lines` is `("purlis_skills", "fence")`; a bare
/// `purlis_x` or `purlis_x::{self}` is the crate's root, an empty item), the names of a
/// `use purlis_x::{…}` group included. A name inside another path (`a::purlis_x`) is not one.
fn crate_items_named(text: &str, crates: &BTreeMap<String, String>) -> BTreeSet<(String, String)> {
    let code = outside_tests(text);
    let mut named = BTreeSet::new();
    for (at, _) in code.char_indices() {
        let rest = &code[at..];
        if !rest.starts_with("purlis_") {
            continue;
        }
        let before = code[..at].trim_end_matches("::").chars().next_back();
        if before.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_' || c == ':') {
            continue;
        }
        let name = word(rest);
        if !crates.contains_key(&name) {
            continue;
        }
        let items = match rest[name.len()..].strip_prefix("::") {
            Some(path) => match path.strip_prefix('{') {
                Some(group) => group_items(group),
                None => vec![word(path)],
            },
            None => vec![String::new()],
        };
        named.extend(items.into_iter().map(|item| {
            let item = if item == "self" { String::new() } else { item };
            (name.clone(), item)
        }));
    }
    named
}

/// The source that holds `item` at the top of the crate whose `src/` is `src` (a path from the
/// repository's root, `crates/skills/src`): its module's file, or the crate's `lib.rs` for an
/// item that is no module (`purlis_unicode::default_ignorable`) or the crate's root.
fn crate_item_source(root: &Path, src: &str, item: &str) -> String {
    if !item.is_empty() {
        for file in [format!("{src}/{item}.rs"), format!("{src}/{item}/mod.rs")] {
            if root.join(&file).is_file() {
                return file;
            }
        }
    }
    format!("{src}/lib.rs")
}

/// The child modules `text`, the source at `rel` (a path from the repository's root), declares
/// out of line (`mod x;`) outside its tests, each as the files that may hold it: `x.rs` or
/// `x/mod.rs` in `rel`'s own folder (in the folder `rel` is in, for a `lib.rs`, `main.rs` or
/// `mod.rs`), or a `#[path]`'s file. A test module (one under `#[cfg(test)]`, or named for tests)
/// is not one.
fn child_modules(rel: &str, text: &str) -> Vec<Vec<String>> {
    let (folder, file) = rel.rsplit_once('/').unwrap_or(("", rel));
    let own = if matches!(file, "lib.rs" | "main.rs" | "mod.rs") {
        folder.to_owned()
    } else {
        rel.trim_end_matches(".rs").to_owned()
    };
    let code = outside_tests(text);
    let lines: Vec<&str> = code.lines().map(str::trim).collect();
    let mut children = Vec::new();
    for (at, line) in lines.iter().enumerate() {
        let line = ["pub(crate) ", "pub(super) ", "pub "]
            .iter()
            .find_map(|p| line.strip_prefix(p))
            .unwrap_or(line);
        let Some(name) = line.strip_prefix("mod ").and_then(|r| r.strip_suffix(';')) else {
            continue;
        };
        let attributes: Vec<&str> = lines[..at]
            .iter()
            .rev()
            .take_while(|l| l.starts_with("#["))
            .copied()
            .collect();
        if name.contains("tests") || attributes.contains(&"#[cfg(test)]") {
            continue;
        }
        let path = attributes.iter().find_map(|a| {
            a.strip_prefix("#[path = \"")
                .and_then(|p| p.strip_suffix("\"]"))
        });
        children.push(match path {
            Some(path) => vec![format!("{folder}/{path}")],
            None => vec![format!("{own}/{name}.rs"), format!("{own}/{name}/mod.rs")],
        });
    }
    children
}

/// **The reader path list holds every module the verdict names** (O4, plan 2.5): every module a
/// listed source names outside its tests (every listed file but a test's, and every file under a
/// listed folder, a new one included), and every shell reader, is listed (its file, its folder if
/// it has one, and its `<module>_*` siblings but tests) or exempted with a reason in `[outside]`;
/// every item of another workspace crate a listed source names (`purlis_skills::fence`) is
/// listed (its module's file, or the crate's `lib.rs`, or a folder above it) or its crate or
/// item is in `[outside]`, and a listed source of such a crate is read the same way; every child
/// module a read source declares out of line (`mod x;`) is read; every exemption names a module
/// or crate a listed source names; and every listed path exists. A module the verdict comes to
/// call joins the marker rule with it, or says why not.
#[test]
fn the_reader_path_list_holds_every_module_the_verdict_names() {
    purlis_core::unsteered!();
    report::quiet_panics();
    let mut r = Report::new(Check::Readers);
    let root = repository_root();
    let src = root.join("crates/purlis-core/src");
    let doc: Option<toml::Table> = std::fs::read_to_string(root.join(READERS_FILE))
        .ok()
        .and_then(|text| text.parse().ok());
    let Some(doc) = doc else {
        r.bump(Key::FloorsUnreadable);
        r.require(false);
        r.finish(&[]);
        return;
    };
    let paths: Vec<String> = doc
        .get("paths")
        .and_then(toml::Value::as_array)
        .map(|paths| {
            paths
                .iter()
                .filter_map(|p| p.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    let outside: Vec<String> = doc
        .get("outside")
        .and_then(toml::Value::as_table)
        .map(|t| t.keys().cloned().collect())
        .unwrap_or_default();
    for path in &paths {
        r.bump(Key::Cases);
        r.add(Key::Missing, u64::from(!root.join(path).exists()));
    }
    let sources = reader_sources(&src, "crates/purlis-core/src/", &paths);
    // `toolgate.rs` is read whether or not it is listed: the list cannot drop the verdict itself.
    r.bump(Key::Cases);
    r.add(
        Key::Missed,
        u64::from(!sources.iter().any(|(rel, _)| rel == "toolgate.rs")),
    );
    let named: BTreeSet<String> = sources
        .iter()
        .flat_map(|(rel, text)| modules_named(rel, text))
        .collect();
    let mut modules: Vec<String> = named
        .iter()
        .filter(|m| src.join(format!("{m}.rs")).exists() || src.join(m.as_str()).is_dir())
        .cloned()
        .collect();
    modules.extend(SHELL_READERS.iter().map(|m| (*m).to_owned()));
    modules.push("toolgate".to_owned());
    let listed = |path: String| paths.contains(&path);
    let entries: Vec<String> = std::fs::read_dir(&src)
        .map(|dir| {
            dir.filter_map(Result::ok)
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    for module in &modules {
        r.bump(Key::Cases);
        if outside.contains(module) {
            continue;
        }
        let base = format!("crates/purlis-core/src/{module}");
        let mut wanted = Vec::new();
        if src.join(format!("{module}.rs")).exists() {
            wanted.push(format!("{base}.rs"));
        }
        if src.join(module.as_str()).is_dir() {
            wanted.push(format!("{base}/"));
        }
        for entry in &entries {
            let sibling = entry
                .strip_prefix(module.as_str())
                .is_some_and(|rest| rest.starts_with('_'));
            if sibling && !entry.contains("tests") {
                let dir = src.join(entry).is_dir();
                wanted.push(format!(
                    "crates/purlis-core/src/{entry}{}",
                    if dir { "/" } else { "" }
                ));
            }
        }
        let unlisted = wanted.into_iter().filter(|w| !listed(w.clone())).count();
        r.add(Key::Unlisted, unlisted as u64);
    }
    // The workspace's other crates: what a listed source names of one (`purlis_skills::fence`)
    // is listed (the item's module file, or the crate's `lib.rs`, or a folder above it), or the
    // crate (`purlis_x`) or the item (`"purlis_x::m"`) is in `[outside]`. A listed source of
    // such a crate is read the same way, and its `crate::m` names an item of its own crate.
    let crates = sibling_crates(&root);
    let mut read: Vec<(String, String)> = sources
        .iter()
        .map(|(rel, text)| (format!("crates/purlis-core/src/{rel}"), text.clone()))
        .collect();
    let mut items: BTreeSet<(String, String)> = sources
        .iter()
        .flat_map(|(_, text)| crate_items_named(text, &crates))
        .collect();
    for (name, folder) in &crates {
        let prefix = format!("{folder}/src/");
        for (rel, text) in reader_sources(&root.join(&prefix), &prefix, &paths) {
            items.extend(crate_items_named(&text, &crates));
            items.extend(
                modules_named(&rel, &text)
                    .into_iter()
                    .map(|m| (name.clone(), m)),
            );
            read.push((format!("{prefix}{rel}"), text));
        }
    }
    let is_read = |path: &str| {
        paths
            .iter()
            .any(|p| p == path || (p.ends_with('/') && path.starts_with(p.as_str())))
    };
    let mut crate_keys = BTreeSet::new();
    for (name, item) in &items {
        r.bump(Key::Cases);
        let key = format!("{name}::{item}");
        crate_keys.insert(name.clone());
        crate_keys.insert(key.clone());
        if outside.contains(name) || outside.contains(&key) {
            continue;
        }
        let source = crate_item_source(&root, &format!("{}/src", crates[name]), item);
        r.add(Key::Unlisted, u64::from(!is_read(&source)));
    }
    // Every child module a read source declares out of line is read too, so a file nested under
    // a listed one cannot hide (`mod x;` in `fence.rs` would be `fence/x.rs`).
    let read_paths: BTreeSet<&str> = read.iter().map(|(path, _)| path.as_str()).collect();
    for (path, text) in &read {
        for child in child_modules(path, text) {
            r.bump(Key::Cases);
            let seen = child.iter().any(|c| read_paths.contains(c.as_str()));
            r.add(Key::Unlisted, u64::from(!seen));
        }
    }
    for module in &outside {
        r.bump(Key::Cases);
        let used = named.contains(module) || crate_keys.contains(module);
        r.add(Key::Missing, u64::from(!used));
    }
    // The reading of names, on texts of its own: `use crate::{…}` groups, a `super::` that
    // reaches the crate's top and one that does not, a test-only line that is not a module (read)
    // and a test module (not read).
    let readings: [(&str, &str, &[&str]); 3] = [
        (
            "a.rs",
            "use crate::a::B;\nuse crate::{\n    c, d::{self, E},\n};\n// crate::f\n\
             use super::s;\n#[cfg(test)]\nfn helper() { crate::h::x(); }\n\
             #[cfg(test)]\n#[allow(dead_code)]\nmod tests {\n    use crate::g;\n}\n",
            &["a", "c", "d", "h", "s"],
        ),
        (
            "a/b.rs",
            "use super::x;\nuse super::super::{y, z::Q};\nfn f() { crate::w::v(); }\n\
             #[cfg(test)]\nmod tests;\nuse crate::after;\n",
            &["after", "w", "y", "z"],
        ),
        ("a/mod.rs", "use super::m;\nuse self::n;\n", &["m"]),
    ];
    for (rel, text, want) in readings {
        let seen: Vec<String> = modules_named(rel, text).into_iter().collect();
        r.bump(Key::Cases);
        r.add(Key::Missed, u64::from(seen != want));
    }
    // A sibling crate's names: a path, a `use` group with `self`, a `::`-rooted path; not one
    // inside another path, in a comment, in a test module, or a longer word.
    let two: BTreeMap<String, String> = [
        ("purlis_skills", "crates/skills"),
        ("purlis_unicode", "crates/unicode"),
    ]
    .into_iter()
    .map(|(n, f)| (n.to_owned(), f.to_owned()))
    .collect();
    let seen: Vec<(String, String)> = crate_items_named(
        "use purlis_skills::fence::{lines, split_lines};\nuse purlis_unicode::{self, tables::X};\n\
         fn f() { ::purlis_unicode::default_ignorable('a'); a::purlis_skills::x(); }\n\
         // purlis_skills::commented\nfn g() { purlis_dark; purlis_skills_more::y(); }\n\
         #[cfg(test)]\nmod tests {\n    use purlis_skills::tested;\n}\n",
        &two,
    )
    .into_iter()
    .collect();
    let want: Vec<(String, String)> = [
        ("purlis_skills", "fence"),
        ("purlis_unicode", ""),
        ("purlis_unicode", "default_ignorable"),
        ("purlis_unicode", "tables"),
    ]
    .into_iter()
    .map(|(n, i)| (n.to_owned(), i.to_owned()))
    .collect();
    r.bump(Key::Cases);
    r.add(Key::Missed, u64::from(seen != want));
    // A child module's files: beside a crate root and a module's own file, by `#[path]`; not a
    // test module, under `#[cfg(test)]` or named for tests, nor an inline one.
    let children: [(&str, &str, &[&[&str]]); 2] = [
        (
            "crates/x/src/lib.rs",
            "pub mod a;\n#[cfg(test)]\nmod helpers;\nmod tests;\n#[path = \"c_impl.rs\"]\n\
             mod c;\nmod d {\n}\n",
            &[
                &["crates/x/src/a.rs", "crates/x/src/a/mod.rs"],
                &["crates/x/src/c_impl.rs"],
            ],
        ),
        (
            "crates/x/src/fence.rs",
            "pub(super) mod inner;\n",
            &[&[
                "crates/x/src/fence/inner.rs",
                "crates/x/src/fence/inner/mod.rs",
            ]],
        ),
    ];
    for (rel, text, want) in children {
        r.bump(Key::Cases);
        r.add(Key::Missed, u64::from(child_modules(rel, text) != want));
    }
    // A new source under a listed folder is read, and a test's is not.
    let dir = tempfile::tempdir().unwrap_or_else(|_| panic!("guard-oracle: a folder"));
    let made = std::fs::create_dir_all(dir.path().join("gate/inner")).is_ok()
        && std::fs::write(dir.path().join("gate/inner/added.rs"), "use crate::q;\n").is_ok()
        && std::fs::write(dir.path().join("gate/tests.rs"), "use crate::t;\n").is_ok();
    let read: Vec<String> = reader_sources(
        dir.path(),
        "crates/purlis-core/src/",
        &["crates/purlis-core/src/gate/".to_owned()],
    )
    .into_iter()
    .map(|(rel, _)| rel)
    .collect();
    r.bump(Key::Cases);
    r.add(
        Key::Missed,
        u64::from(!made || read != ["gate/inner/added.rs"]),
    );
    r.require(r.get(Key::Unlisted) == 0 && r.get(Key::Missing) == 0 && r.get(Key::Missed) == 0);
    r.finish(&[]);
}
