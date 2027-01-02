// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A dispatch, from its ask to its decision** (#2226): the one order its questions are asked in,
//! whoever holds the asking chat, its window or its project's home.
//!
//! [`ready`] asks what needs no lock and may read files and run git: what the dispatch says, where it
//! works, the profile it starts on, the whole first message, and whether a chat nobody is at may
//! cross into another workspace. [`decided`] asks the rest against the chats as they stand, and is
//! called with nothing else able to start one meanwhile. What a grant answers, and what waits on the
//! person, is asked by the holder after it: the two are not told the same grants.

use std::path::{Path, PathBuf};

use crate::active::Place;
use crate::dispatchdecision::{self, Asked, By, Counted, Decision, Mode, Moment, Refused};
use crate::dispatchgrant::InForce;
use crate::dispatchplace::{self, Ground};
use crate::dispatchunattended::{self, Attendance};
use crate::personaprofile::{self, Chosen};
use crate::reopen::Chat;
use crate::{dispatchrecord, handoff, start};

/// What a handoff's request says beyond a task's ([`crate::hookwire::OpenChat`]): where the work
/// moves to, and the message the command stamped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Moved {
    /// The workspace the work moves to, where the new chat stands for life.
    pub workspace: String,
    /// The vision of that workspace, where this handoff creates it (`--create --vision`).
    pub create_vision: Option<String>,
    /// The whole first message as the command stamped it: the stamp line, a blank line, the
    /// brief. The stamp is checked and the asking chat's shown name written into it.
    pub message: String,
}

/// What a dispatch asks for: the request's own words, and who says them.
#[derive(Debug, Clone, Copy)]
pub struct Asks<'a> {
    /// The asking chat, by its number.
    pub chat: u32,
    /// The persona named, or none for the asking chat's own.
    pub to: Option<&'a str>,
    /// The task's name. A handoff may give none, which is the empty string here.
    pub name: &'a str,
    pub brief: &'a str,
    /// The profile asked for, or none.
    pub profile: Option<&'a str>,
    /// Where the new chat is to work, as it was asked (`--in`, #1453).
    pub place: Option<&'a str>,
    pub by: By,
    /// What a handoff adds, or none for a task.
    pub moved: Option<&'a Moved>,
    /// A chat's own long-running task (#3905).
    pub long: bool,
}

impl Asks<'_> {
    /// Which mode this dispatch is.
    pub fn mode(&self) -> Mode {
        match self.moved {
            Some(_) => Mode::Handoff,
            None => Mode::Task,
        }
    }
}

/// **The asking chat, as whoever holds it recorded it**: never as the request says.
#[derive(Clone, Copy)]
pub struct AskingChat<'a> {
    pub chat: &'a Chat,
    /// Its name as the person sees it, which the new chat is told.
    pub name: &'a str,
    /// Whether a person is at it: asked once, as [`ready`] first goes by it ([`Ready::attended`]).
    pub attended: &'a dyn Fn() -> Attendance,
    /// Whether it was started inside a sandbox.
    pub sandboxed: bool,
    /// The persona whose grants it runs with ([`start::runs_with`]), as its holder read it once: what the
    /// crossing rule goes by is what its grants are then judged by.
    pub runs_with: Option<&'a str>,
    /// The folder of this machine's record of who pushed which branch, where there is one: what says
    /// whose the branch its task is to stand on is.
    pub config_root: Option<&'a Path>,
}

/// What a handoff's request says, read and held to its rules before anything is decided.
#[derive(Debug, Clone)]
pub struct Moving {
    /// The folder the new chat stands in: the workspace's, which exists or is about to.
    pub dir: PathBuf,
    /// Where the stamp says the handoff left from, which the new chat's record keeps.
    pub left_from: Place,
}

/// The profile a dispatched chat starts on, or why none, with the one read of the project's
/// profiles it was chosen from, which is the read the chat is then started from.
pub struct On {
    pub chosen: Result<Chosen, personaprofile::Refused>,
    pub declared: crate::harness_declaration::Declarations,
    pub launch: (crate::profiles::ProfileSet, crate::profiles::IgnoreCheck),
}

/// For a folder of the new chat's own: the dispatch's id, the clone, the folder's name and the
/// task's.
pub type NamedFor = (String, dispatchplace::Repo, String, String);

