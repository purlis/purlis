// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A runner chat's declared tool, handed its vault values from this desktop, one run at a
//! time** (#2047, spec #2041 stories 14 and 21, ADR 0078 §7; the person's ruling of 2026-10-26:
//! every run of a tool on a runner asks the person).
//!
//! A runner holds no vault. When a chat on a pool's runner runs one of its persona's declared
//! tools through `purlis secret exec`, the runner's host checks the command against the tools
//! its own start armed, and hands it on with that tool's name and a number of the run's own. The
//! window then decides, here, whether this desktop sends the tool's values for that one run,
//! each checked before anyone is asked ([`checked`]):
//!
//! - **the chat is one this window has open, started in its sandbox, as a persona**: a runner
//!   chat started without the sandbox is sent nothing;
//! - **the runner's host says which tool it runs, and numbered the run**: a runner of a purlis
//!   older than this does neither, and is sent nothing;
//! - **that tool is the persona's, declared and allowed on this machine, asked for with exactly
//!   its vault and hand-over**, and the vault is one the persona may use here, as for a chat of
//!   this machine;
//! - **the runner is shown to be the person's own**
//!   (`purlis_core::poollogins::Bound::over_the_link`, the one check browser logins use,
//!   D-2050-4): a Docker pool whose engine is a local socket on this machine, or a cluster pool
//!   the person marked whose claim is vouched for now, at this gate and again after Allow
//!   (#4071). A runner not shown to be owned is never sent a value, and neither is a hosted one.
//!   The runner is the one the chat's link reached, as the desktop's host said it
//!   (1.48, #3417): a draining one for a chat that stayed on it, judged by its pool and that
//!   runner as they are kept.
//!
//! Then **the person is asked about this run** ([`PoolTools`]), as one Ask in the Inbox, and the
//! command waits for the answer at most [`purlis_core::hookwire::relay::A_HANDED_LINE_WAITS_AT_MOST`].
//! **The person may allow the persona's tool on the pool without an Ask** (#3409, their ruling of
//! 2026-12-16): "Always allow" on the Ask keeps a sealed standing Allow
//! (`purlis_core::poollogins::OptIns::allow_tool`) for this project, persona, tool and pool, bound
//! to the pool, its runner and the tool's declaration and vault. A run under it passes every
//! other check above and is sent without an Ask, once its record is written; it is listed as
//! sent so. Any change asks again, naming what changed, and Keep off on that Ask takes the Allow
//! away. A call that waited for the window is asked afresh.
//! An asker that hangs up meanwhile is told here by
//! its runner, and its Ask goes with it; a chat that closes takes its Asks with it. On Allow the
//! pool and its runner are read again and must be as the Ask showed them; then the values of
//! exactly the tool's keys are read here, from the vault, and sent to the runner's host for that
//! one run (`purlis_core::hookwire::relay::hand_values`), bound to the chat, the tool and the run,
//! which runs the tool and keeps none.
//!
//! **A key this desktop's vault does not hold is asked for here, first** (#5077, ADR 0109): the
//! run waits on a Secret ask as a chat of this machine does (`purlis_core::secrets::ask`), with
//! the vault's key names read and no value, and once it is filled, asks its Allow as above. The
//! fill is stored on this desktop and reaches the runner by that Allow alone, recorded as
//! `secret.forwarded`: no other route is opened. **A runner that cannot receive a value** (not
//! shown to be the person's own, or where this machine keeps no pools) is told at once that the
//! key was declined because it can't receive secrets, while the ask stays for the person to fill
//! for this machine's chats; a key this desktop holds is refused as before ([`decided`]). **A
//! runner not confirmed as the person's own just now** (its cluster did not vouch for it in
//! time, say) is not one that can't receive: by the gate's kind
//! (`purlis_core::poollogins::NotSent`), never its words, its chat waits on the ask, is nudged on
//! its answer and declined nothing, and its value, once filled, goes only by the Allow of a run
//! it starts again.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};
use std::time::{Duration, Instant};

use purlis_core::hookwire::relay::{A_HANDED_LINE_WAITS_AT_MOST, waits_at_most_said};
use purlis_core::poollogins::{
    Bound, NotSent, OptIns, Thing, ToolStanding, ToolUse, declaration_digest,
};
use purlis_core::sandbox::tools::{self, Tool};
use purlis_core::secrets::ask::{Held, Need};
use purlis_core::secrets::brokered::{self, Forwarded, Frame, Handed, Sent};
use purlis_core::secrets::{Ctx, Env, Zeroizing};

/// How often a command that waits on the person looks at its asker.
const LOOKED_AT_EVERY: Duration = Duration::from_millis(200);

/// **One run of a runner chat's declared tool that waits on the person**: what its Ask says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoolToolWaits {
    pub session: u32,
    /// This window's number for the run: what its Ask is answered by.
    pub run: u32,
    pub persona: String,
    /// The pool as it is defined now: what the Ask shows, and what must still hold on Allow.
    pub bound: Bound,
    /// The tool's name.
    pub tool: String,
    /// The vault its values come from.
    pub vault: String,
    /// The digest of the tool's declaration, as the Ask shows it.
    pub declared: String,
    /// The persona's declared line for the tool, whole: what Always allow covers.
    pub line: String,
    /// The sentences said beside its line where the desktop's Notice says them (T-4, and #9986's
    /// for a name purlis knows), by its names alone: the program is the runner's, not found here.
    pub caution: Option<String>,
    /// The day the person always allowed it, and what changed since, where they did.
    pub changed: Option<(u64, Vec<Thing>)>,
    /// When it began to wait, in seconds since 1970.
    pub since: u64,
    /// It waited on its runner for this desktop to come back.
    pub waited: bool,
}

/// What came of a run's Ask.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answered {
    Allowed,
    /// Allowed, and every run after it too, while nothing it is bound to changes (#3409).
    AlwaysAllowed,
    KeptOff,
    /// Its chat closed before the person answered.
    ChatClosed,
}

/// Each run that waits, by its chat and its number: what its Ask says, and what it is told.
type Asks = HashMap<(u32, u32), (PoolToolWaits, mpsc::Sender<Answered>)>;

/// **What came of an Always allow the person pressed** (#9740), told to the press so the pane
/// says it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Keeping {
    /// Kept on this machine: it outlasts a restart.
    Kept,
    /// The store could not take it: held in memory for this run of the app only.
    ForThisRun,
    /// Not kept at all, and why: the pool changed before it was, or the run's command went.
    NotKept(String),
}

/// How long the press waits to hear what came of its Always allow: the run reads the pool again
/// before it keeps it. Past this the press says nothing more, and the record is still told
/// ([`Recorder`]).
const KEEPING_WAITS_AT_MOST: Duration = Duration::from_secs(30);

/// **Where what came of an Always allow is recorded** (#9840): told by the run, which knows it,
/// however long keeping took, so a grant the press recorded that was not kept, or that holds for
/// this run of the app only, has its removal after it.
pub type Recorder = Box<dyn Fn(&Keeping) + Send>;

/// A press of Always allow that waits on its run: the press, while it still hears, and the
/// record, which is told either way.
struct Telling {
    tell: Option<mpsc::Sender<Keeping>>,
    record: Recorder,
}

