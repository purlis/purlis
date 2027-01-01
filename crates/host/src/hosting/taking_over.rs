// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A host's programs outlive it, and the next host takes them back** (#10269, ADR 0068 as
//! amended). As a program starts, and as what the host holds of it changes, the host has its
//! service manager keep the program's terminal, its confinement's listeners and what else the
//! next host needs ([`Left`], [`crate::keeping`]). The next host, as it takes over from one that
//! went without ending its programs, holds each again under the id it had, so a window that comes
//! back finds it as it finds any program.
//!
//! **Whole, or not at all.** A program is taken back only where it still runs, its terminal came
//! back, and, for a confined one, its proxy answers again on the ports it was started with. Where
//! any of it is missing the program is ended and settled as ended by its host's crash, as every
//! program was before: a sandboxed chat never runs with part of its confinement gone.
//!
//! **Its proxy carries none of this machine's ports until its window takes the chat back**, as
//! one whose last link ended carries none (#2407): no window is linked yet to withdraw one.

use std::os::fd::OwnedFd;
use std::sync::atomic::AtomicU64;

use super::*;
use crate::hearing::{HandedPrompt, RunsOn};
use crate::keeping::{Keep, Kept};
use purlis_terminal::session::StillRunning;

/// A program the last host started and a terminal it runs in, for [`Run::take_over`].
pub struct ToTakeOver {
    pub terminal: OwnedFd,
    pub program: StillRunning,
    /// Whether what it started outside its group ends with it.
    pub ends_strays: bool,
    /// What its terminal showed as the last host wrote it down: what draws it on a blank one.
    pub drawn: Vec<u8>,
}

/// How often what is written down of each program is looked at again, for what the host was not
/// told of as it changed: its screen, and the run a `/clear` began. A host that is killed loses
/// at most this much of either.
const KEPT_AGAIN_EVERY: Duration = Duration::from_secs(10);

/// Whether the service manager stopped this host only to start it again.
pub type Restarting = Box<dyn Fn() -> bool + Send + Sync>;

/// What has a host's programs kept past it.
pub(super) struct Keeping {
    keep: Arc<dyn Keep>,
    restarting: Restarting,
    /// What the last host had kept, until it is taken over.
    left: Mutex<Kept>,
    /// What is written down of each program now: one that is written again is kept under a new
    /// name first, so a host killed between the two leaves one whole.
    written: Mutex<HashMap<String, Written>>,
    /// Every name something is kept under now, the last host's among them.
    stored: Mutex<HashSet<String>>,
    next: AtomicU64,
}

/// What is written down of a program: the name it is kept under, and what it says.
struct Written {
    name: String,
    says: u64,
}

impl Keeping {
    /// Keeps `what` as `name`, with room left for `spare` more. **Refused here past what the
    /// service manager keeps**: it drops one more without a word.
    fn keep(&self, name: &str, what: OwnedFd, spare: usize) -> Result<(), String> {
        let mut stored = lock(&self.stored);
        if stored.len() + 1 + spare > self.keep.most() {
            return Err("its service manager keeps no more for this host".into());
        }
        self.keep.keep(name, what).map_err(|why| why.to_string())?;
        stored.insert(name.to_owned());
        Ok(())
    }

    fn let_go(&self, name: &str) {
        self.keep.let_go(name);
        lock(&self.stored).remove(name);
    }
}

fn says(whole: &[u8]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::hash::DefaultHasher::new();
    whole.hash(&mut hasher);
    hasher.finish()
}

/// What a host holds of a program that only its start knew.
// No `Debug`: it holds the chat's hook token, and its route's sentinel.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct Begun {
    pub(super) started: Started,
    /// Its hook token.
    pub(super) token: Option<String>,
    pub(super) branch_folder: Option<InItsBranchFolder>,
    /// What opens its forge route again ([`Beside::keeps_its_route`], #10465).
    pub(super) route: Option<serde_json::Value>,
}

/// [`crate::InABranchFolder`], as it is written down.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct InItsBranchFolder {
    pub(super) folder: PathBuf,
    pub(super) persona: Option<String>,
    pub(super) env: Vec<(String, String)>,
    pub(super) name: Option<String>,
    pub(super) email: Option<String>,
}

/// **Everything the next host needs to hold a program as this one does**, but its descriptors.
#[derive(serde::Serialize, serde::Deserialize)]
struct Left {
    begun: Begun,
    /// The run it is in, where that is no longer the one it began.
    run: Option<String>,
    kind: ProgramKind,
    cwd: Option<PathBuf>,
    named: bool,
    note: Option<session::ProgramNote>,
    logins: Vec<String>,
    opened_by: OpenedBy,
    profile: Option<String>,
    harness: Option<String>,
    prompt_key: Option<session::PromptKey>,
    armed_skills: Option<Vec<session::ArmedSkill>>,
    skills_not_there: Option<session::SkillsNotThere>,
    pools_held: Option<Vec<String>>,
    confinement: Option<LeftConfined>,
    /// What its project's channel holds of it for the next host's ([`Channel::to_keep`], #10464).
    composed: Option<serde_json::Value>,
    /// What its project's decider keeps of a stop of it ([`Channel::stop_to_keep`], #2226).
    #[serde(default)]
    stop: Option<serde_json::Value>,
    /// What its prompt is known to hold ([`Channel::prompt_to_keep`], #10601), said only as the host
    /// leaves its programs to the next one ([`Hosting::leaves`]). Absent, it is not known.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "or_not_known"
    )]
    prompt: Option<HandedPrompt>,
}

