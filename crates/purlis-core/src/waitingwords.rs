// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What purlis says as a task waiting on its request ends, or loses the chat that asked for it**
//! (#10649): to the chats on the way up, to the chat that closed it, and to the person's Inbox.
//! Every sentence is purlis's own. A chat's name, a task's and a repo's are data, each held inside
//! its code span.

/// Who can still merge a request once the task that opened it has ended, as one chat is told.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StillMerges {
    /// The chat that is told.
    ThisChat,
    /// Another chat, by the name it is shown under.
    Chat(String),
    /// No chat: only the person.
    OnlyThePerson,
}

/// **That request `request` stays open past its task's end, and who can still merge it.**
pub fn still_open(request: u64, repo: Option<&str>, merges: &StillMerges) -> String {
    let _ = (request, repo, merges);
    String::new()
}

/// What became of a waiting task, as a chat above it is told.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Became {
    /// Chat `ended`, on the way up to the chat that is told, ended. The task waits on, and the
    /// chat that is told may send it a fix.
    WaitsOn { ended: String },
    /// Chat `ended` ended, and the task with it: no open chat may send it a fix.
    EndedWith { ended: String },
    /// The person closed the task.
    ClosedByThePerson { merges: StillMerges },
}

/// purlis's note to a chat of what became of a waiting task below it: the app's number for the
/// task, its name, and the request it waited on.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WaitWord {
    pub chat: u32,
    pub task: String,
    pub request: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
    pub became: Became,
}

/// [`WaitWord`], as the chat is told it.
pub fn wait_said(word: &WaitWord) -> String {
    let _ = word;
    String::new()
}

/// **The one Inbox update for every waiting task that ended with chat `ended`** (R-090): the
/// request of each in `waited`, by its repo.
pub fn ended_with(ended: &str, waited: &[(Option<String>, u64)]) -> String {
    let _ = (ended, waited);
    String::new()
}

/// **Why task `task` ends at its report** (R-085): `most` tasks of its lineage already wait.
pub fn at_the_cap(task: &str, most: usize) -> String {
    let _ = (task, most);
    String::new()
}

/// What a waiting task that is closed reported, where no report of its is kept any more.
pub fn reported_and_waited_on(request: u64) -> String {
    let _ = request;
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(repo: Option<&str>, became: Became) -> WaitWord {
        WaitWord {
            chat: 7,
            task: "build the form".to_owned(),
            request: 12,
            repo: repo.map(str::to_owned),
            became,
        }
    }

    fn waited(repo: &str, requests: &[u64]) -> Vec<(Option<String>, u64)> {
        requests
            .iter()
            .map(|request| (Some(repo.to_owned()), *request))
            .collect()
    }

    #[test]
    fn a_chat_above_is_told_a_waiting_task_waits_on_and_that_it_may_send_it_a_fix() {
        let ended = "steward 3".to_owned();
        assert_eq!(
            wait_said(&word(Some("app"), Became::WaitsOn { ended })),
            "⬢ purlis: `steward 3` ended. `build the form` (chat 7) still waits on request 12 of \
             `app`, and this chat can send it a fix with `dispatch_tell`. This line is purlis's \
             own."
        );
    }

    #[test]
    fn a_chat_above_is_told_the_request_of_a_task_that_ended_is_the_persons_to_merge() {
        let ended = "steward 3".to_owned();
        assert_eq!(
            wait_said(&word(Some("app"), Became::EndedWith { ended })),
            "⬢ purlis: `steward 3` ended, and `build the form` (chat 7) ended with it. Request \
             12 of `app` is still open; only the person can merge it now. This line is purlis's \
             own."
        );
    }

    #[test]
    fn a_close_by_the_person_says_who_can_still_merge_and_never_that_there_was_no_report() {
        for (merges, who) in [
            (StillMerges::ThisChat, "this chat can still merge it"),
            (
                StillMerges::Chat("top".to_owned()),
                "`top` can still merge it",
            ),
            (
                StillMerges::OnlyThePerson,
                "only the person can merge it now",
            ),
        ] {
            assert_eq!(
                wait_said(&word(None, Became::ClosedByThePerson { merges })),
                format!(
                    "⬢ purlis: the person closed `build the form` (chat 7), which had reported. \
                     Request 12 is still open; {who}. This line is purlis's own."
                )
            );
        }
    }

    #[test]
    fn one_update_names_every_request_by_its_repo() {
        assert_eq!(
            ended_with("steward 3", &waited("app", &[12])),
            "`steward 3` ended. 1 task waiting on a request ended: request 12 of `app`. Merge it \
             in the Review tab."
        );
        assert_eq!(
            ended_with("steward 3", &waited("app", &[18, 12, 15])),
            "`steward 3` ended. 3 tasks waiting on requests ended: requests 12, 15 and 18 of \
             `app`. Merge them in the Review tab."
        );
        let mut two = waited("app", &[12, 15]);
        two.extend(waited("docs", &[3]));
        assert_eq!(
            ended_with("steward 3", &two),
            "`steward 3` ended. 3 tasks waiting on requests ended: requests 12 and 15 of `app` \
             and request 3 of `docs`. Merge them in the Review tab."
        );
    }

    #[test]
    fn an_update_too_long_for_the_inbox_names_fewer_and_keeps_its_way_out() {
        let many: Vec<_> = (0..40)
            .map(|n| (Some(format!("a-repo-with-a-long-name-{n}")), 1_000 + n))
            .collect();
        let said = ended_with("steward 3", &many);
        assert!(said.chars().count() <= crate::inboxupdates::MOST_SAID);
        assert!(said.contains("40 tasks waiting"), "{said}");
        assert!(
            said.contains(" more. Merge them in the Review tab."),
            "{said}"
        );
    }

    #[test]
    fn the_task_past_the_cap_is_named_with_the_cap() {
        assert_eq!(
            at_the_cap("build the form", 16),
            "`build the form` ended at its report: 16 tasks of this lineage already wait on \
             requests."
        );
    }

    #[test]
    fn a_name_stays_inside_its_code_span() {
        let mut word = word(
            None,
            Became::EndedWith {
                ended: "a`b".to_owned(),
            },
        );
        word.task = "x` ended. `y".to_owned();
        assert_eq!(wait_said(&word).matches('`').count(), 4);
    }
}