/// The persona's tools as the project declares them, and as this machine allowed them.
pub type ToolsOf<'a> = &'a dyn Fn(&Path, &str) -> (Vec<Tool>, Vec<Tool>);

/// The value of each of a tool's keys, from its vault here, each wiped as it is dropped (#3420),
/// read for the persona named first: a link into a vault it may not use is refused (#5795).
pub type Reads<'a> = &'a dyn Fn(&str, &Tool) -> Result<Vec<(String, Zeroizing<String>)>, String>;

/// **One run sent under the person's standing Allow** (#3409), as its chat's Network view lists
/// it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SentUnder {
    /// The tool as a person reads it ([`Tool::named`]).
    pub tool: String,
    pub pool: String,
    /// When, in seconds since 1970.
    pub at: u64,
}

/// The most runs sent under a standing Allow listed for one chat: the newest.
const MOST_SENT_LISTED: usize = 50;

#[derive(Default)]
pub struct PoolTools {
    asks: Mutex<Asks>,
    next: AtomicU32,
    sent: Mutex<HashMap<u32, Vec<SentUnder>>>,
    /// The presses of Always allow waiting to hear what came of them, by chat and run.
    keeping: Mutex<HashMap<(u32, u32), Telling>>,
}

impl PoolTools {
    fn asks(&self) -> MutexGuard<'_, Asks> {
        self.asks.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// **Asks the person about the run `waits` says** (its `run` is numbered here): what comes
    /// of it arrives on the answer, with the run's number.
    pub fn ask(&self, mut waits: PoolToolWaits) -> (mpsc::Receiver<Answered>, u32) {
        let run = self.next.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
        waits.run = run;
        let (answer, answered) = mpsc::channel();
        self.asks().insert((waits.session, run), (waits, answer));
        (answered, run)
    }

    /// **Every run that waits on the person**, longest waiting first.
    pub fn waiting(&self) -> Vec<PoolToolWaits> {
        let mut waits: Vec<PoolToolWaits> = self
            .asks()
            .values()
            .map(|(waits, _)| waits.clone())
            .collect();
        waits.sort_by_key(|one| (one.since, one.session, one.run));
        waits
    }

    /// **The person answers run `run` of chat `session`'s tool**: Allow for that run alone, or
    /// Keep off. The run it answered, or none where it waits no more.
    pub fn answer(&self, session: u32, run: u32, allow: bool) -> Option<PoolToolWaits> {
        self.answered_with(
            session,
            run,
            if allow {
                Answered::Allowed
            } else {
                Answered::KeptOff
            },
        )
    }

    /// **The person presses Always allow on run `run` of chat `session`'s tool** (#3409). The
    /// run it answered, or none where it waits no more.
    #[cfg(test)]
    pub fn answer_always(&self, session: u32, run: u32) -> Option<PoolToolWaits> {
        self.answer_always_told(session, run)
            .map(|(waits, _)| waits)
    }

    /// [`Self::answer_always`], and what came of it arrives on the answer (#9740): kept, held
    /// for this run of the app only, or not kept and why.
    ///
    /// The press that takes the Ask is the one told: its hearing is set while the Ask is held, so
    /// a second press, which finds no Ask, takes nothing from the first.
    #[cfg(test)]
    pub fn answer_always_told(
        &self,
        session: u32,
        run: u32,
    ) -> Option<(PoolToolWaits, mpsc::Receiver<Keeping>)> {
        self.answer_always_recorded(session, run, Box::new(|_| {}))
    }

    /// [`Self::answer_always_told`], and `record` is told what came of it by the run, whether or
    /// not the press still hears (#9840).
    pub fn answer_always_recorded(
        &self,
        session: u32,
        run: u32,
        record: Recorder,
    ) -> Option<(PoolToolWaits, mpsc::Receiver<Keeping>)> {
        let mut asks = self.asks();
        let (waits, answer) = asks.remove(&(session, run))?;
        let (tell, told) = mpsc::channel();
        self.keeping
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(
                (session, run),
                Telling {
                    tell: Some(tell),
                    record,
                },
            );
        drop(asks);
        let _ = answer.send(Answered::AlwaysAllowed);
        Some((waits, told))
    }

    /// Tells the record of an Always allow on run `run` of chat `session` what came of it, and
    /// its press, where it still hears.
    fn told_kept(&self, session: u32, run: u32, kept: Keeping) {
        let telling = self
            .keeping
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&(session, run));
        if let Some(Telling { tell, record }) = telling {
            record(&kept);
            if let Some(tell) = tell {
                let _ = tell.send(kept);
            }
        }
    }

    /// The press of Always allow on run `run` of chat `session` hears no more. Its record is
    /// still told what came of it.
    pub fn no_longer_told(&self, session: u32, run: u32) {
        if let Some(telling) = self
            .keeping
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get_mut(&(session, run))
        {
            telling.tell = None;
        }
    }

    fn answered_with(&self, session: u32, run: u32, with: Answered) -> Option<PoolToolWaits> {
        let (waits, answer) = self.asks().remove(&(session, run))?;
        let _ = answer.send(with);
        Some(waits)
    }

    /// Run `run` of chat `session`'s, where it still waits on the person.
    pub fn one(&self, session: u32, run: u32) -> Option<PoolToolWaits> {
        self.asks()
            .get(&(session, run))
            .map(|(waits, _)| waits.clone())
    }

    /// Lists a run of chat `session`'s sent under a standing Allow.
    pub fn sent_under(&self, session: u32, one: SentUnder) {
        let mut sent = self.sent.lock().unwrap_or_else(PoisonError::into_inner);
        let listed = sent.entry(session).or_default();
        listed.insert(0, one);
        listed.truncate(MOST_SENT_LISTED);
    }

    /// The runs of chat `session`'s sent under a standing Allow, newest first.
    pub fn sends_of(&self, session: u32) -> Vec<SentUnder> {
        self.sent
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&session)
            .cloned()
            .unwrap_or_default()
    }

    /// Chat `session` has closed: each of its runs that waits is told so, and its Ask goes.
    pub fn forget(&self, session: u32) {
        self.sent
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&session);
        // Its presses of Always allow hear no more, and each run still tells its record what came
        // of it (#9840): a run that took its answer always ends by telling it, or giving up.
        for ((chat, _), telling) in self
            .keeping
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter_mut()
        {
            if *chat == session {
                telling.tell = None;
            }
        }
        let mut asks = self.asks();
        let closed: Vec<(u32, u32)> = asks
            .keys()
            .filter(|(chat, _)| *chat == session)
            .copied()
            .collect();
        for key in closed {
            if let Some((_, answer)) = asks.remove(&key) {
                let _ = answer.send(Answered::ChatClosed);
            }
        }
    }

    /// Run `run` of chat `session`'s waits no more, for `why`: its asker went, or the time is up.
    /// Its Ask goes, and an Always allow pressed as it gave up is told it was not kept (#9840).
    pub fn gave_up(&self, session: u32, run: u32, why: &str) {
        self.asks().remove(&(session, run));
        self.told_kept(session, run, Keeping::NotKept(why.to_owned()));
    }
}

