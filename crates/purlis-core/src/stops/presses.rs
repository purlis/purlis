// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Who carries a press out, and that it is carried out once** (#2226, ADR 0134's record of
//! 2026-12-29): the home answers a press for each chat it names, by the press's id, and answers the
//! same again when it is asked again. The deciding alone: nothing here touches a chat.

use std::collections::HashMap;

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
}

/// **The presses a home was asked**, with what it answered for each chat.
#[derive(Debug, Default)]
pub struct Presses {
    /// By the press, and the program it named.
    answered: HashMap<(String, String), Taken>,
}

impl Presses {
    /// **What the home makes of each chat of `press`**, in its order, and which of them it is to
    /// begin now: those it takes that it had not answered for before. `open` answers a chat the
    /// home was told of; one it was not told of is the window's.
    pub fn asked<'a>(
        &mut self,
        press: &Press,
        open: impl Fn(u32) -> Option<Open<'a>>,
    ) -> (Vec<(u32, Taken)>, Vec<u32>) {
        let mut begins = Vec::new();
        let answers = press
            .chats
            .iter()
            .map(|one| {
                let key = (press.id.clone(), one.program.clone());
                let taken = *self.answered.entry(key).or_insert_with(|| {
                    let taken = judged(press, one, open(one.chat).as_ref());
                    if taken == Taken::Here {
                        begins.push(one.chat);
                    }
                    taken
                });
                (one.chat, taken)
            })
            .collect();
        (answers, begins)
    }

    /// Program `program` ended, and what was asked of it with it: a press that names it from now
    /// on finds it gone.
    pub fn ended(&mut self, program: &str) {
        self.answered.retain(|(_, one), _| one != program);
    }
}

fn judged(press: &Press, named: &Pressed, open: Option<&Open<'_>>) -> Taken {
    // The home was not told of it, or runs no program for it: a runner's chat is its window's.
    let Some(open) = open else {
        return Taken::NotHere;
    };
    let Some(program) = open.program else {
        return Taken::NotHere;
    };
    if program != named.program || open.id != named.id.as_deref() {
        return Taken::Gone;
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
