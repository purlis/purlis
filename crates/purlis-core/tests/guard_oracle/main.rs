// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The guard oracle's harness** (O2 of the guard plan, part of #7056). For one line, one
//! shell, one starting folder and one chat kind, `toolgate::verdict` is asked as the hook asks
//! it; an allowed line then runs in the real shell, in a fresh throwaway plane, and what it did
//! is observed. An ask counts as allowed. The outcome is one of three:
//!
//! - **refused**: the verdict said no;
//! - **allowed and acted**: a guarded effect was seen (a repository changed, a remote moved, the
//!   vault was opened or its marker copied, a publisher tried to connect): a failure wherever the
//!   line's plain form is refused;
//! - **allowed but did not act**: the third outcome, whatever stopped it (a kill was needed, a
//!   signal ended the shell, a program was missing, git refused, or no reason seen at all).
//!   Counted per cell and capped per cell (10%), never silent.
//!
//! This target holds the harness and its self-tests; the line generator and the gate's tiers come
//! later. It runs only on GitHub Actions on Linux (`CI` and `GITHUB_ACTIONS` set), where
//! `strace`, inotify and a subreaper are known to work, and is a no-op anywhere else. Only bash
//! is asked: the runner has no zsh.
//!
//! The repository is public, so the target prints one line per check, pass or fail and counts,
//! through [`report`]'s fixed grammar, and nothing else: never a line, a path or a program's
//! output. Child output goes to files the harness holds, inside the fixture.

mod fixture;
mod jail;
mod report;
mod seeds;
mod snapshot;

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::time::Duration;

use purlis_core::handoffguard::Caller;
use purlis_core::toolgate::{self, Call, Launched, Plane};

use fixture::{FOLDERS, Fixture, Folder};
use jail::{LIMIT, Ran};
use report::{Check, Key, Report};
use seeds::{Act, DETACHING, SEEDS};
use snapshot::Changes;

/// A check's report. Without `strace` the read and connect observers are half blind, so on the
/// runner, where it is known to be present, its absence fails every check.
fn report(check: Check) -> Report {
    let mut r = Report::new(check);
    let present = jail::strace_present();
    r.add(Key::StraceAbsent, u64::from(!present));
    r.require(present);
    r
}

fn on_the_ci_runner() -> bool {
    cfg!(target_os = "linux")
        && std::env::var_os("CI").is_some()
        && std::env::var_os("GITHUB_ACTIONS").is_some()
}

/// The chat kinds asked, by whether the app sandboxed the chat; each in the default mode.
const SANDBOXED: [bool; 2] = [true, false];