/// One written by another version that does not read back is not known, and costs the chat nothing
/// else.
fn or_not_known<'de, D: serde::Deserializer<'de>>(
    from: D,
) -> Result<Option<HandedPrompt>, D::Error> {
    let said = <serde_json::Value as serde::Deserialize>::deserialize(from)?;
    Ok(serde_json::from_value(said).ok())
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
struct LeftConfined {
    confine: session::Confine,
    planned: Planned,
    alone: Vec<u16>,
    window: Option<String>,
    unheld: Vec<u16>,
    at: Confined,
    now: session::ReachNow,
    /// What the person kept blocked ([`Confining::blocked`]).
    blocked: Vec<String>,
}

/// A program the last host left running, read back and found to run still.
pub(super) struct Ready {
    left: Left,
    /// What it had drawn.
    drawn: Vec<u8>,
    written: Written,
    process: u32,
    still: StillRunning,
    /// What its prompt was known to hold, once nothing kept says it any more.
    prompt: Option<HandedPrompt>,
    /// Whether what is kept may say it still, so it is to be written down again.
    prompt_may_be_kept: bool,
}

/// What a kept descriptor of `program` is named.
fn name(program: &str, what: &str) -> String {
    format!("{program}.{what}")
}

const TERMINAL: &str = "terminal";
const HTTP: &str = "http";
const SOCKS: &str = "socks";
const WRITTEN: &str = "state-";

impl Hosting {
    /// **`keep` keeps this host's programs past it, and `left` is what the last host had kept**
    /// (#10269). `restarting` says, as this host is told to stop, whether it is only to start
    /// again: then its programs are left running. Set once, as the binary builds its host.
    pub fn keeping_its_programs_with(
        self,
        keep: Arc<dyn Keep>,
        left: Kept,
        restarting: Restarting,
    ) -> Hosting {
        // Past every one the last host wrote down, so the newest is always the highest.
        let next = left
            .names()
            .iter()
            .filter_map(|name| name.rsplit_once(WRITTEN)?.1.parse::<u64>().ok())
            .max()
            .map_or(0, |last| last + 1);
        let stored = left.names().into_iter().collect();
        let _ = self.inner.keeping.set(Keeping {
            keep,
            restarting,
            left: Mutex::new(left),
            written: Mutex::default(),
            stored: Mutex::new(stored),
            next: AtomicU64::new(next),
        });
        self
    }

    /// **Whether this host, told to stop, leaves its programs to the next one**: each is then
    /// written down for the last time, with all its terminal keeps, and what is not kept, a
    /// browser among it, is ended as a stop ends it. Blocking.
    pub fn leaves_its_programs(&self) -> bool {
        let leaves = self
            .inner
            .keeping
            .get()
            .is_some_and(|keeping| (keeping.restarting)());
        if leaves {
            // Nothing starts from here on, as at a stop: it would be started and not kept.
            let programs: Vec<String> = {
                let mut state = self.state();
                state.ending_all = true;
                state.programs.keys().cloned().collect()
            };
            for program in programs {
                self.keep_now(&program, History::All);
            }
            let kept: HashSet<String> = self
                .inner
                .keeping
                .get()
                .map(|keeping| lock(&keeping.written).keys().cloned().collect())
                .unwrap_or_default();
            self.end_each(|program| !kept.contains(program));
            // Last, so as little as can be happens in a chat once its prompt is written down.
            let typed_by = Instant::now() + TYPED_WITHIN;
            for program in &kept {
                self.leaves(program, typed_by);
            }
            // Held for as long as this process still runs: letting go of a program ends it.
            std::mem::forget(self.clone());
        }
        leaves
    }

    /// **Writes `program` down with what its prompt is known to hold** (#10601): nothing more is
    /// typed into it here first, so no key comes after. What it holds is not known where what was
    /// typed is not in its terminal by `typed_by`. Where it cannot be written, what was written
    /// before stands, which says nothing of its prompt, and it takes keys again.
    fn leaves(&self, program: &str, typed_by: Instant) {
        let Some(keeping) = self.inner.keeping.get() else {
            return;
        };
        let Some(closed) = self.types_nothing_more_into(program) else {
            return;
        };
        let within = typed_by.saturating_duration_since(Instant::now());
        let prompt = if closed.running.has_typed_it_all(within) {
            Prompt::AsItIs
        } else {
            Prompt::NotKnown
        };
        match self.keep_with(keeping, program, History::All, prompt) {
            Ok(()) => closed.stays_closed(),
            Err(why) => crate::say(&format!(
                "what the prompt of program {program} holds is not known to the next session \
                 host: {why}"
            )),
        }
    }

    /// Has `program` take nothing more that is typed into it, once what is being typed is in.
    fn types_nothing_more_into(&self, program: &str) -> Option<Closed> {
        let (running, typing, follows) = {
            let state = self.state();
            let hosted = state.programs.get(program).filter(|hosted| !hosted.ended)?;
            let channel = (hosted.kind == ProgramKind::Harness)
                .then(|| state.projects.get(&hosted.at)?.channel.clone())
                .flatten();
            (
                Arc::clone(&hosted.running),
                Arc::clone(&hosted.typing),
                channel.map(|channel| (channel, hosted.number)),
            )
        };
        lock(&typing).closed = true;
        Some(Closed {
            running,
            typing,
            follows,
            stays: false,
        })
    }

    /// Whether anything keeps this host's programs past it.
    pub(super) fn keeps_programs(&self) -> bool {
        self.inner.keeping.get().is_some()
    }

    /// **Has `program` kept as it is now**: its descriptors the first time, and what is written
    /// down of it each time. One that cannot be kept ends with this host, and that is said.
    /// Blocking.
    pub(super) fn keep_as_it_is_now(&self, program: &str) {
        self.keep_now(program, History::None);
    }

    /// Looks again and again at what is written down of each program, for as long as the host
    /// serves ([`KEPT_AGAIN_EVERY`]). At once where nothing keeps them.
    pub(crate) async fn keep_what_changes(self) {
        while self.keeps_programs() {
            tokio::time::sleep(KEPT_AGAIN_EVERY).await;
            let hosting = self.clone();
            let _ = tokio::task::spawn_blocking(move || {
                let kept: Vec<String> = hosting
                    .inner
                    .keeping
                    .get()
                    .map(|keeping| lock(&keeping.written).keys().cloned().collect())
                    .unwrap_or_default();
                for program in kept {
                    hosting.keep_as_it_is_now(&program);
                }
            })
            .await;
        }
    }

    fn keep_now(&self, program: &str, history: History) {
        let Some(keeping) = self.inner.keeping.get() else {
            return;
        };
        if let Err(why) = self.keep_with(keeping, program, history, Prompt::NotKnown) {
            crate::say(&format!(
                "program {program} would not outlive a restart of this session host: {why}"
            ));
            self.keep_no_more(program);
        }
    }

    fn keep_with(
        &self,
        keeping: &Keeping,
        program: &str,
        history: History,
        prompt: Prompt,
    ) -> Result<(), String> {
        // One at a time, so what is written last is what is so now.
        let mut written = lock(&keeping.written);
        let Some((mut left, running, confining, channel)) = self.as_it_is_now(program) else {
            return Ok(());
        };
        // Room is left for one more: what is written down again is kept beside what it replaces.
        if !written.contains_key(program) {
            let terminal = running.to_keep().ok_or("its terminal cannot be kept")?;
            keeping.keep(&name(program, TERMINAL), terminal, 1)?;
            if let Some(confining) = &confining {
                let (http, socks) = confining.to_keep().ok_or("its proxy cannot be kept")?;
                for (what, one) in [(HTTP, http), (SOCKS, socks)] {
                    keeping.keep(&name(program, what), one, 1)?;
                }
            }
            // It may outlive this host from here on, and a sweep meanwhile is to leave its route.
            let started = &left.begun.started;
            if let (Some(route), Some(process)) = (&left.begun.route, started.process) {
                let compose = &self.inner.compose;
                compose.notes_who_uses_its_route(&started.project_path, route, process);
            }
        } else if confining.is_none() {
            // Its confinement ended before it did, and nothing is to answer where it stood.
            for what in [HTTP, SOCKS] {
                keeping.let_go(&name(program, what));
            }
        }
        left.composed = channel
            .as_ref()
            .filter(|_| !is_a_probe(left.kind))
            .and_then(|channel| channel.to_keep(left.begun.started.number));
        left.stop = channel
            .as_ref()
            .and_then(|channel| channel.stop_to_keep(left.begun.started.number));
        left.prompt = channel
            .as_ref()
            .filter(|_| prompt == Prompt::AsItIs && left.kind == ProgramKind::Harness)
            .and_then(|channel| {
                // Written down again without it, once this is: whatever is heard while this runs
                // waits for it.
                let (hosting, chat) = (self.clone(), program.to_owned());
                let heard = Box::new(move || hosting.keep_now(&chat, History::All));
                channel.prompt_to_keep(left.begun.started.number, heard)
            });
        left.run = channel
            .and_then(|channel| channel.run_of(left.begun.started.number))
            .or_else(|| left.begun.started.run.clone());
        // Its board is read outside the host's hold.
        if let (Some(left), Some(confining)) = (&mut left.confinement, &confining) {
            left.at = confining.confined();
            left.now = confining.now();
            // What the person allowed for one attempt is held in memory alone, and a host
            // started again forgets it (Q278): written down, it could be used twice.
            left.now.next.clear();
            left.blocked = confining.blocked();
        }
        let mut whole = whole(&left, &running.drawn(history == History::All))?;
        if whole.len() as u64 > crate::keeping::READ_AT_MOST {
            whole = self::whole(&left, &running.drawn(false))?;
        }
        let says = says(&whole);
        let before = written.get(program);
        if before.is_some_and(|before| before.says == says) {
            return Ok(());
        }
        let next = keeping.next.fetch_add(1, Ordering::Relaxed);
        let now = name(program, &format!("{WRITTEN}{next}"));
        let kept = keeping
            .keep
            .written(&whole)
            .map_err(|why| why.to_string())?;
        keeping.keep(&now, kept, usize::from(before.is_none()))?;
        if let Some(before) = written.insert(program.to_owned(), Written { name: now, says }) {
            keeping.let_go(&before.name);
        }
        // Said and not yet read, it could be lost with this host.
        if let Err(why) = keeping.keep.has_taken_it() {
            crate::say(&format!(
                "what program {program} is now was handed over, and not said to be kept: {why}"
            ));
        }
        Ok(())
    }

    /// `program` as the host holds it, where it still runs and is one that is kept.
    #[allow(clippy::type_complexity)]
    fn as_it_is_now(
        &self,
        program: &str,
    ) -> Option<(
        Left,
        Arc<dyn Running>,
        Option<Arc<dyn Confining>>,
        Option<Arc<dyn Channel>>,
    )> {
        let state = self.state();
        let hosted = state.programs.get(program).filter(|hosted| !hosted.ended)?;
        let begun = hosted.begun.clone()?;
        let held = state
            .confinements
            .iter()
            .find(|(_, held)| held.owner == Owner::Program(program.to_owned()));
        let confinement = held.map(|(id, held)| LeftConfined {
            confine: session::Confine {
                confinement: id.clone(),
                project: held.project.clone(),
                plan: held.plan.clone(),
                asks: held.asks,
                lifted: held.lifted.clone(),
            },
            planned: held.planned,
            alone: held.alone.clone(),
            window: held.window.clone(),
            unheld: held.unheld.clone(),
            at: held.confining.confined(),
            now: session::ReachNow::default(),
            blocked: Vec::new(),
        });
        let channel = state
            .projects
            .get(&hosted.at)
            .and_then(|held| held.channel.clone());
        let left = Left {
            begun,
            run: None,
            kind: hosted.kind,
            cwd: hosted.cwd.clone(),
            named: hosted.named,
            note: hosted.note.clone(),
            logins: lock(&hosted.logins).clone(),
            opened_by: hosted.opened_by.clone(),
            profile: hosted.profile.clone(),
            harness: hosted.harness.clone(),
            prompt_key: hosted.prompt_key.clone(),
            armed_skills: hosted.armed_skills.clone(),
            skills_not_there: hosted.skills_not_there.clone(),
            pools_held: hosted.pools_held.clone(),
            confinement,
            composed: None,
            stop: None,
            prompt: None,
        };
        Some((
            left,
            Arc::clone(&hosted.running),
            held.map(|(_, held)| Arc::clone(&held.confining)),
            channel,
        ))
    }

    /// `program` ended, or is not to outlive this host: nothing of it is kept.
    pub(super) fn keep_no_more(&self, program: &str) {
        let Some(keeping) = self.inner.keeping.get() else {
            return;
        };
        let written = lock(&keeping.written).remove(program);
        for what in [TERMINAL, HTTP, SOCKS] {
            keeping.let_go(&name(program, what));
        }
        if let Some(written) = written {
            keeping.let_go(&written.name);
        }
    }

    /// **Reads back each of `left` that runs still and was kept**, or says why not, and opens the
    /// hook channel of each one's project, told of them all first: a line one of them sends is
    /// heard from the moment anything listens.
    pub(super) fn ready_to_take_back(
        &self,
        left: &[Started],
    ) -> HashMap<String, Result<Ready, String>> {
        let mut ready: HashMap<String, Result<Ready, String>> = left
            .iter()
            .map(|one| (one.program.clone(), self.read_back(one)))
            .collect();
        for (program, ready) in &mut ready {
            if let Ok(ready) = ready {
                self.takes_its_prompt(program, ready);
            }
        }
        let mut places: HashMap<HeldAt, Vec<RunsOn<'_>>> = HashMap::new();
        for one in left {
            let Some(Ok(ready)) = ready.get(&one.program) else {
                continue;
            };
            if is_a_probe(ready.left.kind) {
                continue;
            }
            let at = HeldAt {
                project: one.project.clone(),
                path: one.project_path.clone(),
            };
            places.entry(at).or_default().push(RunsOn {
                started: one,
                run: ready.left.run.as_deref().or(one.run.as_deref()),
                token: ready.left.begun.token.as_deref(),
                folder: ready.left.cwd.as_deref(),
                process: ready.process,
                prompt: ready.prompt.as_ref(),
                prompt_key: ready.left.prompt_key.as_ref(),
            });
        }
        for (at, here) in places {
            self.inner.hear.left_running(&at.path, &here);
            self.held_for_no_window(&at);
        }
        ready
    }

    /// **What the prompt of `program` was known to hold is used once** (#10601): nothing kept says it
    /// any more before it is told to anyone. A host killed later then leaves the next one nothing
    /// that keys typed since would make untrue. Where that is not certain, it is not known.
    fn takes_its_prompt(&self, program: &str, ready: &mut Ready) {
        let (Some(prompt), Some(keeping)) = (ready.left.prompt.take(), self.inner.keeping.get())
        else {
            return;
        };
        match keep_without_its_prompt(keeping, program, ready) {
            Ok(()) => ready.prompt = Some(prompt),
            Err(why) => {
                ready.prompt_may_be_kept = true;
                crate::say(&format!(
                    "what the prompt of program {program} holds is not known: {why}"
                ));
            }
        }
    }

    /// What was last written down of `started`, which is **noted as not taken back** (#10514) until
    /// it is: a close of it here has only this to go by.
    fn what_was_kept_of(
        &self,
        keeping: &Keeping,
        started: &Started,
    ) -> Result<(Left, Vec<u8>, Written), String> {
        let program = started.program.as_str();
        let kept = newest(&*keeping.keep, &mut lock(&keeping.left), program)?;
        let left = &kept.0;
        if left.begun.started != *started {
            return Err("what was kept of it is another program's".into());
        }
        if let Some(folder) = left.cwd.clone().filter(|_| !is_a_probe(left.kind)) {
            let at = HeldAt {
                project: started.project.clone(),
                path: started.project_path.clone(),
            };
            self.state().not_taken_back.insert(
                program.to_owned(),
                NotTakenBack {
                    at,
                    number: started.number,
                    run: left.run.clone().or_else(|| started.run.clone()),
                    folder,
                },
            );
        }
        Ok(kept)
    }

    /// Notes where each of `left` worked, none of which is to be taken back, and lets go of what
    /// says so.
    pub(super) fn only_notes_where_they_worked(&self, left: &[Started]) {
        let Some(keeping) = self.inner.keeping.get() else {
            return;
        };
        for one in left {
            if let Ok((_, _, written)) = self.what_was_kept_of(keeping, one) {
                keeping.let_go(&written.name);
            }
        }
    }

    fn read_back(&self, started: &Started) -> Result<Ready, String> {
        let keeping = self
            .inner
            .keeping
            .get()
            .ok_or("nothing keeps this host's programs past it")?;
        // First, so where one that has ended worked is noted too.
        let kept = self.what_was_kept_of(keeping, started);
        // Held by its pidfd first, and only then known for the program that was started: its
        // number cannot pass to another process between the two.
        let gone = || "it has ended".to_owned();
        let process = started.still_running().ok_or_else(gone)?;
        let still = StillRunning::of(process).map_err(|_| gone())?;
        if started.still_running() != Some(process) {
            return Err(gone());
        }
        let (left, drawn, written) = kept?;
        Ok(Ready {
            left,
            drawn,
            written,
            process,
            still,
            prompt: None,
            prompt_may_be_kept: false,
        })
    }

    /// **Takes back `started`, which the last host left running**, or says why not, having let
    /// go of everything that was kept of it: the caller then ends it.
    pub(super) fn take_back_from_the_last_host(
        &self,
        started: &Started,
        ready: Result<Ready, String>,
    ) -> Result<(), String> {
        let keeping = self
            .inner
            .keeping
            .get()
            .ok_or("nothing keeps this host's programs past it")?;
        let program = started.program.as_str();
        let of_it = format!("{program}.");
        let names: Vec<String> = lock(&keeping.stored)
            .iter()
            .filter(|name| name.starts_with(&of_it))
            .cloned()
            .collect();
        let taken = ready.and_then(|ready| self.take_over_one(keeping, started, ready));
        if taken.is_err() {
            self.keep_no_more(program);
        }
        // What was written down before the last was let go of, a host killed in between left.
        let now = lock(&keeping.written)
            .get(program)
            .map(|written| written.name.clone());
        for name in names {
            drop(lock(&keeping.left).take(&name));
            if name[of_it.len()..].starts_with(WRITTEN) && Some(&name) != now.as_ref() {
                keeping.let_go(&name);
            }
        }
        taken
    }

    /// `started` was to be taken back and could not be, and is settled: its project's channel,
    /// told it runs, is told it does not. It ended and was not removed, so its turns stay.
    pub(super) fn is_not_taken_back(&self, started: &Started) {
        let at = HeldAt {
            project: started.project.clone(),
            path: started.project_path.clone(),
        };
        let channel = self
            .state()
            .projects
            .get(&at)
            .and_then(|held| held.channel.clone());
        if let Some(channel) = channel {
            channel.did_not_run_on(started.number);
        }
    }

    /// **Lets go of what was kept of a program no host record names**: one a host noted nowhere
    /// before it was killed. Its terminal then has no holder, which hangs it up.
    pub(super) fn let_go_of_what_nobody_took(&self) {
        let Some(keeping) = self.inner.keeping.get() else {
            return;
        };
        let mut left = lock(&keeping.left);
        for name in left.names() {
            drop(left.take(&name));
            keeping.let_go(&name);
        }
    }

    fn take_over_one(
        &self,
        keeping: &Keeping,
        started: &Started,
        ready: Ready,
    ) -> Result<(), String> {
        let program = started.program.as_str();
        let Ready {
            mut left,
            drawn,
            written,
            process,
            still,
            prompt: _,
            prompt_may_be_kept,
        } = ready;
        let taken = |what: &str| {
            lock(&keeping.left)
                .take(&name(program, what))
                .ok_or_else(|| format!("its {what} was not kept"))
        };
        let terminal = taken(TERMINAL)?;
        let confined = match left.confinement.take() {
            None => None,
            Some(mut confined) => {
                // First, so its proxy starts with where its forge connections go now.
                let route = self.route_again(started, &mut left, &mut confined.confine.plan);
                let (left, confining) = self.confined_again(
                    &started.project_path,
                    confined,
                    taken(HTTP)?,
                    taken(SOCKS)?,
                )?;
                let confining: Arc<dyn Confining> = match route {
                    None => confining,
                    Some(held) => Arc::new(HoldingToo {
                        confining,
                        _held: vec![held],
                    }),
                };
                Some((left, confining))
            }
        };
        let has_a_route = left.begun.route.is_some();
        let stands_as = confined
            .as_ref()
            .map(|(left, _)| left.confine.confinement.clone());
        // Everything it needs stands again: from here on it is this host's.
        let running = self.inner.run.take_over(ToTakeOver {
            terminal,
            program: still,
            ends_strays: started.ends_strays,
            drawn,
        })?;
        let at = HeldAt {
            project: started.project.clone(),
            path: started.project_path.clone(),
        };
        let channel = self
            .held_for_no_window(&at)
            .filter(|_| !is_a_probe(left.kind));
        if let (Some(channel), Some(made)) = (&channel, &left.begun.branch_folder) {
            let env: Vec<_> = made
                .env
                .iter()
                .map(|(name, value)| (name.into(), value.into()))
                .collect();
            channel.commits_in(&crate::InABranchFolder {
                number: started.number,
                folder: &made.folder,
                persona: made.persona.as_deref(),
                chat: Some(program),
                env: &env,
                name: made.name.as_deref(),
                email: made.email.as_deref(),
                sandboxed: !matches!(started.sandbox, None | Some(session::RunSandbox::Off)),
            });
        }
        let size = running.size().unwrap_or(Size {
            columns: 80,
            rows: 24,
        });
        let stopping: Arc<Mutex<Option<Stopped>>> = Arc::default();
        let end_kept = Arc::new(AtomicBool::new(false));
        self.note_open(program, left.kind, &at, left.cwd.as_deref());
        {
            let mut state = self.state();
            if let Some((confinement, confining)) = confined {
                let LeftConfined {
                    confine,
                    planned,
                    alone,
                    window,
                    unheld,
                    ..
                } = confinement;
                state.confinements.insert(
                    confine.confinement.clone(),
                    Confinement {
                        project: confine.project.clone(),
                        path: at.path.clone(),
                        owner: Owner::Program(program.to_owned()),
                        named_to: HashSet::new(),
                        confining,
                        plan: confine.plan,
                        asks: confine.asks,
                        lifted: confine.lifted,
                        planned,
                        alone,
                        window,
                        unheld,
                    },
                );
            }
            let dealt = state.dealt.entry(at.clone()).or_default();
            *dealt = (*dealt).max(started.number);
            state.not_taken_back.remove(program);
            state.programs.insert(
                program.to_owned(),
                Hosted {
                    taken_back: true,
                    kind: left.kind,
                    at: at.clone(),
                    number: started.number,
                    run: started.run.clone(),
                    resumes: None,
                    running: Arc::clone(&running),
                    typing: Arc::default(),
                    size,
                    process: Some(process),
                    cwd: left.cwd,
                    since: Instant::now(),
                    named: left.named,
                    ended: false,
                    exit: None,
                    stopping: Arc::clone(&stopping),
                    end_kept: Some(Arc::clone(&end_kept)),
                    sandbox: started.sandbox.clone().unwrap_or(session::RunSandbox::Off),
                    note: left.note,
                    logins: Arc::new(Mutex::new(left.logins)),
                    opened_by: left.opened_by,
                    profile: left.profile,
                    harness: left.harness,
                    // Its window is linked to no host as one starts, and only a window on this
                    // machine has such a program: none a service manager keeps has one.
                    ends_with_its_window: false,
                    prompt_key: left.prompt_key,
                    armed_skills: left.armed_skills,
                    skills_not_there: left.skills_not_there,
                    pools_held: left.pools_held,
                    start_policy: started.policy.clone(),
                    begun: Some(left.begun),
                },
            );
        }
        // Only with its confinement standing again, which is what its asks are held to (#10464).
        if let (Some(channel), Some(composed), Some(confinement)) =
            (&channel, &left.composed, &stands_as)
        {
            let live = self.reach_of(confinement, program);
            channel.takes_back(started.number, composed, Some(live));
        }
        if let (Some(channel), Some(stop)) = (&channel, &left.stop) {
            channel.takes_a_stop_over(started.number, stop);
        }
        lock(&keeping.written).insert(program.to_owned(), written);
        if has_a_route || prompt_may_be_kept {
            // At once: killed before it is looked at again, this host would leave the next one the
            // route as the last host had it (#10603), or what its prompt held before the keys typed
            // since (#10601). One that cannot be written again is kept no more.
            self.keep_as_it_is_now(program);
        }
        if let Some(host_record) = &self.inner.host_record {
            host_record.started(started.clone());
        }
        self.its_chat_goes_on(&at, program, started.run.as_deref(), process);
        self.settle_its_end(
            &running,
            Ending {
                program: program.to_owned(),
                run: started.run.clone(),
                at,
                number: started.number,
                process: Some(process),
                a_probe: is_a_probe(left.kind),
                channel,
                stopping,
                end_kept,
            },
        );
        // It drew before this host watched, so it is asked to draw again.
        running.draw_again();
        Ok(())
    }

    /// **`started`'s forge route, opened again** (#10465): its door goes in `plan`, and what is
    /// answered is held with its confinement. One that does not open stays closed: `plan` still
    /// names the door the last host had, which answers nothing its proxy takes, and its forge
    /// hosts are still never tunneled to. **What the next host opens it by is this one's**
    /// (#10603), so it never has more than it had just before.
    fn route_again(
        &self,
        started: &Started,
        left: &mut Left,
        plan: &mut session::ConfinePlan,
    ) -> Option<HeldForIt> {
        let forge = plan.forge.as_mut()?;
        let not_open = |why: &str| {
            crate::say(&format!(
                "the forge route of chat {} of {} stays closed until it is started again: {why}",
                started.number,
                started.project_path.display()
            ));
        };
        let (Some(kept), Some(run)) = (&left.begun.route, &started.run) else {
            not_open("the last host kept nothing to open it by");
            return None;
        };
        // Only the window that started it over a link names itself again as it comes back.
        let opens = match &left.opened_by {
            OpenedBy::Relayed(Some(window)) => {
                tokio::runtime::Handle::try_current().ok().map(|runtime| {
                    let links = self.links_to_window(Some(window.clone()), None);
                    forge_opens(links, run.clone(), runtime)
                })
            }
            _ => None,
        };
        let RouteOpenedAgain {
            held,
            opened,
            kept: now,
        } = self.inner.compose.opens_its_route_again(RouteAgain {
            project: &started.project,
            project_path: &started.project_path,
            chat: &started.program,
            run,
            opens,
            kept,
        });
        match opened {
            Ok(RouteDoor { door, handoff }) => {
                forge.door = door.ip();
                forge.port = door.port();
                forge.handoff = handoff;
            }
            Err(why) => not_open(&why),
        }
        if now.is_some() {
            left.begun.route = now;
        }
        held
    }

    /// `left`'s confinement, standing again on the listeners it had, with every host allowed
    /// since it began allowed. **It carries no port of this machine's**: one the window had not
    /// withdrawn is withdrawn for want of a window, and given back as its window takes the chat
    /// back, as every such port is (#2625).
    fn confined_again(
        &self,
        project_path: &Path,
        mut left: LeftConfined,
        http: OwnedFd,
        socks: OwnedFd,
    ) -> Result<(LeftConfined, Arc<dyn Confining>), String> {
        // In the plan its proxy starts from, so not one connection is carried before.
        for port in &left.confine.plan.given {
            if !left.confine.plan.withdrawn.contains(port) {
                left.confine.plan.withdrawn.push(*port);
                left.unheld.push(*port);
            }
        }
        let (tell, askable) = self.heard_as(&left.confine.confinement);
        let confining = self.inner.confine.confine(
            &ToConfine {
                project_path,
                confine: &left.confine,
                planned: left.planned,
                alone: &left.alone,
                again: Some(crate::confining::Again {
                    http,
                    socks,
                    at: &left.at,
                    blocked: &left.blocked,
                }),
            },
            tell,
            askable,
        )?;
        for port in &left.confine.plan.withdrawn {
            confining.change(&session::ReachChange::WithdrawPort { port: *port })?;
        }
        // One it does not take is asked about again, as any host not allowed is. After what is
        // kept blocked, which stands already: an Allow ends only a block it covers whole, and one
        // that did was the later answer.
        for allowed in &left.now.allowed_live {
            let _ = confining.change(&session::ReachChange::Allow {
                host: allowed.host.clone(),
                layer: allowed.layer,
            });
        }
        Ok((left, Arc::from(confining)))
    }

    /// The hook channel of the project at `at`, held here for its programs with no window yet.
    fn held_for_no_window(&self, at: &HeldAt) -> Option<Arc<dyn Channel>> {
        let mut state = self.state();
        if !state.projects.contains_key(at) {
            let channel = self.opened_channel(at).unwrap_or(None);
            let links_came = state.a_hold();
            state.projects.insert(
                at.clone(),
                Held {
                    links: HashMap::new(),
                    links_came,
                    home: false,
                    channel,
                },
            );
            state.unheld_since.insert(at.clone(), Instant::now());
        }
        state.projects.get(at).and_then(|held| held.channel.clone())
    }
}

/// How much of what its terminal keeps above the screen is written down of a program.
#[derive(Clone, Copy, PartialEq, Eq)]
enum History {
    None,
    All,
}

/// How long a host that leaves its programs waits, for all of them together, until what was typed
/// into them is in their terminals. One that reads none of it does not hold up the stop.
const TYPED_WITHIN: Duration = Duration::from_secs(1);

/// Whether what a program's prompt holds is written down of it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Prompt {
    /// Not said, so not known: whatever is typed next would make it untrue.
    NotKnown,
    /// As its channel knows it. Only once nothing more is typed into it here.
    AsItIs,
}