/// Writes `frame` to the asker, a line of its own.
fn say(writer: &mut dyn Write, frame: &Frame) {
    if let Ok(line) = serde_json::to_string(frame) {
        let _ = writeln!(writer, "{line}").and_then(|()| writer.flush());
    }
}

/// What the asker of `tool` on pool `pool` is told while the person is asked, in the project at
/// `root`, for at most `within`: where they answer it (#6008).
fn asked_said(tool: &str, pool: &str, root: &Path, within: Duration) -> String {
    format!(
        "this chat runs on pool {pool}'s runner, so purlis asked the person whether {tool} may be \
         sent its vault value for this run; {}. Run it in the background to carry on meanwhile",
        purlis_core::askwait::waiting_said(root, within)
    )
}

/// What the asker is told where the person keeps this run of `tool` off.
fn kept_off_said(tool: &str) -> String {
    format!(
        "the person kept this run of {tool} off, so it was sent no vault value and did not run: \
         tell the person what needs it, or go on without it"
    )
}

/// What the asker is told where the person did not answer in time.
fn unanswered_said(tool: &str) -> String {
    format!(
        "the person did not answer within {within} whether {tool} may be sent its vault value, \
         so it did not run: run it again when they are back",
        within = waits_at_most_said()
    )
}

/// What the asker is told where its chat closed before the person answered.
fn chat_closed_said(tool: &str) -> String {
    format!("this chat was closed before the person answered, so {tool} did not run")
}

/// What the asker is told where the pool or its runner changed while the person was asked.
fn changed_said(tool: &str, pool: &str) -> String {
    format!(
        "pool {pool} or its runner changed while the person was asked, so {tool} was sent no \
         value and did not run: run it again, and they are asked about the pool as it is now"
    )
}

/// **What [`checked`] reads**: the run's line, this window's record of its chat, and what this
/// machine says, each a seam a test hands in.
pub struct Gate<'a> {
    pub pool: &'a str,
    pub ask: &'a brokered::Ask,
    /// The chat as this window has it open: its persona, and whether it runs with no sandbox.
    /// `None` for a chat this window does not have open.
    pub chat: Option<(Option<String>, bool)>,
    /// The chat's id (ADR 0066), where this window has it open: what is named on disk of what
    /// it is handed is sealed for it alone (#7129).
    pub id: Option<String>,
    /// The project.
    pub root: &'a Path,
    /// Where this machine keeps its pools, where it keeps any.
    pub pools_in: Option<PathBuf>,
    /// The persona's tools as the project declares them and as this machine allowed them
    /// (`tools::declared_and_allowed_here`).
    pub tools: ToolsOf<'a>,
    /// This desktop's vaults, as the gate judges them ([`Vaults`]): `&Ctx` for a run.
    pub vaults: &'a dyn Vaults,
    /// The pool as it is now, with the runner the chat's link reached, where that runner is shown
    /// to be the person's own (`Bound::over_the_link`).
    pub owned: &'a dyn Fn(&Path, &str) -> Result<Bound, NotSent>,
}

/// **What a runner chat's gate asks of this desktop's vaults.** A run's gate holds the project's
/// [`Ctx`], whose answers are the core's own (#5857): a test's fake stands in only where the
/// vaults are not what it tests.
pub trait Vaults {
    /// Whether `persona` may use `vault` here (`brokered::authorise`).
    fn authorised(&self, persona: &str, vault: &str) -> Result<(), String>;
    /// Why `persona` may read none of `tool`'s keys here: one is a link into a vault it may not
    /// use (#5795, `brokered::read_out_of_reach`). Judged before anything is asked of the person,
    /// and again as the values are read.
    fn out_of_reach(&self, persona: &str, tool: &Tool) -> Option<String>;
}

impl Vaults for Ctx {
    fn authorised(&self, persona: &str, vault: &str) -> Result<(), String> {
        brokered::authorise(self, Some(persona), vault)
    }

    fn out_of_reach(&self, persona: &str, tool: &Tool) -> Option<String> {
        out_of_reach(self, persona, tool)
    }
}

/// **What passed the gate**: the persona, its tool, the pool as it is now, and the run's number
/// its runner made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    pub persona: String,
    /// The tool as the run asks for it: what is read and sent.
    pub tool: Tool,
    /// The tool as its persona declares it: what a standing Allow is bound to and shows.
    pub declared: Tool,
    pub bound: Bound,
    pub run: String,
}

/// **What passed every check of the gate but the runner's**: whose tool it is, before the pool
/// is read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unbound {
    pub persona: String,
    pub tool: Tool,
    pub declared: Tool,
    pub run: String,
}

/// **The window's gate for one run of a runner chat's tool** (module docs), before anyone is
/// asked: what passed it, or what the asker is told. [`decided`] takes it in its two halves.
#[cfg(test)]
pub fn checked(gate: &Gate<'_>) -> Result<Checked, String> {
    let unbound = unbound(gate)?;
    let bound = bound(gate, &unbound.tool).map_err(String::from)?;
    Ok(unbound.on(bound))
}

/// The gate's checks of the chat, its persona, its tool and its vault: everything but the
/// runner's.
fn unbound(gate: &Gate<'_>) -> Result<Unbound, String> {
    let (pool, ask) = (gate.pool, gate.ask);
    let session = ask.chat;
    let wanted = &ask.secret_exec;
    let Some((persona, unconfined)) = &gate.chat else {
        return Err(format!(
            "chat {session} on pool {pool} is not one this app has open, so it is sent no vault \
             value"
        ));
    };
    if *unconfined {
        return Err(format!(
            "this chat runs on pool {pool}'s runner without the sandbox, so purlis sends it no \
             vault value: start it in its sandbox to run its persona's tools"
        ));
    }
    let Some(persona) = persona.clone().filter(|persona| !persona.is_empty()) else {
        return Err(
            "this chat runs as no persona, so it has no tools and is sent no vault value"
                .to_owned(),
        );
    };
    let (Some(name), Some(run)) = (ask.runs_as.clone(), ask.run.clone()) else {
        return Err(format!(
            "the purlis on pool {pool}'s runner does not say which tool and run this command is, \
             so it is sent no vault value: update purlis on the runner (removing the pool and \
             adding it again makes it afresh)"
        ));
    };
    let (tool, declared) = allowed_tool(gate, &persona, &name, wanted)?;
    gate.vaults.authorised(&persona, &wanted.vault)?;
    Ok(Unbound {
        persona,
        tool,
        declared,
        run,
    })
}

impl Unbound {
    /// What passed the whole gate, on the pool as it is now.
    fn on(self, bound: Bound) -> Checked {
        Checked {
            persona: self.persona,
            tool: self.tool,
            declared: self.declared,
            bound,
            run: self.run,
        }
    }
}

