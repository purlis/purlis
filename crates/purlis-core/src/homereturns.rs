// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Which chats a project's home brings back as it starts again, and in which order** (#10618):
//! decided from the window's record of open chats ([`crate::reopen`]) and the home's own
//! ([`crate::homechats`]), and from nothing else. It starts none and writes nothing.
//!
//! **A home starts a chat by its names alone**, as any new start of it is decided.
//! So a chat that something else holds to less than that, or that stands where names do not lead,
//! is left for the window, which knows it whole ([`Left`]): it is said, and never started as less
//! than it was.

use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use crate::homechats::HomeChat;
use crate::reopen::{Chat, Record};

/// A chat its home starts again, by its names.
#[derive(Clone, PartialEq, Eq)]
pub struct Returning {
    pub id: String,
    pub number: u32,
    pub workspace: Option<String>,
    pub persona: Option<String>,
    pub profile: String,
    /// The conversation it goes on with, where one is known.
    pub conversation: Option<String>,
    /// Whether it ran in the sandbox: it is not started again in less.
    pub sandboxed: bool,
}

/// Which chat it is: as whom and where it runs is nobody's to read in a log.
impl std::fmt::Debug for Returning {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Returning")
            .field("id", &self.id)
            .field("number", &self.number)
            .finish_non_exhaustive()
    }
}

/// A chat its home does not start again, and why: a window that opens the project does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Left {
    pub number: Option<u32>,
    pub why: &'static str,
}

/// What a home does with the chats that were open.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Returns {
    /// In the order they start.
    pub back: Vec<Returning>,
    pub left: Vec<Left>,
}

/// **What the home of the project at `root` brings back**: the chats of the window's `record`, the
/// one in front first and then in the record's order, and after them, by number, the `homes` that
/// `record` does not name. A chat hibernated, ended with its runner or run by a grade was not
/// running: nothing is said of it. `homes` are those that were not closed since
/// ([`crate::homechats::open_at_home`]), and `known` is what this machine knows of them.
pub fn returns(root: &Path, record: &Record, homes: &[HomeChat], known: &Known<'_>) -> Returns {
    let mut returns = Returns::default();
    let mut ids = HashSet::new();
    let mut numbers = HashSet::new();
    let mut talks = talks_under_way(record, homes, known.runs);
    let mut take = |number: Option<u32>, judged: Result<Returning, &'static str>| match judged {
        Ok(one) if known.given_up.contains(&one.id) => returns.left.push(Left {
            number,
            why: GIVEN_UP,
        }),
        Ok(one)
            if one
                .conversation
                .as_ref()
                .is_some_and(|its| talks.contains(its)) =>
        {
            returns.left.push(Left {
                number,
                why: SAME_TALK,
            });
        }
        Ok(one) if ids.contains(&one.id) || numbers.contains(&one.number) => {
            returns.left.push(Left {
                number,
                why: "another chat has its id or its number",
            });
        }
        Ok(one) => {
            ids.insert(one.id.clone());
            numbers.insert(one.number);
            talks.extend(one.conversation.clone());
            returns.back.push(one);
        }
        Err(why) => returns.left.push(Left { number, why }),
    };
    let runs_now = |id: Option<&String>| id.is_some_and(|id| known.runs.contains(id));
    let mut its: Vec<(usize, &Chat)> = record
        .chats
        .iter()
        .enumerate()
        .filter(|(_, chat)| ran(chat) && !runs_now(chat.identity.id.as_ref()))
        .collect();
    its.sort_by_key(|(at, chat)| starts_by(chat, chat.active, *at));
    for (_, chat) in its {
        let its = homes
            .iter()
            .find(|home| chat.identity.id.as_ref() == Some(&home.id));
        let judged = if !known.its_record {
            Err(NOT_FROM_HERE)
        } else {
            of_the_window(root, chat, its, known)
        };
        take(chat.number, judged);
    }
    let named = |home: &HomeChat| {
        record.chats.iter().any(|chat| {
            chat.identity.id.as_ref() == Some(&home.id) || chat.number == Some(home.number)
        })
    };
    let mut own: Vec<&HomeChat> = homes.iter().filter(|home| !named(home)).collect();
    own.sort_by_key(|home| home.number);
    // One whose program never began never was a chat, and nobody is owed a word of it.
    for home in own
        .into_iter()
        .filter(|home| home.ran() && !runs_now(Some(&home.id)))
    {
        take(Some(home.number), of_the_home(root, home, known));
    }
    returns
}

