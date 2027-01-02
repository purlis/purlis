// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A task a chat asks for with no window there is decided in the home** (#2226), by the rules its
//! window decides one by ([`crate::dispatchroad`]).
//!
//! **Never by less than the window knows.** What the home was not told, or cannot check, refuses the
//! dispatch where it could have changed the answer, and the refusal names it. What the person has to
//! answer is refused too: nothing waits here, and nothing is kept.

use std::path::PathBuf;

use super::*;
use crate::diskwait;
use crate::dispatchdecision::{self, Asked, By, Decision};
use crate::dispatchgrant::{self, Covers, InForce};
use crate::dispatchroad::{self, AskingChat, Asks, NamedFor, NotLet, NotReady, Ready};
use crate::dispatchstanding::{self, Runs};
use crate::dispatchunattended::{self, Refusal};
use crate::homechats;
use crate::hookwire::DispatchAsk;
use crate::reopen::{Chat, HeldGrants, Identity};
use crate::sandbox::policy::Locks;

/// **What a window says of a chat so that its home may decide a dispatch of its**, as the window's
/// own record has it. A window that says none of it leaves each to a window.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AsAsker {
    /// The folder it works in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    /// Its current run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    /// The grants it runs on in place of its own (#1362).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub held: Option<HeldGrants>,
    /// It runs in the sandbox its start compiled, by both of the window's records.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sandboxed: bool,
    /// It is recorded as started without one, so it may pass that on (#7612).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unsandboxed: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub from_a_phone: bool,
}

const NOT_CHECKED: &str = "purlis's window is not open, and this session host cannot check what a \
     person accepted of this project's policy and dispatch grants, so it starts no chat. Nothing was \
     started: open purlis, then dispatch again.";
const NOT_ALL_TOLD: &str = "purlis's window is not open, and it did not tell this session host all \
     it needs of this project's open chats, so what limits a dispatch cannot be counted. Nothing was \
     started: open purlis, then dispatch again.";
const NEEDS_THE_PERSON: &str = "purlis's window is not open, and this dispatch needs a person's yes, \
     which is asked for there. Nothing was started and nobody was asked: open purlis, then dispatch \
     again.";
const PASSES_IT_ON: &str = "purlis's window is not open. This chat was started without the sandbox, \
     and whether its tasks are is a person's to answer there. Nothing was started and nobody was \
     asked: open purlis, then dispatch again.";
const ON_A_POOL: &str = "purlis's window is not open, and a task that names where it runs, or that \
     would run on a pool, is started from there. Nothing was started: open purlis, then dispatch \
     again.";
const TOKENS_NOT_COUNTED: &str = "purlis's window is not open, and this project limits the tokens a \
     session uses, which are counted there. Nothing was started: open purlis, then dispatch again.";
const SHORT_ON_MEMORY: &str = "this machine is short on memory, and with purlis's window closed no \
     task waits for it. Nothing was started: dispatch again later.";
const SHORT_ON_DISK: &str = "a task's folder goes on a disk that is short on room, and with purlis's \
     window closed no task waits for it. Nothing was started: dispatch again later.";
const MOVED_MEANWHILE: &str = "purlis's window was opened, or this chat went on, as this dispatch was \
     decided. Nothing was started: dispatch again.";
/// What a dispatch every check let through is told, until this home starts it.
const STARTED_BY_A_WINDOW: &str = "purlis's window is not open, and a task is started from there. \
     Nothing was started: open purlis, then dispatch again.";

impl Home {
    /// **The answer to `ask`**, of chat `me`, whose ticket was spent, with no window there. Asked with
    /// nothing held: it reads the project's files, and git.
    pub(super) fn dispatched(
        &self,
        me: &ChatFacts,
        ask: &DispatchAsk,
        board: &dyn Fn() -> Board,
    ) -> Result<Answer, String> {
        self.let_through(me, ask, board)
            .and_then(|()| Err(STARTED_BY_A_WINDOW.to_owned()))
    }