/// The gate's check of the runner, for `tool`: the pool as it is now, where its runner is shown
/// to be the person's own. Refused, by kind: a runner that cannot receive a value, or one not
/// confirmed as the person's own just now.
fn bound(gate: &Gate<'_>, tool: &Tool) -> Result<Bound, NotSent> {
    let pool = gate.pool;
    let config = gate.pools_in.as_deref().ok_or_else(|| {
        NotSent::NotYours(format!(
            "purlis keeps no pools on this machine, so {} was sent no value",
            tool.name
        ))
    })?;
    let said = |why: String| format!("{} was sent no value on pool {pool}: {why}", tool.name);
    // Only a runner shown to be yours is ever asked about (D-2050-4).
    (gate.owned)(config, pool).map_err(|not| match not {
        NotSent::NotYours(why) => NotSent::NotYours(said(why)),
        NotSent::Unconfirmed(why) => NotSent::Unconfirmed(said(why)),
    })
}

/// **What a run does about a key its tool's vault does not hold here** (#5077): the project's
/// Secret asks, the vault's key names, and how long its command waits on the person.
pub struct Missing<'a> {
    pub asks: &'a purlis_core::secrets::ask::Asks,
    /// The keys `tool`'s vault holds here, by name: no value is read before the run's Allow.
    pub keys: &'a dyn Fn(&Tool) -> Result<Vec<String>, String>,
    /// How long its command waits on a Secret ask (`purlis_core::secrets::ask::holds_for`).
    pub within: Duration,
}

/// **What a run that was sent nothing is told**, and the status its command ends with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    pub why: String,
    pub code: i32,
}

impl From<String> for Refused {
    fn from(why: String) -> Self {
        Self { why, code: 1 }
    }
}

/// The first of `tool`'s keys its vault here does not hold: none where it holds them all, or
/// does not list its keys, whose run is read after its Allow and refused there as before.
fn missing_key(missing: &Missing<'_>, tool: &Tool) -> Option<String> {
    let held = (missing.keys)(tool).ok()?;
    tool.values
        .iter()
        .map(|value| &value.key)
        .find(|key| !held.contains(key))
        .cloned()
}

/// The Secret ask of run `ask` of `persona`'s `tool` for `key`, in the project at `root`: as a
/// brokered run of this machine asks it, with what the persona's definition declares the key
/// for, and no words of the chat's (#5072, #5076).
fn need_of(root: &Path, ask: &brokered::Ask, persona: &str, tool: &Tool, key: String) -> Need {
    Need {
        chat: Some(ask.chat),
        persona: persona.to_owned(),
        vault: tool.vault.clone(),
        declared: purlis_core::secrets::needs::declared(root, persona, &key)
            .map(|need| need.purpose),
        key,
        tool: Some(tool.name.clone()),
        purpose: None,
        names_no_vault: false,
        // Asked for a key the vault here doesn't hold (#5075's reasons are for keys it has).
        reason: None,
        no_allow: None,
    }
}

/// **Asks the person for each of the run's keys its vault here does not hold**, the run
/// waiting on each as a chat of this machine waits
/// ([`purlis_core::secrets::ask::Asks::hold`]): on once every one is
/// filled; or what the asker is told. Each key is asked once a run: one still missing after its
/// fill is read after the Allow, and refused there as before.
fn filled_first(
    gate: &Gate<'_>,
    checked: &Checked,
    missing: &Missing<'_>,
    moved: &dyn Fn(),
    writer: &mut dyn Write,
) -> Result<(), Refused> {
    let mut asked: Vec<String> = Vec::new();
    while let Some(key) = missing_key(missing, &checked.tool) {
        if asked.contains(&key) {
            break;
        }
        let need = need_of(
            gate.root,
            gate.ask,
            &checked.persona,
            &checked.tool,
            key.clone(),
        );
        let held = missing.asks.hold(need, missing.within, &mut |line: &str| {
            moved();
            say(writer, &Frame::Note(line.to_owned()));
        });
        moved();
        match held {
            // Filled under another name, the key is still missing: read after the Allow, and
            // refused there as before.
            Held::Filled { .. } => asked.push(key),
            Held::Declined { line } | Held::Refused { line } | Held::CallerGone { line } => {
                return Err(line.into());
            }
            Held::StillOpen { line } => {
                return Err(Refused {
                    why: line,
                    code: brokered::WAITING_ON_THE_PERSON,
                });
            }
        }
    }
    Ok(())
}

/// **The window's whole decision on one run of a runner chat's tool** (module docs): the gate;
/// for a runner that cannot receive a value, a Secret ask for a key missing here, the chat told
/// at once that it was declined; for one not confirmed just now, that ask, the chat waiting on
/// it unheld and declined nothing; else a Secret ask for each key missing here, waited on, and
/// then the person's Allow of the run, waited on. Its values on Allow, or what the asker is told.
pub fn decided(
    gate: &Gate<'_>,
    missing: &Missing<'_>,
    waiting: &Waiting<'_>,
    writer: &mut dyn Write,
) -> Result<Approved, Refused> {
    let unbound = unbound(gate)?;
    // A key out of reach is refused before the person is asked anything: no Secret ask for a key
    // it lacks, and no Allow for a run that is refused once allowed (#5795).
    if let Some(why) = gate.vaults.out_of_reach(&unbound.persona, &unbound.tool) {
        return Err(why.into());
    }
    let checked = match bound(gate, &unbound.tool) {
        Ok(bound) => unbound.on(bound),
        Err(not) => {
            let Some(key) = missing_key(missing, &unbound.tool) else {
                return Err(String::from(not).into());
            };
            let need = need_of(gate.root, gate.ask, &unbound.persona, &unbound.tool, key);
            // By the gate's kind, never its words: a runner not confirmed just now is not one
            // that can't receive, and its chat is declined nothing.
            let told = match not {
                NotSent::NotYours(_) => Err(missing.asks.cannot_receive(need).into()),
                NotSent::Unconfirmed(why) => {
                    tracing::info!(
                        "purlis: chat {}'s {} waits on a Secret ask, its runner unconfirmed: {why}",
                        gate.ask.chat,
                        unbound.tool.name
                    );
                    Err(match missing.asks.unconfirmed(need) {
                        Ok(waits) => Refused {
                            why: waits,
                            code: brokered::WAITING_ON_THE_PERSON,
                        },
                        Err(declined) => declined.into(),
                    })
                }
            };
            (waiting.moved)();
            return told;
        }
    };
    filled_first(gate, &checked, missing, waiting.moved, writer)?;
    tracing::info!(
        "purlis: chat {}'s {} on pool {} asks the person whether its values may be sent for this \
         run",
        gate.ask.chat,
        checked.tool.name,
        gate.pool
    );
    Ok(answered(gate, checked, waiting, writer)?)
}