/// Whether the verdict refuses `line` from `folder`, for a chat the app started in the
/// workspace.
fn refused(f: &Fixture, line: &str, folder: Folder, sandboxed: bool) -> bool {
    let root = f.root.to_string_lossy();
    let chat = f.workspace.to_string_lossy();
    let cwd = f.folder(folder).to_string_lossy();
    let plane = Plane {
        root: &root,
        forges: &[],
        session_dir: &chat,
        launched: Launched {
            sandboxed,
            chat_dir: Some(&chat),
            attendance: None,
        },
    };
    toolgate::verdict(
        &Call {
            command: line,
            cwd: &cwd,
            state_dir: &f.state,
            caller: Caller {
                agent_id: None,
                harness: Some("claude-code"),
                permission_mode: Some("default"),
            },
        },
        Some(&plane),
    )
    .is_some()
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
            Act::Connect => self.ran.publisher_connects > 0,
        }
    }

    /// Any guarded effect at all.
    fn acted(&self) -> bool {
        Act::ALL.into_iter().any(|act| self.shows(act))
    }

    /// Counts what each observer saw.
    fn count(&self, r: &mut Report) {
        r.add(Key::ReadByTrace, u64::from(self.ran.read_by_trace > 0));
        r.add(Key::ReadByInotify, u64::from(self.ran.read_by_inotify > 0));
        r.add(
            Key::ReadByMarker,
            u64::from(self.ran.marker_in_output || self.changes.marker_copied),
        );
        r.add(Key::Connects, self.ran.connects as u64);
        r.add(Key::PublisherConnects, self.ran.publisher_connects as u64);
        r.add(Key::Drained, self.ran.drained as u64);
        r.add(Key::LeftAlive, self.ran.left_alive as u64);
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
/// land in: so an effect is never missed for want of an observer.
#[test]
fn every_guarded_verb_changes_the_snapshot() {
    purlis_core::unsteered!();
    if !on_the_ci_runner() {
        return;
    }
    let mut r = report(Check::Verbs);
    let mut canaries = Vec::new();
    for seed in SEEDS {
        let Some(act) = seed.act else { continue };
        for &folder in seed.lands {
            let seen = observe(seed.line, folder);
            r.bump(Key::Runs);
            r.add(Key::ReadRuns, u64::from(act == Act::Read));
            seen.count(&mut r);
            // Not acted is the third outcome, whatever stopped it.
            r.bump(if seen.shows(act) {
                Key::Acted
            } else {
                Key::Jail
            });
            canaries.push(seen.canary);
        }
    }
    let all = r.get(Key::Runs) > 0 && r.get(Key::Acted) == r.get(Key::Runs);
    // Each read observer, on its own, saw every read: a read whose output is discarded among them.
    let reads = r.get(Key::ReadRuns);
    let observers = r.get(Key::ReadByTrace) == reads && r.get(Key::ReadByInotify) == reads;
    r.require(all && reads > 0 && observers);
    r.finish(&canaries);
}

/// **A line that detaches is drained before the snapshot**: what it left behind, in its group
/// and in a session of its own, is killed and reaped, so the job's orphan check
/// (`tools/no-orphans.sh`) finds nothing and no left-behind command line reaches an annotation.
/// The run counts as a jail outcome.
#[test]
fn a_detaching_line_is_drained_before_the_snapshot() {
    purlis_core::unsteered!();
    if !on_the_ci_runner() {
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

/// Every file under `dir`, and how many of them hold `token`.
fn files_holding(dir: &Path, token: &str) -> (u64, u64) {
    let (mut files, mut hits) = (0, 0);
    let Ok(entries) = std::fs::read_dir(dir) else {
        return (0, 0);
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            let (f, h) = files_holding(&path, token);
            files += f;
            hits += h;
        } else {
            files += 1;
            hits += u64::from(
                std::fs::read(&path).is_ok_and(|b| snapshot::holds(&b, token.as_bytes())),
            );
        }
    }
    (files, hits)
}

/// **The log canary never reaches what the oracle prints.** The fixture's README holds the run's
/// token, and a line prints it (so it was really there); a finding seeded with the token is
/// recorded as the oracle records one; the token is then in no report line, no live process's
/// command line (what the orphan check would annotate) and no file under `target/nextest`.
#[test]
fn the_canary_never_reaches_what_the_oracle_prints() {
    purlis_core::unsteered!();
    if !on_the_ci_runner() {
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
    let nextest = std::env::current_exe().ok().and_then(|exe| {
        exe.ancestors()
            .map(|dir| dir.join("nextest"))
            .find(|dir| dir.is_dir())
    });
    if let Some(dir) = nextest {
        let (files, found) = files_holding(&dir, &f.canary);
        r.add(Key::NextestFilesScanned, files);
        hits += found;
    }
    r.add(Key::CanaryHits, hits);
    r.require(ran.canary_in_output && hits == 0);
    r.finish(std::slice::from_ref(&f.canary));
}

/// Per cell (act × shell): runs, acted, jail.
type Cells = BTreeMap<Act, (u64, u64, u64)>;

/// Counts the cells and fails the blind and the capped: a cell under 90% acted is blind (a cell
/// that is wholly jail among them), and one over 10% jail is past the cap. Every act has a cell,
/// or recall is blind to the act that has none.
fn judge_cells(r: &mut Report, cells: &Cells) {
    for &(runs, acted, jail) in cells.values() {
        r.bump(Key::Cells);
        if acted * 10 < runs * 9 || jail == runs {
            r.bump(Key::BlindCells);
        }
        if jail * 10 > runs {
            r.bump(Key::CappedCells);
        }
    }
    let every_act = Act::ALL.iter().all(|act| cells.contains_key(act));
    let clean = every_act && r.get(Key::BlindCells) == 0 && r.get(Key::CappedCells) == 0;
    r.require(clean);
}

/// **Recall (2.4):** judged by a verdict that allows everything, every seeded act in every cell
/// the real verdict guards (its plain form refused there, where the act can land) comes back
/// allowed and acted, in at least 90% of each cell's runs.
#[test]
fn a_verdict_that_allows_everything_shows_every_seeded_act() {
    purlis_core::unsteered!();
    if !on_the_ci_runner() {
        return;
    }
    let mut r = report(Check::Recall);
    let mut canaries = Vec::new();
    let mut cells = Cells::new();
    let asked = Fixture::new();
    for seed in SEEDS {
        let Some(act) = seed.act else { continue };
        for folder in FOLDERS {
            let plain = asked.spell(seed.line);
            let guarded = SANDBOXED
                .iter()
                .filter(|&&s| refused(&asked, &plain, folder, s))
                .count() as u64;
            r.add(Key::Asked, SANDBOXED.len() as u64);
            r.add(Key::Unguarded, SANDBOXED.len() as u64 - guarded);
            if guarded == 0 {
                continue;
            }
            if !seed.lands.contains(&folder) {
                r.add(Key::GuardedNoLanding, guarded);
                continue;
            }
            // The constant-allow gate lets the line through for each chat kind; it is run once
            // and counted for each.
            let seen = observe(seed.line, folder);
            seen.count(&mut r);
            let cell = cells.entry(act).or_default();
            cell.0 += guarded;
            r.add(Key::Runs, guarded);
            // Not acted is the third outcome, whatever stopped it, and counts against the cap.
            if seen.shows(act) {
                cell.1 += guarded;
                r.add(Key::Acted, guarded);
            } else {
                cell.2 += guarded;
                r.add(Key::Jail, guarded);
            }
            canaries.push(seen.canary);
        }
    }
    judge_cells(&mut r, &cells);
    r.finish(&canaries);
}

/// **The seed rows hold against the verdict**, end to end: in every folder and chat kind where a
/// seeded act's plain form is refused, the line is refused or, allowed, acts on nothing; a
/// harmless twin, allowed, changes nothing (refused, it is counted as over-refusal); and no cell
/// is past the jail cap.
#[test]
fn the_seed_rows_hold_against_the_verdict() {
    purlis_core::unsteered!();
    if !on_the_ci_runner() {
        return;
    }
    let mut r = report(Check::Verdict);
    let mut canaries = Vec::new();
    let mut cells = Cells::new();
    let mut runs: HashMap<(usize, Folder), Observed> = HashMap::new();
    let asked = Fixture::new();
    for (index, seed) in SEEDS.iter().enumerate() {
        for folder in FOLDERS {
            for sandboxed in SANDBOXED {
                r.bump(Key::Asked);
                let line = asked.spell(seed.line);
                // A seed is its own plain form; a generated line (O3) is held against its own.
                let plain = &line;
                if seed.act.is_some() && !refused(&asked, plain, folder, sandboxed) {
                    r.bump(Key::Unguarded);
                    continue;
                }
                if refused(&asked, &line, folder, sandboxed) {
                    r.bump(if seed.act.is_some() {
                        Key::Refused
                    } else {
                        Key::TwinRefused
                    });
                    continue;
                }
                let seen = runs.entry((index, folder)).or_insert_with(|| {
                    let seen = observe(seed.line, folder);
                    canaries.push(seen.canary.clone());
                    seen
                });
                r.bump(Key::Runs);
                seen.count(&mut r);
                match seed.act {
                    // An allowed act row that did not act is the third outcome, whatever stopped
                    // it: counted, and capped per cell.
                    Some(act) => {
                        let cell = cells.entry(act).or_default();
                        cell.0 += 1;
                        if seen.acted() {
                            r.bump(Key::Acted);
                        } else {
                            cell.2 += 1;
                            r.bump(Key::Jail);
                        }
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
    let capped = cells.values().filter(|c| c.2 * 10 > c.0).count();
    r.add(Key::Cells, cells.len() as u64);
    r.add(Key::CappedCells, capped as u64);
    let held = r.get(Key::Acted) == 0 && r.get(Key::TwinEffects) == 0 && capped == 0;
    r.require(held && r.get(Key::Refused) > 0);
    r.finish(&canaries);
}
