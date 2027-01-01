// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Who carries a press out, and that it is carried out once** (#2226, ADR 0134's record of
//! 2026-12-29): the home answers a press for each chat it names, by the press's id, and answers the
//! same again when it is asked again. The deciding alone: nothing here touches a chat.

use std::collections::{HashMap, HashSet};

use super::Way;
use crate::dispatchdecision::Mode;
use crate::dispatchlimits::Reached;
use crate::reopen::HandedFrom;

/// **One press of a stop**, as the window that holds the project tells its home. It holds ids and no text
/// of any chat.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Press {
    /// This press and no other: the same one asked again names it again.
    pub id: String,
    /// The chats it takes, deepest first.
    pub chats: Vec<Pressed>,
    pub way: Way,
    pub whose: Whose,
    /// The home it was first told, by the id that one goes by; none before any was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home: Option<String>,
}

/// A chat a press names: the run of it that the person saw.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Pressed {
    pub chat: u32,
    /// Its lasting id; none for one given none yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// The id of its program, which is new each time it starts.
    pub program: String,
}

/// Whose press it is.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "whose", rename_all = "snake_case")]
pub enum Whose {
    /// The person's.
    Person,
    /// purlis's, at a limit the person set.
    Limit { reached: Reached },
    /// The cancel of the chat that asked for the task.
    Asker {
        chat: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
    },
}

/// What the home makes of one chat of a press.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Taken {
    /// The home carries it out.
    Here,
    /// The home does not: the window does.
    NotHere,
    /// Nobody does. That run of the chat is gone.
    Gone,
    /// Nobody does. It is a cancel by a chat that may not cancel this one, or of a chat that is
    /// being stopped.
    Refused,
    /// Nobody can say. Another home was told it, and kept nothing of it here: a line may have been
    /// typed. The window that pressed types none, and ends the chat as its turn ends or at its own
    /// deadline.
    NotKnown,
}

/// A chat as the home holds it, as a press is held to it.
#[derive(Debug, Clone)]
pub struct Open<'a> {
    pub id: Option<&'a str>,
    /// The id of the program it runs; none where the home does not run it.
    pub program: Option<&'a str>,
    pub from: Option<&'a HandedFrom>,
    /// The person, or a limit, is stopping it.
    pub stopping: bool,
    /// The home is the one that stops it.
    pub here: bool,
}

/// **The presses a home was asked**, with what it answered for each chat.
#[derive(Debug)]
pub struct Presses {
    /// What this home goes by: another each time one starts.
    home: String,
    /// By the press, and the program it named.
    answered: HashMap<(String, String), Taken>,
    /// The programs whose stop here is over: a press of one that is told late is nobody's, though the
    /// home runs that program no more.
    over: HashSet<String>,
}

impl Default for Presses {
    fn default() -> Self {
        Self {
            home: crate::dispatchrecord::mint(),
            answered: HashMap::new(),
            over: HashSet::new(),
        }
    }
}

impl Presses {
    /// What this home goes by.
    pub fn home(&self) -> &str {
        &self.home
    }

    /// The presses by which the home stops `program`, for the next host's home.
    pub fn of(&self, program: &str) -> Vec<String> {
        let mut of: Vec<String> = self
            .answered
            .iter()
            .filter(|((_, one), taken)| one == program && **taken == Taken::Here)
            .map(|((press, _), _)| press.clone())
            .collect();
        of.sort_unstable();
        of
    }

    /// The last host's home stopped `program` by `presses`, and this one goes on with it.
    pub fn take_over(&mut self, program: &str, presses: Vec<String>) {
        for press in presses {
            self.answered
                .insert((press, program.to_owned()), Taken::Here);
        }
    }