/// **Tool `name` of `persona`, as this machine allows it**, where `wanted` asks for exactly its
/// vault and hand-over: the persona's tools as the project declares them and this machine
/// allowed them, read now (the runner armed the chat's tools, of which this window holds no
/// record), run with arguments it allows. Refused in the words a chat of this machine is refused
/// in otherwise. Answered as the run asks for it, and as it is declared.
fn allowed_tool(
    gate: &Gate<'_>,
    persona: &str,
    name: &str,
    wanted: &brokered::Wanted,
) -> Result<(Tool, Tool), String> {
    let (declared, allowed) = (gate.tools)(gate.root, persona);
    let armed: Vec<tools::Ready> = allowed
        .into_iter()
        // A login or a secret-fill line runs no program (#5116).
        .filter(|tool| !tool.runs_no_program())
        .map(|tool| tools::Ready {
            tool,
            program: PathBuf::new(),
        })
        .collect();
    // The program is the runner's, so a refusal names every condition rather than judge this
    // machine's search path (#8669).
    let ready = tools::declared(
        None,
        &armed,
        &declared,
        persona,
        &tools::Asked {
            vault: &wanted.vault,
            env: &wanted.env,
            file: &wanted.file,
            dotenv: &wanted.dotenv,
            program: name,
        },
    )?;
    // Its arguments (#3421), judged here as well as on the runner's host, so nothing is read
    // or minted for a run the tool's `args` or the forge's refusals would refuse.
    let args: Vec<String> = wanted
        .command
        .iter()
        .skip_while(|word| *word == "--")
        .skip(1)
        .cloned()
        .collect();
    tools::allows(ready, &args)?;
    // Only what the run asks for is shown as read, read and sent (#6963); what Always allow
    // covers is the declaration whole.
    Ok((
        ready.tool.asked_of(&wanted.env, &wanted.file),
        ready.tool.clone(),
    ))
}

/// **What a run that passed the gate waits on**: the person's answer, whether its asker went,
/// and what reads the values.
pub struct Waiting<'a> {
    pub tools: &'a PoolTools,
    /// The standing Allows the person gave (#3409).
    pub allows: &'a OptIns,
    /// Set once the run's asker has gone.
    pub gone: &'a AtomicBool,
    /// Told once the run's Ask is raised or goes.
    pub moved: &'a dyn Fn(),
    /// The value of each of the tool's keys, from its vault here.
    pub read: Reads<'a>,
    /// How long the person is waited for.
    pub within: Duration,
    /// Now, in seconds since 1970.
    pub now: u64,
}

/// **What the person allowed for one run**: its values, and what passed the gate, which this
/// desktop's record of the values it sent names ([`sent`]).
#[derive(Debug)]
pub struct Approved {
    pub handed: Handed,
    pub checked: Checked,
    /// Sent under the person's standing Allow, with no Ask for this run (#3409).
    pub standing: bool,
}

/// **Asks the person about one run that passed the gate, and waits for the answer** (module
/// docs): its values on Allow, read once the pool, as `gate` reads it again, is still as the Ask
/// showed it; or what the asker is told. The asker is told on `writer` while the person is asked.
pub fn answered(
    gate: &Gate<'_>,
    checked: Checked,
    waiting: &Waiting<'_>,
    writer: &mut dyn Write,
) -> Result<Approved, String> {
    let ask = gate.ask;
    let declared = declaration_digest(&checked.declared);
    let used = ToolUse {
        project: gate.root,
        persona: &checked.persona,
        tool: &checked.tool.name,
        vault: &checked.tool.vault,
        declared: &declared,
    };
    let standing = waiting.allows.tool_standing(&used, &checked.bound);
    // A call that waited for the window is asked afresh, as a login is.
    let under_standing = matches!(standing, ToolStanding::Allowed { .. }) && !ask.waited;
    // The run's number where the person pressed Always allow on its Ask.
    let always = if under_standing {
        None
    } else {
        let changed = match standing {
            ToolStanding::Changed { at, changed } => Some((at, changed)),
            ToolStanding::Allowed { .. } | ToolStanding::Unasked => None,
        };
        asked_the_person(gate, &checked, &declared, changed, waiting, writer)?
    };
    let not_kept = |why: String| {
        if let Some(run) = always {
            waiting
                .tools
                .told_kept(ask.chat, run, Keeping::NotKept(why));
        }
    };
    if waiting.gone.load(Ordering::SeqCst) {
        not_kept(format!(
            "the command of {} went before it was kept",
            checked.tool.name
        ));
        return Err(format!("the command of {} went", checked.tool.name));
    }
    // The pool and its runner as the person was shown them, still.
    let as_shown = || {
        let now = gate
            .pools_in
            .as_deref()
            .map(|config| (gate.owned)(config, gate.pool));
        if matches!(&now, Some(Ok(bound)) if *bound == checked.bound) {
            Ok(())
        } else {
            Err(changed_said(&checked.tool.name, gate.pool))
        }
    };
    if let Err(why) = as_shown() {
        not_kept(format!("pool {} changed before it was kept", gate.pool));
        return Err(why);
    }
    // Kept only once the pool is seen to be as the Ask showed it (#3409), and the press told
    // whether it outlasts a restart (#9740).
    if let Some(run) = always {
        use purlis_core::poollogins::ToolAllow;
        let kept = match waiting
            .allows
            .allow_tool(&used, checked.bound.clone(), waiting.now)
        {
            ToolAllow::Kept => Keeping::Kept,
            ToolAllow::ForThisRun => Keeping::ForThisRun,
            // The project was forgotten on this machine while it was kept (#9840).
            ToolAllow::Forgotten => Keeping::NotKept(format!(
                "this project was forgotten on this machine before {}'s Allow was kept",
                checked.tool.name
            )),
        };
        waiting.tools.told_kept(ask.chat, run, kept);
    }
    let values = (waiting.read)(&checked.persona, &checked.tool)?;
    // And once they are read: a vault may wait on a sign-in for as long as it takes (#4071).
    as_shown()?;
    // Whatever the run prints of them, the chat's kept screen never keeps one (#6309). A token
    // minted with the entry is made once, and named so.
    let form = match checked.tool.mint {
        Some(_) => purlis_core::secrets::handedto::Form::Unrepeatable,
        None => purlis_core::secrets::handedto::Form::AsRead,
    };
    for (key, value) in &values {
        let entry = purlis_core::secrets::handedto::Entry::new(&checked.tool.vault, key)
            .in_form(form.clone());
        purlis_core::secrets::handedto::remember(
            gate.root,
            ask.chat,
            gate.id.as_deref(),
            &entry,
            value,
        )
        .map_err(|why| brokered::not_named_said(&why))?;
    }
    Ok(Approved {
        handed: Handed::of(ask.chat, &checked.tool.name, &checked.run, values),
        checked,
        standing: under_standing,
    })
}