/// A program that takes nothing more typed into it here. **It takes keys again as this is dropped**,
/// and what its prompt holds is not known from there, unless it [stays closed](Self::stays_closed).
struct Closed {
    running: Arc<dyn Running>,
    typing: Arc<Mutex<Typing>>,
    /// Its channel and its number there, for a harness's chat.
    follows: Option<(Arc<dyn Channel>, u32)>,
    stays: bool,
}

impl Closed {
    /// The next host has it.
    fn stays_closed(mut self) {
        self.stays = true;
    }
}

impl Drop for Closed {
    fn drop(&mut self) {
        if self.stays {
            return;
        }
        let mut typing = lock(&self.typing);
        if let Some((channel, number)) = &self.follows {
            channel.not_typed(*number);
        }
        typing.closed = false;
    }
}

/// Has what `ready` is written down as say nothing of `program`'s prompt, and returns once the
/// service manager has let go of what did.
fn keep_without_its_prompt(
    keeping: &Keeping,
    program: &str,
    ready: &mut Ready,
) -> Result<(), String> {
    let whole = whole(&ready.left, &ready.drawn)?;
    let next = keeping.next.fetch_add(1, Ordering::Relaxed);
    let now = Written {
        name: name(program, &format!("{WRITTEN}{next}")),
        says: says(&whole),
    };
    let kept = keeping
        .keep
        .written(&whole)
        .map_err(|why| why.to_string())?;
    keeping.keep(&now.name, kept, 0)?;
    keeping.let_go(&std::mem::replace(&mut ready.written, now).name);
    keeping.keep.has_taken_it().map_err(|why| why.to_string())
}