/// **A dispatch that may be decided**: all that was read and written for it before.
pub struct Ready {
    /// Whether a person was at the asking chat: what all of the dispatch is decided by.
    pub attended: Attendance,
    /// The persona that asks and the one the new chat runs as.
    pub pair: dispatchdecision::Pair,
    /// The persona a new chat adopts by default.
    pub default: Option<String>,
    pub label: Option<String>,
    /// The workspace the asking chat works in; none at the project's root.
    pub workspace: Option<String>,
    pub moving: Option<Moving>,
    /// The workspace a handoff moves into, by its folder's own name where it is there.
    pub moves_into: Option<String>,
    pub ground: Ground,
    pub named_for: Option<NamedFor>,
    pub on: On,
    /// What the new chat's first message is.
    pub message: String,
    pub note: Option<String>,
    /// Whether a worktree task is told that it can't commit there (#1055).
    pub sandboxed: bool,
    /// Where the task works (#1505); none at the project's root.
    pub works_in: Option<String>,
    /// [`crossing_stands_aside`], for this dispatch.
    pub unsandboxed_to_another: bool,
}

impl Ready {
    /// The workspace the dispatch itself names, moves into or cuts its worktree in.
    pub fn names_a_workspace(&self) -> Option<&str> {
        self.moves_into.as_deref().or(self.ground.workspace())
    }
}

/// Why a dispatch is not ready to be decided.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotReady {
    /// The sentence for whoever asked.
    Said(String),
    /// **A chat nobody is at would cross into `workspace`** with no grant that carries it there
    /// (D-1453-16): `why` says so, and it is kept for the person to read afterwards.
    Crosses {
        why: String,
        workspace: String,
        to: Option<String>,
    },
}

impl From<String> for NotReady {
    fn from(why: String) -> Self {
        Self::Said(why)
    }
}

/// What the handoff `moved` asks of the project at `root`, for the chat `from`, or why it
/// cannot be opened in a sentence the asker prints.
///
/// The order is `charter/commands_handoff.py`'s after its frame check, and every question
/// here is asked before anything is decided or written: the stamp, the place it left from,
/// the workspace it names. **Nothing is created here**: a handoff that waits on the person
/// creates its workspace when they allow it, and never before.
pub fn moving(root: &Path, from: u32, moved: &Moved) -> Result<Moving, String> {
    use crate::wscmd;

    let Some(stamp) = handoff::stamped(&moved.message).filter(|read| read.chat == from.to_string())
    else {
        return Err(format!(
            "the first message does not open with the stamp of a handoff from chat {from}, \
             and a chat the app opens on request always says where it came from"
        ));
    };
    // A workspace's name, or the plane root (SI-1b): a chat at the root is in no workspace,
    // and its stamp says so rather than naming the one the ladder would have picked.
    let Some(left_from) = stamp.place() else {
        return Err(format!(
            "the stamp names '{}' as the workspace the handoff left from, which cannot be one",
            crate::shown::short(stamp.workspace)
        ));
    };
    let ws = moved.workspace.as_str();
    let dir = wscmd::workspace_dir(root, ws)
        .ok_or_else(|| format!("'{}' cannot name a workspace", crate::shown::short(ws)))?;
    match moved.create_vision {
        Some(_) if wscmd::workspace_dir_exists(root, ws) => {
            return Err(format!("workspace '{ws}' already exists"));
        }
        None if !dir.is_dir() => {
            return Err(format!(
                "workspace '{ws}' has no directory to open a chat in"
            ));
        }
        _ => {}
    }
    Ok(Moving { dir, left_from })
}

/// **The profile a chat dispatched to `persona` starts on**, a handoff or a task (#1445): the
/// one the asking chat `named` in its dispatch, else the persona's own where its definition
/// names one, else `asking`, the profile of the chat that asked as its holder recorded it. Held
/// to the profiles the project offers on this machine, approved
/// ([`personaprofile::for_dispatch`]). A persona's own profile this machine does
/// not offer falls back to `asking`, and the answer says so (D-1445-8).
pub fn profile_for(
    root: &Path,
    asking: Option<&str>,
    persona: Option<&str>,
    named: Option<&str>,
) -> On {
    let declared = crate::harness_declaration::read(root);
    let launch = crate::profiles::for_launch_in(root, &declared);
    let chosen = personaprofile::for_dispatch(
        &persona
            .map(|who| personaprofile::named_by(root, who))
            .unwrap_or_default(),
        asking,
        named.map(str::trim).filter(|named| !named.is_empty()),
        &personaprofile::offers_of(root, &launch.0, &declared),
    );
    On {
        chosen,
        declared,
        launch,
    }
}