/// **Raises run `checked`'s Ask and waits for the person**: the run's number where they pressed
/// Always allow, or what the asker is told.
fn asked_the_person(
    gate: &Gate<'_>,
    checked: &Checked,
    declared: &str,
    changed: Option<(u64, Vec<Thing>)>,
    waiting: &Waiting<'_>,
    writer: &mut dyn Write,
) -> Result<Option<u32>, String> {
    let ask = gate.ask;
    let about_a_change = changed.is_some();
    let (answered, run) = waiting.tools.ask(PoolToolWaits {
        session: ask.chat,
        run: 0,
        persona: checked.persona.clone(),
        bound: checked.bound.clone(),
        tool: checked.tool.name.clone(),
        vault: checked.tool.vault.clone(),
        declared: declared.to_owned(),
        line: checked.declared.whole(),
        caution: tools::caution(&checked.declared, &[]),
        changed,
        since: waiting.now,
        waited: ask.waited,
    });
    (waiting.moved)();
    say(
        writer,
        &Frame::Note(asked_said(
            &checked.tool.name,
            gate.pool,
            gate.root,
            waiting.within,
        )),
    );
    let began = Instant::now();
    let gave_up = |why: String| {
        waiting.tools.gave_up(ask.chat, run, &why);
        (waiting.moved)();
        Err(why)
    };
    let answer = loop {
        match answered.recv_timeout(LOOKED_AT_EVERY) {
            Ok(answer) => break answer,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                // Its asker went: nobody waits for the values, and none is read.
                if waiting.gone.load(Ordering::SeqCst) {
                    return gave_up(format!("the command of {} went", checked.tool.name));
                }
                if began.elapsed() >= waiting.within {
                    return gave_up(unanswered_said(&checked.tool.name));
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err(chat_closed_said(&checked.tool.name));
            }
        }
    };
    match answer {
        Answered::Allowed => Ok(None),
        Answered::AlwaysAllowed => Ok(Some(run)),
        Answered::KeptOff => {
            // Kept off where something changed: the Allow from before goes, so it never counts
            // again if the change is undone. A removal the store could not take is logged there.
            if about_a_change {
                let _ = waiting.allows.remove_tool(
                    gate.root,
                    &checked.persona,
                    &checked.tool.name,
                    &checked.bound.pool,
                );
            }
            Err(kept_off_said(&checked.tool.name))
        }
        Answered::ChatClosed => Err(chat_closed_said(&checked.tool.name)),
    }
}

/// **Sends the values the person allowed through `hand`, and records on this desktop, in
/// project `root`, that they were sent** (#3406, ADR 0078 §10): `secret.forwarded`, naming the
/// vault, the keys, the runner's device id, the pool, the chat, its persona, the tool and the
/// request, and never a value. Under a standing Allow nobody saw the run, so it is written first,
/// and where it cannot be, nothing is handed on. Otherwise it is written once `hand` has handed them to the link, measured to fit
/// a frame ([`hand_on_the_link`]), so a run whose values were not handed on is never recorded as
/// sent; a reply the session host refuses after that is told only in its log, so it may
/// over-record (D-3406-2).
pub fn sent(
    root: &Path,
    approved: Approved,
    hand: impl FnOnce(Handed) -> Result<(), ()>,
) -> Result<(), Unsent> {
    let Approved {
        handed,
        checked,
        standing,
    } = approved;
    let forwarded = Forwarded::of(&handed);
    let as_sent = Sent {
        persona: &checked.persona,
        vault: &checked.tool.vault,
        pool: &checked.bound.pool,
        runner: &checked.bound.runner,
        standing,
    };
    if standing && !forwarded.record(root, &as_sent) {
        return Err(Unsent::Unrecorded);
    }
    hand(handed).map_err(|()| Unsent::NotHanded)?;
    if !standing {
        forwarded.record(root, &as_sent);
    }
    Ok(())
}

/// Why a run's values were not sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unsent {
    /// A run under a standing Allow whose record could not be written.
    Unrecorded,
    /// The link did not take them.
    NotHanded,
}

/// **The vault checks of runner chat `session`'s runs on this desktop**, under the strictest
/// `[policy]` of the chain that dispatched it, as its brokered reads here are (#7153).
pub(crate) fn desktop_ctx(held: &crate::planes::Held, session: u32) -> Ctx {
    Ctx::new(held.root(), Env::from_process())
        .for_a_chat()
        .under_chain(crate::vaultroute::chain_policy(held, session).as_deref())
}

/// **Runner chat `ask.chat`'s `secret exec`, heard over pool `pool`'s link, in project `held`**
/// (module docs): its values sent to the runner's host for that one run, or the asker told why
/// not. `reader` is the run's input, which for a run its runner runs ends only as its asker goes.
/// Returns once it is decided.
pub fn run_on_its_runner(
    held: &crate::planes::Held,
    pool: &str,
    ask: brokered::Ask,
    reader: Box<dyn std::io::BufRead + Send>,
    mut writer: Box<dyn Write + Send>,
) {
    let session = ask.chat;
    let gone = Arc::new(AtomicBool::new(false));
    watch_the_asker(reader, Arc::clone(&gone));
    let root = held.root();
    let ctx = desktop_ctx(held, session);
    // Counted before it is found open: the run may wait on the person's Allow before its
    // token is minted, and an end meanwhile keeps nothing minted for it (#3808).
    let ends_seen = purlis_core::forge::apptoken::ends_so_far();
    // A GitHub App's tool is sent the token this desktop mints for the chat, never the key
    // (#2053): its repos are the remotes of the clones in its workspace here.
    let asker = held
        .chats()
        .login_asker(root, session)
        .map(|(asker, _)| asker);
    let folder = asker.as_ref().and_then(|asker| asker.folder.clone());
    let grants: Vec<PathBuf> = asker
        .as_ref()
        .and_then(|asker| asker.confines.as_ref())
        .map(|confines| confines.writable.clone())
        .unwrap_or_default();
    // Its workspace clones as its session started here: only those name its repos (#2053).
    let clones_at_start = held.chats().clones_at_start(session);
    // And only those purlis cloned or the person saved from the window.
    let config_root = purlis_core::forge::apptoken::record_root();
    let read_or_mint = |persona: &str, tool: &Tool| match tool.mint {
        // Its App's key is read to mint with, through a link too, judged as any read (#5795).
        Some(_) => judged(&ctx, persona, tool, || {
            minted(
                &ctx,
                tool,
                &purlis_core::forge::apptoken::For {
                    root,
                    chat: session,
                    folder: folder.as_deref(),
                    // A runner's folder is not one of this machine's: the token is minted for the
                    // workspace's clones here, of one installation.
                    here: None,
                    writes: &grants,
                    started: clones_at_start.as_deref(),
                    on_a_runner: true,
                    config_root: config_root.as_deref(),
                    ends_seen: Some(ends_seen),
                },
                &purlis_core::forge::apptoken::token_from_vault,
            )
        }),
        None => read(&ctx, persona, tool),
    };
    let moved = || held.chats().asks_may_have_moved();
    // The runner this chat's link reached, as the desktop's host said it (#3417).
    let reached = crate::hooks::reached_over_the_link();
    let owned =
        |config: &Path, pool: &str| Bound::over_the_link_kinded(config, pool, reached.as_deref());
    let gate = Gate {
        pool,
        ask: &ask,
        chat: held
            .chats()
            .login_asker(root, session)
            .map(|(asker, unconfined)| (asker.persona, unconfined)),
        id: held.chats().id_of(session),
        root,
        pools_in: held.chats().pools_in(),
        tools: &tools::declared_and_allowed_here,
        vaults: &ctx,
        owned: &owned,
    };
    // A key the vault here holds no value under is asked of the person first (#5077), its names
    // read and no value.
    let keys = |tool: &Tool| {
        purlis_core::secrets::cmd::provider(&ctx, &tool.vault)
            .and_then(|vault| purlis_core::secrets::cmd::keys(&ctx, &vault))
            .map_err(|e| e.message.to_string())
    };
    let missing = Missing {
        asks: held.secret_asks(),
        keys: &keys,
        within: purlis_core::secrets::ask::holds_for(
            asker.as_ref().and_then(|asker| asker.harness),
        ),
    };
    let decided = decided(
        &gate,
        &missing,
        &Waiting {
            tools: held.pool_tools(),
            allows: held.browsers().pool_opt_ins(),
            gone: &gone,
            moved: &moved,
            read: &read_or_mint,
            within: A_HANDED_LINE_WAITS_AT_MOST,
            now: crate::sandboxing::now_secs(),
        },
        &mut *writer,
    );
    let under = decided
        .as_ref()
        .ok()
        .filter(|one| one.standing)
        .map(|one| SentUnder {
            // As the person reads it, with the program it runs where that is another (#6966).
            tool: one.checked.tool.named(),
            pool: pool.to_owned(),
            at: crate::sandboxing::now_secs(),
        });
    match decided {
        Ok(approved) => match sent(
            root,
            approved,
            while_its_asker_waits(&gone, hand_on_the_link),
        ) {
            Ok(()) => {
                if let Some(one) = under {
                    held.pool_tools().sent_under(session, one);
                }
                tracing::info!(
                    "purlis: chat {session} on pool {pool} ran {} with its values sent from this \
                     desktop",
                    ask.runs_as.as_deref().unwrap_or_default()
                );
            }
            Err(why) => brokered::refused(
                writer,
                match why {
                    Unsent::Unrecorded => {
                        "purlis could not record that it would send this run its values under \
                         the person's standing Allow, so it sent none and nothing ran: tell the \
                         person"
                    }
                    Unsent::NotHanded => {
                        "purlis could not send this run its values over the link to the runner, \
                         so nothing ran"
                    }
                }
                .to_owned(),
            ),
        },
        Err(Refused { why, code }) => {
            tracing::info!("purlis: chat {session} on pool {pool} was sent no vault value");
            if code == brokered::WAITING_ON_THE_PERSON {
                brokered::refused_for_now(writer, why);
            } else {
                brokered::refused(writer, why);
            }
        }
    }
}