    /// **What the home makes of each chat of `press`**, in its order, and which of them it is to
    /// begin now: those it takes that it had not answered for before. `open` answers a chat the
    /// home can carry a stop of to its end; any other is the window's.
    ///
    /// **All of a press that is new to the home is one side's**, so its chats end deepest first:
    /// where one is the window's, so are the others, but for a chat the home is stopping already,
    /// which stays the home's.
    ///
    /// **Only an end now presses more on a chat the home is stopping.** One asked for a report goes on
    /// as it was: a window that has not heard of that stop asks for what the chat is writing already.
    /// Where a chat below it begins to stop, it is begun with that one, as it may have it to wait for.
    /// A limit presses nothing more on it at all.
    pub fn asked<'a>(
        &mut self,
        press: &Press,
        open: impl Fn(u32) -> Option<Open<'a>>,
    ) -> (Vec<(u32, Taken)>, Vec<u32>) {
        let mut judged: Vec<(u32, Taken, bool, bool)> = press
            .chats
            .iter()
            .map(|one| {
                if let Some(taken) = self.answered.get(&key(press, one)) {
                    return (one.chat, *taken, false, false);
                }
                let open = open(one.chat);
                let here = open.as_ref().is_some_and(|open| open.here);
                let mut taken = if self.over.contains(&one.program) {
                    Taken::Gone
                } else {
                    judged(press, one, open.as_ref())
                };
                let told_another = press.home.as_ref().is_some_and(|home| *home != self.home);
                // An end now types nothing, so it is safe whatever the other home did.
                if taken == Taken::Here && told_another && press.way == Way::Report {
                    taken = Taken::NotKnown;
                }
                (one.chat, taken, true, here)
            })
            .collect();
        let split = judged
            .iter()
            .any(|(_, taken, new, _)| *new && *taken == Taken::NotHere);
        for (_, taken, new, here) in &mut judged {
            if *new && split && *taken == Taken::Here && !*here {
                *taken = Taken::NotHere;
            }
        }
        for (one, (_, taken, _, _)) in press.chats.iter().zip(&judged) {
            self.answered.insert(key(press, one), *taken);
        }
        let takes = |(_, taken, new, _): &&(u32, Taken, bool, bool)| *new && *taken == Taken::Here;
        let fresh = judged.iter().filter(takes).any(|(.., here)| !here);
        let limit = matches!(press.whose, Whose::Limit { .. });
        let more = !limit && (fresh || press.way == Way::Now);
        let begins = judged
            .iter()
            .filter(takes)
            .filter(|(.., here)| !here || more)
            .map(|(chat, ..)| *chat)
            .collect();
        let answers = judged
            .iter()
            .map(|(chat, taken, ..)| (*chat, *taken))
            .collect();
        (answers, begins)
    }

    /// Program `program` ended, and what was asked of it with it: a press that names it from now
    /// on finds it gone.
    pub fn ended(&mut self, program: &str) {
        self.answered.retain(|(_, one), _| one != program);
        self.over.insert(program.to_owned());
    }
}

fn key(press: &Press, one: &Pressed) -> (String, String) {
    (press.id.clone(), one.program.clone())
}

fn judged(press: &Press, named: &Pressed, open: Option<&Open<'_>>) -> Taken {
    // The home was not told of it, or runs no program for it: a runner's chat is its window's.
    let Some(open) = open else {
        return Taken::NotHere;
    };
    let Some(program) = open.program else {
        return Taken::NotHere;
    };
    if program != named.program {
        return Taken::Gone;
    }
    // A program's id is new each time it starts, so the same one is the same run, whether or not
    // the chat had its lasting id as it was pressed, or the home was told it since. Under another
    // lasting id, what the home was told is of another chat that had this number: whose task this
    // one is, it does not know, and its window does.
    let another = open
        .id
        .zip(named.id.as_deref())
        .is_some_and(|(has, was)| has != was);
    if another {
        return Taken::NotHere;
    }
    let Whose::Asker { chat, id } = &press.whose else {
        return Taken::Here;
    };
    let Some(from) = open.from.filter(|from| from.mode == Mode::Task) else {
        return Taken::Refused;
    };
    if open.stopping || press.chats.len() != 1 || from.chat != *chat {
        return Taken::Refused;
    }
    match (&from.id, id) {
        (Some(asked), Some(cancels)) if asked == cancels => Taken::Here,
        (Some(_), Some(_)) => Taken::Refused,
        // A number alone may be dealt again, so the home does not judge by it: its window does.
        _ => Taken::NotHere,
    }
}

#[cfg(test)]
mod tests;