/// **Why no chat is started on the profile `chosen`**, where its own command switches the
/// harness's permission prompts off ([`dispatchunattended::bypass_refusal`]), in
/// the words for whoever named it. `persona` is the persona the new chat runs as. A handoff
/// and a task are held to it alike, as `[policy] mode` runs for the project at `root` (Q308b).
pub fn asks_nobody(root: &Path, on: &On, chosen: &Chosen, persona: Option<&str>) -> Option<String> {
    use crate::dispatchunattended::{NamedBy, bypass_refusal_in};
    use crate::personaprofile::Who;
    let profile = on.launch.0.get(&chosen.profile)?;
    let by = match chosen.by {
        Who::Asker => NamedBy::TheDispatch,
        Who::Persona | Who::PersonaModel => NamedBy::ThePersona(persona.unwrap_or_default()),
        Who::AskingChat => NamedBy::TheAskingChat,
    };
    bypass_refusal_in(root, None, &profile.name, &profile.command, by)
}

/// **Whether the crossing rule stands aside for a chat started with no sandbox** (#1543): it
/// dispatches to no other persona whatever the grants say, and is told that first. `to` is the
/// persona asked for and `runs_with` the one the asking chat runs with
/// ([`dispatchunattended::answer_of`]). The same comparison that refusal makes,
/// so the rule never stands aside for a dispatch the refusal would let through.
///
/// **Only where no seal keeps a grant out of the chat's reach** (ticket T1.1-73): where one
/// does ([`dispatchunattended::sealed_here`]), a sealed grant covers such a chat, so the
/// refusal does not answer and the crossing rule holds as for a sandboxed chat.
pub fn crossing_stands_aside(to: Option<&str>, runs_with: Option<&str>, sandboxed: bool) -> bool {
    !sandboxed && !dispatchunattended::sealed_here() && to.is_some_and(|to| runs_with != Some(to))
}