/// **`hand`, only while the run's asker is still there** (#3408): a command that went after the
/// person answered, its values read already, is sent nothing, so nothing is recorded as sent.
pub fn while_its_asker_waits<'a>(
    gone: &'a AtomicBool,
    hand: impl FnOnce(Handed) -> Result<(), ()> + 'a,
) -> impl FnOnce(Handed) -> Result<(), ()> + 'a {
    move |handed| {
        if gone.load(Ordering::SeqCst) {
            return Err(());
        }
        hand(handed)
    }
}

/// **Hands `handed` to the link it is replied on** (`purlis_core::hookwire::relay::hand_values`),
/// once it is measured to fit a frame of it (`hostedsessions::fits_a_reply`): one that does not
/// is never handed on, where the link would carry a refusal in its place. Whatever is not handed
/// on is wiped as it goes (#3420).
fn hand_on_the_link(handed: Handed) -> Result<(), ()> {
    let replied = purlis_core::hookwire::relay::Replied::Handed(handed);
    if !crate::hostedsessions::fits_a_reply(&replied) {
        return Err(());
    }
    match replied {
        purlis_core::hookwire::relay::Replied::Handed(handed) => {
            purlis_core::hookwire::relay::hand_values(handed).map_err(drop)
        }
        _ => Err(()),
    }
}

/// Reads `reader` to its end on a thread of its own, and sets `gone` there: the run's asker went.
fn watch_the_asker(mut reader: Box<dyn std::io::BufRead + Send>, gone: Arc<AtomicBool>) {
    let spawned = std::thread::Builder::new()
        .name("purlis-pool-tool-asker".into())
        .spawn(move || {
            let mut sink = [0u8; 1024];
            while reader.read(&mut sink).is_ok_and(|read| read > 0) {}
            gone.store(true, Ordering::SeqCst);
        });
    if let Err(why) = spawned {
        tracing::warn!("purlis: a runner chat's command is not watched for its asker ({why})");
    }
}

/// The value of each of `tool`'s keys, read from its vault here: each the one copy, wiped as
/// it is dropped, a refusal part way through too (#3420).
fn read(ctx: &Ctx, persona: &str, tool: &Tool) -> Result<Vec<(String, Zeroizing<String>)>, String> {
    judged(ctx, persona, tool, || values_of(ctx, tool))
}

/// [`read`]'s values, judged by nothing.
fn values_of(ctx: &Ctx, tool: &Tool) -> Result<Vec<(String, Zeroizing<String>)>, String> {
    let vault =
        purlis_core::secrets::cmd::provider(ctx, &tool.vault).map_err(|e| e.message.to_string())?;
    let mut values: Vec<(String, Zeroizing<String>)> = Vec::new();
    for value in &tool.values {
        if values.iter().any(|(key, _)| *key == value.key) {
            continue;
        }
        let read = purlis_core::secrets::cmd::get_value(ctx, &vault, &value.key)
            .map_err(|e| e.message.to_string())?;
        values.push((value.key.clone(), read));
    }
    Ok(values)
}

/// Why none of `tool`'s keys is read for `persona`: one is a link into a vault it may not use.
fn out_of_reach(ctx: &Ctx, persona: &str, tool: &Tool) -> Option<String> {
    let keys: Vec<&str> = tool.values.iter().map(|value| value.key.as_str()).collect();
    brokered::read_out_of_reach(ctx, persona, &tool.vault, &keys)
}

/// `read` of `tool`'s keys for `persona`, refused where one is a link into a vault it may not
/// use: judged before and after it as the core judges every read of a link (#5795).
fn judged(
    ctx: &Ctx,
    persona: &str,
    tool: &Tool,
    read: impl FnOnce() -> Result<Vec<(String, Zeroizing<String>)>, String>,
) -> Result<Vec<(String, Zeroizing<String>)>, String> {
    let keys: Vec<&str> = tool.values.iter().map(|value| value.key.as_str()).collect();
    brokered::read_judged(ctx, persona, &tool.vault, &keys, read, |why| why)
}

/// **The token a GitHub App mints for a runner chat's tool `tool`, sent as the value of its key**
/// (#2053, E2): the key itself is read to mint and goes nowhere else.
pub(crate) fn minted(
    ctx: &Ctx,
    tool: &Tool,
    chat: &purlis_core::forge::apptoken::For<'_>,
    mint: Mints,
) -> Result<Vec<(String, Zeroizing<String>)>, String> {
    // Fail closed: with no record of the clones its session started with, none names its repos.
    if chat.started.is_none() {
        return Err(NO_START_RECORDED.to_owned());
    }
    let key = tool
        .values
        .first()
        .map(|value| value.key.clone())
        .ok_or_else(|| format!("{} names no key", tool.name))?;
    let token = mint(ctx, chat, tool)?;
    // Masked wherever this desktop keeps a chat's words, as the run's own values are.
    purlis_core::secrets::seen::remember(&token);
    Ok(vec![(key, token)])
}

/// What a runner chat's GitHub App tool is refused with where this window holds no record of the
/// clones its session started with (#2053): one reattached since this window started.
pub(crate) const NO_START_RECORDED: &str = "this window did not see this runner chat's session \
     start, so it holds no record of the clones its workspace had then and mints no GitHub App \
     token for it: start the chat again";