    /// Decides `ask`, or says why nothing starts.
    fn let_through(
        &self,
        me: &ChatFacts,
        ask: &DispatchAsk,
        board: &dyn Fn() -> Board,
    ) -> Result<(), String> {
        let not_told = || NOT_ALL_TOLD.to_owned();
        let as_asker = me.as_asker.as_deref().ok_or_else(not_told)?;
        // The limits, the policy and the grants are all read as only purlis's app can.
        if !crate::enforcement::in_the_app() {
            return Err(NOT_CHECKED.to_owned());
        }
        if ask.runs_on.is_some() {
            return Err(ON_A_POOL.to_owned());
        }
        let asking = as_a_chat(me).ok_or_else(not_told)?;
        let asks = Asks {
            chat: me.chat,
            to: ask.to.as_deref(),
            name: &ask.name,
            brief: &ask.brief,
            profile: ask.profile.as_deref(),
            place: ask.place.as_deref(),
            by: By::Chat,
            moved: None,
            long: ask.long,
        };
        // Read once: what the crossing rule goes by is what its grants are judged by.
        let persona = crate::start::runs_with(&asking, &self.root);
        let who = AskingChat {
            chat: &asking,
            name: &me.name,
            attended: &|| crate::attendance::of_held(me.attendance),
            sandboxed: as_asker.sandboxed,
            runs_with: persona.as_deref(),
            // No chat gives a branch here, so whose one is says nothing.
            config_root: None,
        };
        let open = |id: Option<&str>| {
            let holds = lock(&self.holds);
            let found = holds.chats.values().find(|one| one.id.as_deref() == id);
            found.map(|one| one.chat)
        };
        let ready = dispatchroad::ready(&self.root, &asks, &who, &|to| {
            crate::dispatchrestart::refuse_twice(
                &self.root,
                me.chat,
                &asking.identity,
                to,
                &ask.brief,
                &open,
            )
        })
        .map_err(|not| match not {
            NotReady::Said(why) | NotReady::Crosses { why, .. } => why,
        })?;
        runs_here(&self.root, &ready)?;

        // Decided one at a time, by the chats and the stops as they stand now.
        let _deciding = lock(&self.deciding);
        let now = self.alone_with(me.chat);
        if !now.is_some_and(|now| is_as_it_was(me, &now)) {
            return Err(MOVED_MEANWHILE.to_owned());
        }
        let board = board();
        let here = AtHome {
            home: self,
            me,
            attended: ready.attended,
            persona,
            holds_anothers: asking.held.is_some(),
            sandboxed: as_asker.sandboxed,
            works_in: ready.works_in.as_deref(),
            open: self.every_open(&board)?,
            board,
            tokens_asked: std::cell::Cell::new(false),
        };
        let asked = dispatchroad::decided(&self.root, &asks, &ready, &here);
        // Read where the project limits them, and not known here: whatever was decided without them.
        if here.tokens_asked.get() {
            return Err(TOKENS_NOT_COUNTED.to_owned());
        }
        let asked = asked.map_err(|not| match not {
            NotLet::Said(why) => why,
            NotLet::Decided { why, .. } => dispatchroad::said_to_the_chat(&why, asks.mode()),
        })?;
        here.is_granted(&asked)?;
        self.passes_nothing_on(as_asker)?;
        if dispatchdecision::waits(By::Chat, crate::memorypressure::read()).is_some() {
            return Err(SHORT_ON_MEMORY.to_owned());
        }
        self.has_room_for(ready.named_for.as_ref())
    }

    /// Every open chat, as a dispatch counts them. Refused where one was not told whole, is still
    /// starting, or was started by this home and no window told of it since, or where one runs by `board`
    /// that nobody told of: whose it is and what it does are not known here.
    fn every_open(&self, board: &Board) -> Result<Vec<(u32, Chat)>, String> {
        // Read first, with nothing held: one started meanwhile is not told of either.
        let at_home = homechats::open_at_home(&self.root).map_err(|_| NOT_ALL_TOLD.to_owned())?;
        let holds = lock(&self.holds);
        let is_told = |id: &str| {
            let mut told = holds.chats.values();
            told.any(|one| one.id.as_deref() == Some(id))
        };
        let runs_untold = board.kept().chats().any(|chat| {
            !holds.chats.contains_key(&chat)
                && !matches!(board.state(chat), State::Done | State::Failed)
        });
        if runs_untold || !holds.tells_every_chat() || !at_home.iter().all(|one| is_told(&one.id)) {
            return Err(NOT_ALL_TOLD.to_owned());
        }
        holds
            .chats
            .values()
            .map(|one| Some((one.chat, as_a_chat(one)?)))
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| NOT_ALL_TOLD.to_owned())
    }

    /// **A chat started without the sandbox may pass that on to its tasks** (#7612), by an answer its
    /// window asks for and keeps: refused, unless what is held here says that none would.
    fn passes_nothing_on(&self, me: &AsAsker) -> Result<(), String> {
        let may = me.unsandboxed && !me.from_a_phone;
        let held =
            || crate::sandbox::passon::held_by_policy(&self.root, &Locks::of(&self.root)).is_some();
        if may && !held() {
            return Err(PASSES_IT_ON.to_owned());
        }
        Ok(())
    }

    /// **The disk its folder would be cut on** (#8208): its window has a task wait below the floor, and
    /// behind the ones that wait already.
    fn has_room_for(&self, named_for: Option<&NamedFor>) -> Result<(), String> {
        let Some((id, repo, _, task)) = named_for else {
            return Ok(());
        };
        let room = diskwait::reads_at(&self.root, repo, task, id)
            .and_then(|at| crate::measure::volume::free(&at).ok())
            .map(|(free, size)| diskwait::Room {
                device: 0,
                free,
                size,
            });
        if crate::sweep::tasks_wait_for_disk() && room.is_some_and(is_short) {
            return Err(SHORT_ON_DISK.to_owned());
        }
        Ok(())
    }
}