/// What this machine knows of a project's chats, by nothing the project's folder says of itself.
pub struct Known<'a> {
    /// What marks the entries it wrote ([`crate::homeprojects::mark_of`]), where it wrote any.
    pub mark: Option<&'a str>,
    /// Whether it wrote the record of open chats too, in this very clone.
    pub its_record: bool,
    /// The chats whose starts failed too often ([`crate::homechats::given_up`]).
    pub given_up: &'a HashSet<String>,
    /// The chats that were stopped or closed, each with the run that ended
    /// ([`crate::homechats::is_stopped`]).
    pub stops: &'a BTreeMap<String, String>,
    /// The chats that run now.
    pub runs: &'a HashSet<String>,
}

/// The conversations of the chats that run now, as either record names them: no second program goes on
/// with one.
fn talks_under_way(record: &Record, homes: &[HomeChat], runs: &HashSet<String>) -> HashSet<String> {
    let windows = record.chats.iter().filter_map(|chat| {
        let id = chat.identity.id.as_ref()?;
        Some((id, chat.resume.as_ref()?.to_string()))
    });
    let homes = homes
        .iter()
        .filter_map(|home| Some((&home.id, home.conversation.clone()?)));
    windows
        .chain(homes)
        .filter(|(id, _)| runs.contains(*id))
        .map(|(_, talk)| talk)
        .collect()
}

/// **[`returns`], read from the project at `root`**, in the clone and on the device `here` names, and
/// what is left for a window; or why none is brought back: one of the records cannot be read, that of
/// the closed chats among them, or the project is a copy, whose chats are another clone's. `known` is every
/// project root this machine remembers opening ([`crate::reopen::arrive`]). A task that had finished
/// is left out, as a window's launch leaves it.
///
/// **A file of the project's own starts nothing by itself**: the record of open chats counts only where
/// this device wrote it in this clone, and an entry of the home's only with the `mark` this machine
/// keeps for the project. What came with the folder is left for a window. `runs` are the chats that
/// run now.
pub fn come_back(
    root: &Path,
    here: &crate::reopen::CloneSeat,
    mark: Option<&str>,
    runs: &HashSet<String>,
    known: impl FnOnce() -> Vec<std::path::PathBuf>,
) -> Result<Returns, String> {
    let record = crate::reopen::read_strictly(root)
        .map_err(|why| format!("the record of its open chats could not be read: {why}"))?
        .unwrap_or_default();
    let homes = crate::homechats::open_at_home(root)?;
    let given_up = crate::homechats::given_up(root)?;
    let stops = crate::homechats::stops(root)?;
    let wrote = record
        .clone_seat
        .as_ref()
        .and_then(|was| was.device.clone());
    let (arrival, record) = crate::reopen::arrive(record, here, known);
    let its_record =
        arrival == crate::reopen::Arrival::Same && wrote.is_some() && wrote == here.device;
    let closed = crate::chatrecords::every_strictly(root)
        .ok_or("which chats of this project were closed could not be read")?;
    if arrival == crate::reopen::Arrival::Copied {
        return Err(
            "it is a copy of another project, whose chats these are; a window that opens it gives \
             them ids of their own"
                .to_owned(),
        );
    }
    // A window that ended between its two writes left a closed chat in its record of open ones.
    let was_closed = |chat: &Chat| {
        let its = &chat.identity;
        its.id
            .as_ref()
            .zip(chat.number)
            .is_some_and(|(id, number)| {
                crate::chatrecords::was_closed(&closed, id, number, its.run.as_deref())
            })
    };
    let record = Record {
        chats: record
            .chats
            .iter()
            .filter(|chat| !was_closed(chat))
            .cloned()
            .collect(),
        ..record
    };
    let (record, _) = crate::dispatched::left_out_at_launch(&record, |chat| {
        crate::dispatchrecord::chat_had_finished(root, chat)
    });
    let known = Known {
        mark,
        its_record,
        given_up: &given_up,
        stops: &stops,
        runs,
    };
    Ok(returns(root, &record, &homes, &known))
}

/// **Which of a record's chats starts first**, where its project's home or a window starts them again:
/// the least goes first. A shell before a harness, whose start takes far longer; of each, the one in
/// front; then the record's order, `chat` being the one at `at` in it.
pub fn starts_by(chat: &Chat, in_front: bool, at: usize) -> impl Ord + use<> {
    (chat.profile.is_some(), !in_front, at)
}

/// Whether `chat`'s program was to be running when the record was written.
fn ran(chat: &Chat) -> bool {
    !chat.graded && chat.hibernated.is_none() && !chat.ended_with_its_runner
}

const SHELL: &str = "only a window starts a shell";
const NO_PROFILE: &str = "it names no profile to start on";
const NAMELESS: &str = "it has no id or number to start under";
const ELSEWHERE: &str = "it runs on a pool, which only a window starts it on";
const HELD: &str = "it is held to more than a new chat is, which only a window knows whole";
const FOLDER: &str = "it stands in a folder of its own, and a home starts a chat in its \
                      workspace's folder";