/// **Reads and writes all that `asks` needs before it is decided**, or says why it is not to be.
/// `twice` refuses a brief the asking chat already dispatched to a persona before its run began
/// (#1513), from its holder's records.
///
/// Nothing is created. It settles this machine's acceptances of the project's grants (#1506), so it
/// may run git: never under a lock a dispatch is decided under.
pub fn ready(
    root: &Path,
    asks: &Asks<'_>,
    who: &AskingChat<'_>,
    twice: &dyn Fn(Option<&str>) -> Result<(), String>,
) -> Result<Ready, NotReady> {
    let asking = who.chat;
    // What a handoff's request says, held to its rules before anything else is asked.
    let moving = asks
        .moved
        .map(|moved| moving(root, asks.chat, moved))
        .transpose()?;
    // Held to its own rule. The command asked already; asked again because the request is
    // what arrived here, and this name is drawn in a tree and on purlis's own lines. A task
    // needs one; a handoff may go without, and its chat is then called by its number.
    let label = match asks.moved {
        None => Some(dispatchdecision::task_name(asks.name)?),
        Some(_) => crate::reopen::label(asks.name)?,
    };
    // Where the asking chat works, from its holder's record of it: what the stamp says, and
    // where the report goes when that chat is gone.
    let workspace = asking
        .cwd
        .as_deref()
        .and_then(|cwd| crate::active::workspace_of_tree(root, cwd));
    let place = workspace.clone().map_or(Place::PlaneRoot, Place::Workspace);
    // The persona a new chat adopts by default, which a chat that names none runs as.
    let default = start::persona_for_a_new_chat(root);
    let pair = dispatchdecision::pair_of(asking, asks.to, default.as_deref());
    let ground = ground_of(root, asks, asking, pair.to.as_deref())?;
    // A worktree's folder and branch are named for the dispatch, so its record's id is minted
    // now and the record is opened under it once the chat has started.
    // A task has a name; a handoff may give none, and its branch is then called `handoff`.
    let named_for = match &ground {
        Ground::Worktree(repo) => {
            let id = dispatchrecord::mint();
            let task = label.clone().unwrap_or_else(|| "handoff".to_owned());
            let piece = dispatchplace::piece_name(&task, &id);
            Some((id, repo.clone(), piece, task))
        }
        _ => None,
    };
    // **A handoff is held to the limits of the workspace it moves into, as a task sent into
    // one is** (D-T61-7, D-1453-17): they are the project's own configuration, and a handoff
    // has always named a workspace. By the name the folder itself has, where it is there, so
    // a spelling that differs only in case reads the same limits; one a handoff is about to
    // create is read by the name it gives.
    let moves_into = asks.moved.map(|moved| {
        dispatchplace::workspace_folder(root, &moved.workspace)
            .map_or_else(|_| moved.workspace.clone(), |(name, _)| name)
    });
    // **The profile**: the one the dispatch names, else the persona's own, else the asking
    // chat's (#1445). Chosen before the decision, which refuses where there is none, and kept
    // with the read it was chosen from, which is the read the chat is then started from.
    let on = profile_for(
        root,
        asking.profile.as_deref(),
        pair.to.as_deref(),
        asks.profile,
    );
    // Where the persona's own profile is not offered on this machine, the chat runs on the
    // asking chat's: it is told so under its stamp, and the asking chat in the answer.
    let note = on.chosen.as_ref().ok().and_then(|chosen| chosen.note());
    // **Where it starts sandboxed it is told it cannot commit in its worktree** (#1055): a
    // worktree's git data is outside the folder it may write. Read only for a worktree task,
    // which is the one it changes anything for.
    let sandboxed = named_for.is_some() && dispatchplace::starts_sandboxed(root);
    let told = told_under_the_stamp(
        (root, who.config_root),
        asks,
        named_for.as_ref(),
        &ground,
        workspace.as_deref(),
        sandboxed,
    );
    let message = first_message(asks, who.name, &place, note.as_deref(), &told);
    // The command measured this already, with a name standing in for the one written here;
    // measured again because these bytes are about to become a harness's argv.
    if let Some(bad) = handoff::bad_message(&message) {
        return Err(bad.say().into());
    }
    // **A brief is not dispatched a second time across a restart** (#1513): a chat started
    // again since it dispatched a task, which sends the same brief to the same persona while
    // that task still works, is told it is running.
    if asks.by == By::Chat && asks.moved.is_none() {
        twice(pair.to.as_deref())?;
    }
    // **A chat nobody is at makes no workspace** (D-1444-13): its handoff goes into one that
    // exists. Said before anything is decided, and nothing is created.
    let attended = (who.attended)();
    if matches!(attended, Attendance::Unattended)
        && asks
            .moved
            .is_some_and(|moved| moved.create_vision.is_some())
    {
        return Err(dispatchunattended::NO_WORKSPACE_IS_MADE.to_owned().into());
    }
    // **Where the task works** (#1505): the workspace a handoff moves into, else the one the
    // dispatch names or cuts its worktree in, else the asking chat's own; none at the
    // project's root. Each from its holder's own record, and it is where the chat is then
    // started, so a grant limited to one workspace is judged against where the work runs.
    let works_in = crate::dispatchwithin::works_in(
        moves_into.as_deref(),
        ground.workspace(),
        workspace.as_deref(),
    )
    .map(str::to_owned);
    // **Before the lock the dispatch is decided under** (#1506): this machine's acceptances
    // of the project's grants are settled against git's history here, where a slow history
    // holds nothing else. Under the lock the grants in force are read by this settling's
    // verdict, and no git runs. One settling per project at a time: asks that arrive
    // together share one.
    crate::dispatcharrival::settle(root);
    // **A chat started with no sandbox is told that first** (#1543): it dispatches
    // to no other persona whatever the grants say (`dispatchunattended`, said in the decision),
    // so the crossing's sentence, which says a grant naming the pair would carry it,
    // would send it after a grant that carries nothing. The crossing rule still answers for
    // its own persona, which needs no sandbox.
    //
    // **"Another persona" is what that refusal itself compares** (`dispatchunattended`'s
    // `answer_of`): the target against the persona the asking chat runs with. Never a second read
    // of the project's default persona, which could differ from the one the refusal goes by and
    // let a dispatch the refusal reads as to its own persona past the crossing rule.
    let unsandboxed_to_another =
        crossing_stands_aside(pair.to.as_deref(), who.runs_with, who.sandboxed);
    let ready = Ready {
        attended,
        pair,
        default,
        label,
        workspace,
        moving,
        moves_into,
        ground,
        named_for,
        on,
        message,
        note,
        sandboxed,
        works_in,
        unsandboxed_to_another,
    };
    match crosses_with_nobody_there(root, asks, &ready) {
        Some(crosses) => Err(crosses),
        None => Ok(ready),
    }
}