/// Whether a task might wait for the disk `room` was read of. One of another project may wait there,
/// which this home does not hear of: so it is short until the first that waits would start.
pub(super) fn is_short(room: diskwait::Room) -> bool {
    room.size > 0 && !diskwait::resumes(room, &crate::sweep::Limits::default())
}

/// **Only a task that every level has run on this machine is the home's to start** (#4536): as the
/// person's own settings say, which are refused where they do not read.
fn runs_here(root: &Path, ready: &Ready) -> Result<(), String> {
    let Some(workspace) = ready.works_in.as_deref() else {
        return Ok(());
    };
    if is_on_this_machine(
        crate::sandbox::local::config_home().as_deref(),
        root,
        workspace,
    ) {
        Ok(())
    } else {
        Err(ON_A_POOL.to_owned())
    }
}

/// Whether a task in `workspace` runs on this machine, by the person's own settings in `config`. Where
/// there are none to read, or they do not read, that is not known, and it is not.
pub(super) fn is_on_this_machine(config: Option<&Path>, root: &Path, workspace: &str) -> bool {
    config.is_some_and(|config| {
        let kept = crate::machine::read(config);
        kept.unreadable.is_none() && kept.store.chat_place(root, workspace, None).pool.is_none()
    })
}

/// Whether chat `was` is still the run its dispatch was read for, held to no less.
fn is_as_it_was(was: &ChatFacts, now: &ChatFacts) -> bool {
    was.id == now.id
        && was.from == now.from
        && was.as_asker == now.as_asker
        && was.attendance == now.attendance
}

/// Chat `one`, as the record a dispatch is decided over has it; none where its window did not say
/// enough of it.
fn as_a_chat(one: &ChatFacts) -> Option<Chat> {
    let said = one.as_asker.as_deref()?;
    Some(Chat {
        name: one.chat.to_string(),
        label: Some(one.name.clone()),
        cwd: said.cwd.clone(),
        profile: said.profile.clone(),
        persona: one.persona.clone(),
        number: Some(one.chat),
        from: one.from.clone(),
        held: said.held.clone(),
        from_a_phone: said.from_a_phone,
        identity: Identity {
            id: one.id.clone(),
            run: said.run.clone(),
            ..Identity::default()
        },
        ..Chat::default()
    })
}

/// What the home answers as a dispatch of chat `me` is decided.
struct AtHome<'a> {
    home: &'a Home,
    me: &'a ChatFacts,
    attended: Attendance,
    /// Whose authority it runs with ([`crate::start::runs_with`]).
    persona: Option<String>,
    holds_anothers: bool,
    sandboxed: bool,
    works_in: Option<&'a str>,
    open: Vec<(u32, Chat)>,
    board: Board,
    /// The tokens of its session were asked for, which this home does not know.
    tokens_asked: std::cell::Cell<bool>,
}

impl AtHome<'_> {
    fn has_ended(&self, chat: u32) -> bool {
        matches!(self.board.state(chat), State::Done | State::Failed)
    }

    /// What a chat nobody is at is answered of the grants that stand, for persona `to`, before the
    /// project's policy runs it, and how it does.
    fn standing(
        &self,
        to: &str,
    ) -> Result<(dispatchunattended::Answer, crate::enforcement::Mode), String> {
        let root = &self.home.root;
        let runs = Runs {
            persona: self.persona.as_deref(),
            policy: crate::reopen::chain_floor(self.me.from.as_ref()),
            holds_anothers: self.holds_anothers,
            sandboxed: self.sandboxed,
        };
        dispatchstanding::standing(root, &Locks::of(root), runs, to, self.works_in)
    }

    /// **Whether the grants that stand let `asked` through**, with no grant of one chat among them:
    /// those are its window's.
    fn is_granted(&self, asked: &Asked) -> Result<(), String> {
        let root = &self.home.root;
        let Some(to) = asked.to.as_deref() else {
            return match asked.decision {
                Decision::Start => Ok(()),
                _ => Err(NEEDS_THE_PERSON.to_owned()),
            };
        };
        let persona = self.persona.as_deref();
        // First, as its window does before it reads a grant: a persona that is gone is marked, so that
        // another one under its name does not get what it was allowed.
        let returned = crate::dispatchdormant::judged_with_no_window(root)
            .map_err(|_| NOT_CHECKED.to_owned())?;
        let its_own = persona.filter(|_| !self.holds_anothers);
        if let Some(gone) = dispatchstanding::no_persona_now(root, its_own, to) {
            return Err(gone);
        }
        // A name that is another persona's now: its grants are set aside by the window, which says so
        // in the event log.
        let is_of_the_pair = |name: &String| name == to || Some(name.as_str()) == persona;
        if returned.iter().any(is_of_the_pair) && persona != Some(to) {
            return Err(NEEDS_THE_PERSON.to_owned());
        }
        match self.attended {
            Attendance::Attended => match asked.decision {
                Decision::Start => self.is_covered(to),
                _ => Err(NEEDS_THE_PERSON.to_owned()),
            },
            Attendance::Unattended => {
                let (answer, mode) = self.standing(to)?;
                let id = self.me.id.as_deref();
                match dispatchunattended::as_the_policy_runs_for(root, id, answer, mode) {
                    dispatchunattended::Answer::Covered => Ok(()),
                    dispatchunattended::Answer::Locked(why) => {
                        Err(dispatchdecision::Refused::Locked(why).say())
                    }
                    dispatchunattended::Answer::Refused(why) => Err(why.say()),
                }
            }
        }
    }
}