const DISAGREE: &str = "the records of it do not say the same place";
const STOPPED: &str = "it was stopped";
const UNKNOWN_SANDBOX: &str = "whether it ran in the sandbox is not known";
const NOT_FROM_HERE: &str = "what is kept of it was not written here";
const GIVEN_UP: &str = "its last three starts failed";
const SAME_TALK: &str = "another chat is in its conversation";

/// What keeps `chat` held to less than a new chat, or to a decision made for it alone.
fn is_held(chat: &Chat) -> bool {
    chat.held.is_some()
        || chat.held_from_clusters
        || chat.from_a_phone
        || chat.unattended
        || chat.from.is_some()
        || chat.reopened.is_some()
        || chat.studio.is_some()
}

/// A chat of the window's record, with the home's own entry of it where there is one: where the two
/// do not agree it is not started.
fn of_the_window(
    root: &Path,
    chat: &Chat,
    home: Option<&HomeChat>,
    known: &Known<'_>,
) -> Result<Returning, &'static str> {
    let (Some(id), Some(number)) = (chat.identity.id.clone(), chat.number) else {
        return Err(NAMELESS);
    };
    if matches!(chat.runs_on, Some(crate::machine::StartChoice::Pool(_))) {
        return Err(ELSEWHERE);
    }
    if is_held(chat) {
        return Err(HELD);
    }
    let Some(profile) = chat.profile.clone() else {
        return Err(if chat.harness().is_none() {
            SHELL
        } else {
            NO_PROFILE
        });
    };
    let workspace = place(root, chat.cwd.as_deref())?;
    let runs = [
        chat.identity.run.as_deref(),
        home.and_then(HomeChat::last_run),
    ];
    let mut sandboxed = !(chat.unsandboxed || chat.no_sandbox);
    if let Some(home) = home {
        is_from_here(home, known.mark)?;
    }
    if crate::homechats::is_stopped(known.stops, &id, runs) {
        return Err(STOPPED);
    }
    if let Some(home) = home {
        // By either of the two: a doubt is never read as no sandbox.
        sandboxed |= home.ran_sandboxed().ok_or(UNKNOWN_SANDBOX)?;
        if home.number != number || home.workspace != workspace {
            return Err(DISAGREE);
        }
    }
    Ok(Returning {
        id,
        number,
        workspace,
        persona: chat.persona.clone(),
        profile,
        // The home heard of it last: it started the chat after that window was gone.
        conversation: home
            .and_then(|home| home.conversation.clone())
            .or_else(|| chat.resume.as_ref().map(ToString::to_string)),
        sandboxed,
    })
}

/// Whether this machine's home wrote that entry itself.
fn is_from_here(home: &HomeChat, mark: Option<&str>) -> Result<(), &'static str> {
    // A start under way again is as its last run was kept.
    let kept_by = home.was.as_deref().unwrap_or(home).kept_by.as_deref();
    if mark.is_some() && kept_by == mark {
        Ok(())
    } else {
        Err(NOT_FROM_HERE)
    }
}

/// A chat only the home's own file names.
fn of_the_home(root: &Path, home: &HomeChat, known: &Known<'_>) -> Result<Returning, &'static str> {
    is_from_here(home, known.mark)?;
    if home.shell {
        return Err(SHELL);
    }
    if crate::homechats::is_stopped(known.stops, &home.id, [home.last_run()]) {
        return Err(STOPPED);
    }
    let sandboxed = home.ran_sandboxed().ok_or(UNKNOWN_SANDBOX)?;
    let Some(profile) = home.profile.clone() else {
        return Err(NO_PROFILE);
    };
    if place(root, home.cwd.as_deref())? != home.workspace {
        return Err(DISAGREE);
    }
    Ok(Returning {
        id: home.id.clone(),
        number: home.number,
        workspace: home.workspace.clone(),
        persona: home.persona.clone(),
        profile,
        conversation: home.conversation.clone(),
        sandboxed,
    })
}

/// The workspace whose own folder `cwd` is, or none for the project's root: the two places a start
/// by names stands in.
fn place(root: &Path, cwd: Option<&Path>) -> Result<Option<String>, &'static str> {
    let Some(cwd) = cwd else {
        return Err(FOLDER);
    };
    if cwd == root {
        return Ok(None);
    }
    let workspace = crate::active::workspace_of_tree(root, cwd).ok_or(FOLDER)?;
    match crate::dispatchplace::workspace_folder(root, &workspace) {
        Ok((name, folder)) if folder == cwd => Ok(Some(name)),
        _ => Err(FOLDER),
    }
}

#[cfg(test)]
mod tests;