/// **Where it works** (#1453): the word the dispatch gave, else the persona's own default,
/// against its holder's record of where the asking chat stands. Every question that needs no
/// git, asked before anything is decided. A refused place is said to whoever asked, in their
/// words: a chat reads of `--in`, the person of the choice they made in the dialog.
///
/// **A handoff's workspace is the one it names** (D-T61-2): where its work moves is its own
/// word, checked by [`moving`], and it is given no `--in`. Its persona's default worktree
/// is cut there (#1472). The rule for a chat nobody is at that crosses workspaces is a
/// task's (D-1453-16): a handoff's own is ruling V99f's.
fn ground_of(
    root: &Path,
    asks: &Asks<'_>,
    asking: &Chat,
    to: Option<&str>,
) -> Result<Ground, String> {
    if let Some(moved) = asks.moved {
        return Ok(dispatchplace::ground_of_a_handoff(
            root,
            &moved.workspace,
            to,
            asking.cwd.as_deref(),
        ));
    }
    dispatchplace::asked(asks.place)
        .and_then(|asked| dispatchplace::ground(root, asked, to, asking.cwd.as_deref()))
        .map_err(|refused| match asks.by {
            By::Chat => refused.say(),
            By::Person => refused.in_window(),
        })
}

/// What purlis tells the new chat under its stamp, a line each.
fn told_under_the_stamp(
    (root, config_root): (&Path, Option<&Path>),
    asks: &Asks<'_>,
    named_for: Option<&NamedFor>,
    ground: &Ground,
    workspace: Option<&str>,
    sandboxed: bool,
) -> Vec<String> {
    // A chat given a worktree is told the branch it is on and that only the person merges
    // it, in purlis's own line under its stamp.
    let mut told: Vec<String> = named_for
        .iter()
        .map(|(_, repo, piece, _)| match (asks.moved, &repo.on) {
            (None, Some(branch)) => dispatchplace::told_on_a_branch(
                &repo.repo,
                branch,
                sandboxed,
                crate::forge::branchfree::waits_for_a_give(root, config_root, repo, branch),
            ),
            (None, None) => dispatchplace::told_the_chat(&repo.repo, piece, sandboxed),
            (Some(_), _) => dispatchplace::told_the_handed_off_chat(&repo.repo, piece, sandboxed),
        })
        .collect();
    // And one started in another workspace than its asker's is told which is its own: the
    // stamp names the asking chat's (D-1453-28).
    if asks.moved.is_none()
        && let Some(name) = ground.workspace()
        && workspace != Some(name)
    {
        told.push(dispatchplace::told_of_its_workspace(name, workspace));
    }
    // A long-running task is told what is different about its report (#3905), in purlis's
    // own line under its stamp.
    if asks.long {
        told.push(handoff::LONG_RUNNING_NOTE.to_owned());
    }
    told
}

/// The new chat's whole first message.
///
/// Who asked is the one thing it says differently on the roads: a chat's
/// brief is a request from that chat, and the person's is what they typed (#1438). A
/// handoff's is the command's own stamp, with the asking chat named the way the person
/// sees it; where it works is the workspace that stamp's command named, so it has no line
/// of `told` (D-T61-2).
fn first_message(
    asks: &Asks<'_>,
    asker: &str,
    place: &Place,
    note: Option<&str>,
    told: &[String],
) -> String {
    let when = jiff::Zoned::now().datetime();
    match (asks.moved, asks.by) {
        (Some(moved), _) => told.iter().fold(
            handoff::delivered_noting(&moved.message, asker, note)
                .expect("the stamp was read a moment ago"),
            |message, line| dispatchplace::under_the_stamp(&message, line),
        ),
        (None, By::Chat) => {
            handoff::task_message_telling(asker, place, when, asks.brief, note, told)
        }
        (None, By::Person) => {
            handoff::person_task_message_telling(asker, place, when, asks.brief, note, told)
        }
    }
}

