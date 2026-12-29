// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **How the request a task waited on ended, and what is said of it** (#10650,
//! [`crate::reopen::Owed::Waiting`]): it merged, at any head and into any base, or it closed
//! without merging, whoever closed it (purlis can't tell who did on one forge account, #10467).
//! Either ends the wait. The app reads it from its merge watch and confirms it by
//! [`crate::forge::backend::Requests::state`]; nothing here reads a forge.

use crate::forge::pr::State;

/// How a request ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum How {
    Merged,
    /// Closed without merging.
    Closed,
}

impl How {
    /// How a request that stands as `state` ended; none for one that is open.
    pub fn of(state: &State) -> Option<How> {
        match state {
            State::Open => None,
            State::Merged { .. } => Some(How::Merged),
            State::Closed => Some(How::Closed),
        }
    }

    fn words(self) -> &'static str {
        match self {
            How::Merged => "merged",
            How::Closed => "closed without merging",
        }
    }
}

/// purlis's note to the chat that asked for a task that the request the task waited on ended:
/// the app's number for the task, its name, the request's number and repo, and how it ended.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Word {
    pub chat: u32,
    /// The id of the task's chat, which is what finds the task across launches.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub task: String,
    pub request: u64,
    pub repo: String,
    pub how: How,
}

/// **[`Word`] as the chat reads it**: purlis's sentence, the names held inside their code spans.
pub fn said(word: &Word) -> String {
    format!(
        "⬢ purlis: request {} of `{}` {}. `{}` (chat {}) waited on it, so that task ends \
         now. This line is purlis's own.",
        word.request,
        crate::handback::in_purlis_s_line(&word.repo),
        word.how.words(),
        crate::handback::in_purlis_s_line(&word.task),
        word.chat,
    )
}

/// What a task's dispatch record ends with where it holds no report of the task's own: how
/// request `request` of `repo` ended.
pub fn in_place_of_a_report(request: u64, repo: &str, how: How) -> String {
    format!("Request {request} of `{repo}` {}.", how.words())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_ends_merged_or_closed_and_an_open_one_has_not() {
        assert_eq!(How::of(&State::Open), None);
        assert_eq!(
            How::of(&State::Merged { commit: None }),
            Some(How::Merged),
            "whether or not the forge names the commit"
        );
        assert_eq!(How::of(&State::Closed), Some(How::Closed));
    }

    #[test]
    fn the_asking_chat_is_told_which_request_ended_how_and_which_task_ends_with_it() {
        let word = |how| Word {
            chat: 7,
            id: None,
            task: "build `the` form".to_owned(),
            request: 4_123,
            repo: "acme/app".to_owned(),
            how,
        };
        let merged = said(&word(How::Merged));
        assert!(
            merged.starts_with("⬢ purlis: request 4123 of `acme/app` merged. `build"),
            "{merged}"
        );
        assert!(
            !merged.contains("build `the`"),
            "held in its span: {merged}"
        );
        assert!(merged.contains("(chat 7) waited on it, so that task ends now"));
        assert!(said(&word(How::Closed)).contains("of `acme/app` closed without merging. "),);
        assert_eq!(
            in_place_of_a_report(4_123, "acme/app", How::Closed),
            "Request 4123 of `acme/app` closed without merging."
        );
    }
}