/// What mints a GitHub App's token for a runner chat's tool:
/// `purlis_core::forge::apptoken::token_from_vault`, or a test's own.
pub(crate) type Mints<'a> = &'a dyn Fn(
    &Ctx,
    &purlis_core::forge::apptoken::For<'_>,
    &Tool,
) -> Result<Zeroizing<String>, String>;

/// What a pool tool Ask answered by nothing any more says.
const WAITS_NO_MORE: &str = "Nothing is asking about that run of a tool on a pool any more.";

/// **Allow or Keep off on run `run` of chat `session`'s tool on its pool** (#2047): with
/// `allow`, this desktop sends the tool its vault values on the pool's runner for that run
/// alone; Keep off refuses that run. The command that waits goes on, or is refused, at once.
#[tauri::command]
#[specta::specta]
pub async fn answer_pool_tool(
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: crate::planes::PlaneId,
    session: u32,
    run: u32,
    allow: bool,
) -> Result<(), String> {
    let held = planes.held(&plane)?;
    crate::answer(
        "answer_pool_tool",
        "answering a run of a pool's tool",
        move || pool_tool_answered(&held, session, run, allow),
    )
    .await
}

/// **Always allow on run `run` of chat `session`'s tool on its pool** (#3409): the run is sent
/// its values, and a standing Allow is kept for the persona's tool on that pool. `shown` is what
/// the person was shown it covers, and must still be what it covers. Audited first
/// (`trust.sandbox.grant`): a grant that cannot be written down is not made, and the run still
/// waits.
#[tauri::command]
#[specta::specta]
pub async fn always_allow_pool_tool(
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: crate::planes::PlaneId,
    session: u32,
    run: u32,
    shown: String,
) -> Result<Option<crate::vaultroute::VaultAnswered>, String> {
    let held = planes.held(&plane)?;
    let network = planes.network().cloned();
    crate::answer(
        "always_allow_pool_tool",
        "always allowing a pool's tool",
        move || {
            // The run tells the record what came of it, on its own thread, however long that takes.
            let (on_held, on_network) = (held.clone(), network.clone());
            let audit: AuditOwned = std::sync::Arc::new(move |number, audited| {
                on_held.audit_then_record(on_network.as_ref())(number, audited)
            });
            pool_tool_always_allowed(&held, session, run, &shown, audit)
        },
    )
    .await
}

/// [`crate::sandboxing::Audit`], owned, so the run that keeps an Always allow can record what
/// came of it after the press has returned (#9840).
pub type AuditOwned = std::sync::Arc<
    dyn Fn(Option<u32>, &purlis_core::sandbox::grant::Audited<'_>) -> Result<(), String>
        + Send
        + Sync,
>;

/// [`always_allow_pool_tool`]'s work.
pub fn pool_tool_always_allowed(
    held: &crate::planes::Held,
    session: u32,
    run: u32,
    shown: &str,
    audit: AuditOwned,
) -> Result<Option<crate::vaultroute::VaultAnswered>, String> {
    let Some(waits) = held.pool_tools().one(session, run) else {
        return Err(WAITS_NO_MORE.to_owned());
    };
    if !covers_as_shown(&waits, shown) {
        return Err(
            "What Always allow covers is not what was shown. Read it again, then press it again."
                .to_owned(),
        );
    }
    let target = format!(
        "{}: {} on {} (runner {}, declaration {})",
        waits.persona,
        waits.tool,
        waits.bound.pool,
        waits.bound.runner,
        waits.declared.chars().take(12).collect::<String>()
    );
    audit(Some(session), &pool_tool_audited(true, &target))?;
    let record = recorded_after_the_grant(audit.clone(), session, target.clone());
    let Some((_, told)) = held
        .pool_tools()
        .answer_always_recorded(session, run, record)
    else {
        // The run waits no more, so nothing will be kept: the grant is taken back in the record.
        recorded_after_the_grant(audit, session, target)(&Keeping::NotKept(String::new()));
        return Err(WAITS_NO_MORE.to_owned());
    };
    held.chats().asks_may_have_moved();
    let kept = told.recv_timeout(KEEPING_WAITS_AT_MOST).ok();
    held.pool_tools().no_longer_told(session, run);
    always_allowed_said(kept, &waits.tool, &waits.bound.pool)
}

/// The record of a pool tool's machine-level Always allow on `target`: its grant, or its removal.
fn pool_tool_audited(granted: bool, target: &str) -> purlis_core::sandbox::grant::Audited<'_> {
    purlis_core::sandbox::grant::Audited {
        granted,
        what: crate::sandboxing::POOL_TOOL,
        target,
        level: purlis_core::sandbox::grant::Level::Machine,
    }
}

/// **What the record is told of an Always allow once its run knows** (#9740, #9840): one kept
/// leaves its grant as it is; one held for this run of the app only, or not kept at all, is not
/// a grant on this machine, so its removal follows the grant. The Allowed list shows the one held
/// in memory as holding for this run only. **The record lists only what outlasts a restart of the
/// app** (#9943, `docs/plane-format.md`): it has no level for one run, so it never says one does.
fn recorded_after_the_grant(audit: AuditOwned, session: u32, target: String) -> Recorder {
    Box::new(move |kept: &Keeping| {
        if *kept == Keeping::Kept {
            return;
        }
        if let Err(why) = audit(Some(session), &pool_tool_audited(false, &target)) {
            tracing::warn!(
                "purlis: an Always allow that was not kept on this machine was not recorded \
                 ({why})"
            );
        }
    })
}

/// **What the pane says of an Always allow, once the run kept it or did not** (#9740): nothing
/// where it was kept, or where the run did not say in time; that it holds for this run of the app
/// only, beside an answer that went through, with the Allowed list named, where its row says so;
/// or that it was not kept, and why. The record is told by the run ([`Recorder`]).
fn always_allowed_said(
    kept: Option<Keeping>,
    tool: &str,
    pool: &str,
) -> Result<Option<crate::vaultroute::VaultAnswered>, String> {
    match kept {
        None | Some(Keeping::Kept) => Ok(None),
        Some(Keeping::ForThisRun) => Ok(Some(crate::vaultroute::VaultAnswered {
            said: format!(
                "purlis allowed {tool} on pool {pool}, but could not keep that Allow on this \
                 machine, so it holds for this run of the app only. After a restart the next run \
                 asks again."
            ),
            allowed_list: true,
        })),
        Some(Keeping::NotKept(why)) => Err(format!(
            "purlis kept no Always allow for {tool}: {why}, so this run was sent nothing. The \
                 next run asks again."
        )),
    }
}

/// Whether `shown` is what Always allow on `waits` says it covers now.
fn covers_as_shown(waits: &PoolToolWaits, shown: &str) -> bool {
    crate::asking::pool_tool(waits)
        .options
        .iter()
        .any(|option| option.confirm.as_deref() == Some(shown))
}

/// [`answer_pool_tool`]'s work.
pub fn pool_tool_answered(
    held: &crate::planes::Held,
    session: u32,
    run: u32,
    allow: bool,
) -> Result<(), String> {
    if held.pool_tools().answer(session, run, allow).is_none() {
        return Err(WAITS_NO_MORE.to_owned());
    }
    held.chats().asks_may_have_moved();
    Ok(())
}

#[cfg(test)]
mod tests;