/// **A chat nobody is at crosses into another workspace only under a grant that already
/// stands** (D-1453-16): the person's on this machine or the project's acknowledged one,
/// read here with no grant of one chat. Its own persona's rule does not carry it across:
/// with nobody to see it, a chat confined to one workspace is not let into another on that
/// rule alone. The person dispatching from its tab is at it.
///
/// **A handoff that moves the work into another workspace as another persona crosses
/// too**, under the same rule (ADR 0090 items 4 and 13): "any persona" carries a handoff no
/// further than it carries a task. A handoff to the chat's own persona keeps its own rule
/// (it goes into a workspace that exists). Refused, the crossing is kept for the person to
/// read afterwards, as a refusal for lack of a grant is.
fn crosses_with_nobody_there(root: &Path, asks: &Asks<'_>, ready: &Ready) -> Option<NotReady> {
    let pair = &ready.pair;
    let to_another = pair.to.is_some() && pair.to != pair.asking;
    let into = match (asks.moved, &ready.ground) {
        (None, Ground::Workspace { name, .. }) => Some(name.as_str()),
        // A branch cut in another workspace is a crossing too (#1472).
        (None, Ground::Worktree(repo)) => Some(repo.workspace.as_str()),
        (Some(_), _) if to_another => ready.moves_into.as_deref(),
        _ => None,
    }?;
    if !matches!(ready.attended, Attendance::Unattended)
        || asks.by != By::Chat
        || ready.workspace.as_deref() == Some(into)
        || ready.unsandboxed_to_another
    {
        return None;
    }
    let standing = InForce::read(root, Vec::new());
    let refused =
        dispatchplace::nobody_to_ask(pair.asking.as_deref(), pair.to.as_deref(), &standing, into)?;
    Some(NotReady::Crosses {
        why: refused.say(),
        workspace: into.to_owned(),
        to: pair.to.clone(),
    })
}

/// What a decision over the chats is asked with: every chat open or about to start, by its number for
/// each, and whether a number's program is running or about to.
pub type Decide<'a> = dyn FnMut(&[(u32, &Chat)], &dyn Fn(u32) -> bool) + 'a;

/// **What whoever holds the asking chat answers as a dispatch is decided**, with nothing else able to
/// start one meanwhile.
pub trait Holder {
    /// Why no second task called `name` is started while one of this chat's is open (#3788).
    fn same_name_open(&self, name: &str) -> Option<String>;
    /// Why the asking chat starts nothing now: the person is stopping it, or one above it (#1448).
    fn starts_nothing(&self) -> Option<String>;
    /// The dispatch grants in force for the asking chat. One nobody is at has no grant of one chat
    /// read for it.
    fn grants(&self) -> InForce;
    /// Hands `decide` the chats as they stand ([`Decide`]).
    fn over(&self, decide: &mut Decide<'_>);
    /// The tokens the asking chat's session has used ([`Moment::session_tokens`]).
    fn session_tokens(&self, open: &[(u32, &Chat)]) -> u64;
    /// The answer an unattended chat's ask gets of the grants alone, where that is that it runs with
    /// no sandbox ([`dispatchunattended::Refusal::Unsandboxed`]): said in place of a limit (#1543).
    fn says_unsandboxed(&self, to: &str) -> Option<String>;
    /// The dispatch was let past every limit: a slot is free for it.
    fn let_past_the_limits(&self) {}
}

/// Why a dispatch that was ready is not let through.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotLet {
    /// The sentence for whoever asked.
    Said(String),
    /// The decision's own, for the persona it was decided for.
    Decided { why: Refused, to: Option<String> },
}

impl From<String> for NotLet {
    fn from(why: String) -> Self {
        Self::Said(why)
    }
}

/// Which of the asking chat's own count toward its running-per-chat limit. For a chat nobody is at,
/// a handoff does as a task does (D-1444-13): nothing else bounds what it opens.
pub fn counted_for(attended: Attendance) -> Counted {
    match attended {
        Attendance::Attended => Counted::Tasks,
        Attendance::Unattended => Counted::HandoffsToo,
    }
}