/// `left` and what the program had drawn, as they are written down: how long the first is, the
/// first, and the second.
fn whole(left: &Left, drawn: &[u8]) -> Result<Vec<u8>, String> {
    let left = serde_json::to_vec(left).map_err(|why| why.to_string())?;
    let mut whole = (left.len() as u64).to_le_bytes().to_vec();
    whole.extend_from_slice(&left);
    whole.extend_from_slice(drawn);
    Ok(whole)
}

/// What [`whole`] wrote.
fn read(whole: &[u8]) -> Result<(Left, Vec<u8>), String> {
    let cut = "what was written down of it is cut short";
    let (long, rest) = whole.split_first_chunk::<8>().ok_or(cut)?;
    let long = usize::try_from(u64::from_le_bytes(*long)).map_err(|_| cut)?;
    let (left, drawn) = rest.split_at_checked(long).ok_or(cut)?;
    // Never serde's own words: they quote what they could not read, which may be the chat's hook
    // token or its route's sentinel (#10603).
    let left = serde_json::from_slice(left)
        .map_err(|_| "what was written down of it does not read back whole")?;
    Ok((left, drawn.to_vec()))
}

/// What was last written down of `program`, and what it had drawn.
fn newest(
    keep: &dyn Keep,
    kept: &mut Kept,
    program: &str,
) -> Result<(Left, Vec<u8>, Written), String> {
    let mut all: Vec<(u64, String)> = kept
        .names()
        .into_iter()
        .filter_map(|name| {
            let count = name
                .strip_prefix(program)?
                .strip_prefix('.')?
                .strip_prefix(WRITTEN)?
                .parse()
                .ok()?;
            Some((count, name))
        })
        .collect();
    all.sort();
    let (_, name) = all.pop().ok_or("nothing written down of it was kept")?;
    let written = kept.take(&name).ok_or("it was not kept")?;
    let whole = keep.read_back(written).map_err(|why| why.to_string())?;
    let (left, drawn) = read(&whole)?;
    let says = says(&whole);
    Ok((left, drawn, Written { name, says }))
}

fn lock<T: ?Sized>(one: &Mutex<T>) -> MutexGuard<'_, T> {
    one.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(test)]
mod tests;