impl AtHome<'_> {
    /// **Whether the grants that stand cover persona `to`, for a chat a person is at**: judged as its
    /// window judges it before it starts anything, whatever the policy enforces. A policy that is off
    /// or only logs lets the decision through, and the window asks the person all the same.
    fn is_covered(&self, to: &str) -> Result<(), String> {
        let persona = self.persona.as_deref();
        let locks = Locks::of(&self.home.root);
        let grants = dispatchroad::Holder::grants(self);
        match dispatchgrant::covers(persona, to, &grants, &locks) {
            Covers::Covered => Ok(()),
            Covers::NeedsGrant | Covers::Unread => Err(NEEDS_THE_PERSON.to_owned()),
            Covers::Locked(why) => Err(dispatchdecision::Refused::Locked(why).say()),
            Covers::Never => Err(dispatchgrant::never_said(persona.unwrap_or_default(), to)),
            Covers::NeverAbove(above) => Err(dispatchgrant::never_above_said(&above, to)),
            Covers::Denied(deny) => Err(dispatchgrant::denied_said(to, deny)),
            Covers::NeversUnaccepted => Err(dispatchgrant::unread_unaccepted_said(to)),
        }
    }
}

impl dispatchroad::Holder for AtHome<'_> {
    fn same_name_open(&self, name: &str) -> Option<String> {
        let now = std::time::SystemTime::now();
        let holds = lock(&self.home.holds);
        let tasks: Vec<_> = holds
            .chats
            .values()
            .filter_map(|one| {
                let from = one.from.as_ref()?;
                if from.chat != self.me.chat || one.chat == from.chat || from.mode != Mode::Task {
                    return None;
                }
                let stands = Stands::on(&self.board, one.chat);
                let asks = one.asks_open || self.board.asking(one.chat);
                let standing =
                    dispatchdecision::standing(from.report, self.has_ended(one.chat), asks);
                Some((one, standing, liveness(one, Some(stands), now)))
            })
            .collect();
        dispatchdecision::same_name_open(
            name,
            tasks
                .iter()
                .map(|(one, standing, live)| (one.chat, one.name.as_str(), *standing, Some(live))),
        )
    }

    fn starts_nothing(&self) -> Option<String> {
        #[cfg(unix)]
        return self.home.refuses_a_start_by(self.me.chat);
        #[cfg(not(unix))]
        None
    }

    fn grants(&self) -> InForce {
        InForce::read(&self.home.root, Vec::new()).for_task_in(self.works_in)
    }

    fn over(&self, decide: &mut dispatchroad::Decide<'_>) {
        let open: Vec<(u32, &Chat)> = self
            .open
            .iter()
            .map(|(number, chat)| (*number, chat))
            .collect();
        // One that waits on its request counts too: whether a tell woke it is its window's to know.
        decide(&open, &|chat| !self.has_ended(chat));
    }

    fn session_tokens(&self, _open: &[(u32, &Chat)]) -> u64 {
        self.tokens_asked.set(true);
        u64::MAX
    }

    fn says_unsandboxed(&self, to: &str) -> Option<String> {
        // It decides nothing, so it logs nothing.
        let (answer, mode) = self.standing(to).ok()?;
        match dispatchunattended::as_the_policy_runs(answer, mode) {
            dispatchunattended::Answer::Refused(why @ Refusal::Unsandboxed(_)) => Some(why.say()),
            _ => None,
        }
    }
}