/// **Decides `asks`**, which is `ready`, or says why it starts nothing. What it answers is never
/// [`Decision::Refused`]: started, or in need of a grant, which the holder asks for next.
pub fn decided(
    root: &Path,
    asks: &Asks<'_>,
    ready: &Ready,
    holder: &dyn Holder,
) -> Result<Asked, NotLet> {
    // **Nor under the name of a task of this chat's still open** (#3788): a parent that
    // lost track of a task it unblocked is told the task's number and state, and what to do
    // with it. One let through and still starting counts (#3795).
    if let (By::Chat, None, Some(name)) = (asks.by, asks.moved, ready.label.as_deref())
        && let Some(why) = holder.same_name_open(name)
    {
        return Err(why.into());
    }
    // A chat the person is stopping, or one below it, starts no chat (#1448): part of the
    // decision. **A chat's own ask.** The person asking from that chat's tab is not that chat
    // starting one, and may still ask (D-T59-j4).
    if asks.by == By::Chat
        && let Some(why) = holder.starts_nothing()
    {
        return Err(why.into());
    }
    // What the decision reads of grants only orders its answer: a limit before a question
    // to the person.
    let grants = holder.grants();
    let mut asked = None;
    holder.over(&mut |open, working| {
        asked = Some(dispatchdecision::asked_by_a_chat(
            root,
            asks.chat,
            asks.to,
            &Moment {
                open,
                working,
                default: ready.default.as_deref(),
                grants: &grants,
                profile: ready.on.chosen.as_ref().err(),
                by: asks.by,
                mode: asks.mode(),
                counted: counted_for(ready.attended),
                works_in: ready.names_a_workspace(),
                // Read only where a token limit is set, from where no sandboxed chat can
                // write (#1457).
                session_tokens: &|| holder.session_tokens(open),
            },
        ));
    });
    let asked = asked.ok_or_else(|| Refused::NotOpen(asks.chat).say())?;
    if let Decision::Refused(why) = &asked.decision {
        // **No sandbox is said before a limit** (#1543 l3): a chat nobody is at, started
        // with no sandbox, that asks for another persona is refused that whatever the
        // limits say, so a limit's sentence (wait for a slot) would send it after a slot
        // that carries nothing. Only where the grants' own answer is that refusal: a lock,
        // the person's never and an unread list of nevers keep their places, and a
        // refusal of the policy file is policy's. It refuses the same calls; only the
        // sentence moves.
        if let (Refused::Limit(limit), Attendance::Unattended, By::Chat) =
            (why, ready.attended, asks.by)
            && ready.unsandboxed_to_another
            && !matches!(
                limit,
                crate::dispatchlimits::Refused::Off {
                    by: crate::dispatchlimits::Source::PolicyRefused,
                    ..
                }
            )
            && let Some(unsandboxed) = asked
                .to
                .as_deref()
                .and_then(|to| holder.says_unsandboxed(to))
        {
            return Err(unsandboxed.into());
        }
        return Err(NotLet::Decided {
            why: why.clone(),
            to: asked.to.clone(),
        });
    }
    holder.let_past_the_limits();
    // The decision refused where no profile was chosen.
    let chosen = ready.on.chosen.as_ref().map_err(|refused| refused.say())?;
    // **No chat is started for another chat on a profile whose own command switches the
    // harness's prompts off**, whoever named it: the dispatch, the persona's definition
    // (which a chat can write), or nobody, where it is the asking chat's own. Said now,
    // before the person is asked for anything.
    if let Some(refused) = asks_nobody(root, &ready.on, chosen, asked.to.as_deref()) {
        return Err(refused.into());
    }
    Ok(asked)
}

/// **What a chat reads of `why`**, on the road its own ask took. A handoff names no profile, so a
/// profile the project does not list for the persona is said in a handoff's own words (#1509).
pub fn said_to_the_chat(why: &Refused, mode: Mode) -> String {
    match (why, mode) {
        (Refused::Profile(profile), Mode::Handoff) => {
            profile.said_on(personaprofile::Road::Handoff)
        }
        _ => why.say(),
    }
}
