// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What purlis says as a task waiting on its request ends, or loses the chat that asked for it**
//! (#10649): to the chats on the way up, to the chat that closed it, and to the person's Inbox.
//! Every sentence is purlis's own. A chat's name, a task's and a repo's are data, each held inside
//! its code span.

use crate::askoutcome::code;

/// Request `request`, of `repo` where its dispatch says which.
fn request_of(request: u64, repo: Option<&str>) -> String {
    match repo {
        Some(repo) => format!("request {request} of {}", code(repo)),
        None => format!("request {request}"),
    }
}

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

impl StillMerges {
    fn say(&self) -> String {
        match self {
            Self::ThisChat => "this chat can still merge it".to_owned(),
            Self::Chat(name) => format!("{} can still merge it", code(name)),
            Self::OnlyThePerson => "only the person can merge it now".to_owned(),
        }
    }
}

/// **That request `request` stays open past its task's end, and who can still merge it.**
pub fn still_open(request: u64, repo: Option<&str>, merges: &StillMerges) -> String {
    let request = request_of(request, repo);
    let rest = request.strip_prefix('r').unwrap_or(&request);
    format!("R{rest} is still open; {}.", merges.say())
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
    /// purlis stopped the task at a limit the person set, `limit` as
    /// [`crate::dispatchlimits::Reached::named`] names it, and it could not be left waiting.
    StoppedAtALimit { limit: String, merges: StillMerges },
    /// The task ended as purlis restarted: it could not be brought back.
    EndedAtARestart,
    /// The task's wait had ended before the launch that tells of it, and nobody was told.
    EndedUntold,
    /// The chat that is told was resumed, and the task was asked for before that: it still
    /// `waits`, or it ended with its request open.
    LeftOpen { waits: bool },
    /// The task ended at its report: `most` tasks of its lineage already wait (#10659).
    AtTheCap { most: usize },
    /// The task ended at its report, since it can't be put to sleep to wait (#10659): `why`, and
    /// the `branch` a fix round goes on.
    CannotWait {
        why: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        branch: Option<String>,
        /// Whether the project lets chats give branches, so that the new task may push to it once it
        /// is given it. A word an older build left says nothing of it.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        gives: bool,
    },
}

/// purlis's note to a chat of what became of a waiting task below it: the app's number for the
/// task, its name, and the request it waited on.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WaitWord {
    pub chat: u32,
    /// The id of the task's chat, which is what finds the task: its number is dealt again in
    /// another launch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub task: String,
    pub request: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
    pub became: Became,
}

impl WaitWord {
    /// Whether this word is said in place of `was`: the same task's, by its id, or by its number
    /// and its request where neither names one. What a resumed chat is told of each task left open
    /// ([`Became::LeftOpen`]) neither replaces a word nor is replaced by one.
    pub fn replaces(&self, was: &Self) -> bool {
        let left_open = |word: &Self| matches!(word.became, Became::LeftOpen { .. });
        if left_open(self) || left_open(was) {
            return false;
        }
        match (&self.id, &was.id) {
            (None, None) => (self.chat, self.request) == (was.chat, was.request),
            (mine, its) => mine == its,
        }
    }
}

/// [`WaitWord`], as the chat is told it.
pub fn wait_said(word: &WaitWord) -> String {
    let (task, chat) = (code(&word.task), word.chat);
    let repo = word.repo.as_deref();
    let said = match &word.became {
        Became::WaitsOn { ended } => format!(
            "{} ended. {task} (chat {chat}) still waits on {}, and this chat can send it a fix \
             with `dispatch_tell`.",
            code(ended),
            request_of(word.request, repo)
        ),
        Became::EndedWith { ended } => format!(
            "{} ended, and {task} (chat {chat}) ended with it. {}",
            code(ended),
            still_open(word.request, repo, &StillMerges::OnlyThePerson)
        ),
        Became::ClosedByThePerson { merges } => format!(
            "the person closed {task} (chat {chat}), which had reported. {}",
            still_open(word.request, repo, merges)
        ),
        Became::StoppedAtALimit { limit, merges } => format!(
            "{task} (chat {chat}), which had reported, was stopped {limit}. {}",
            still_open(word.request, repo, merges)
        ),
        Became::EndedAtARestart => format!(
            "{task} (chat {chat}) waited on {}, and ended as purlis restarted. Read the request \
             to see whether it is still open; the person can merge it in the Review tab.",
            request_of(word.request, repo)
        ),
        Became::EndedUntold => format!(
            "{task} (chat {chat}) waited on {}, and has ended. Read the request to see whether it \
             is still open; the person can merge it in the Review tab.",
            request_of(word.request, repo)
        ),
        Became::LeftOpen { waits: true } => format!(
            "{task}, asked for before this chat was resumed, still waits on {}. The person can \
             merge it in the Review tab.",
            request_of(word.request, repo)
        ),
        Became::LeftOpen { waits: false } => format!(
            "{task}, asked for before this chat was resumed, ended while {} was still open. The \
             person can merge it in the Review tab.",
            request_of(word.request, repo)
        ),
        Became::AtTheCap { most } => at_the_cap(&word.task, *most),
        Became::CannotWait { why, branch, gives } => {
            cannot_wait(&word.task, word.request, why, branch.as_deref(), *gives)
        }
    };
    format!("⬢ purlis: {said} This line is purlis's own.")
}

/// **The one Inbox update for every waiting task that ended with chat `ended`** (R-090): the
/// request of each in `waited`, by its repo.
pub fn ended_with(ended: &str, waited: &[(Option<String>, u64)]) -> String {
    // Fewer are named where all of them would be cut short in the Inbox.
    (1..=waited.len())
        .rev()
        .map(|named| ended_naming(ended, waited, named))
        .find(|said| said.chars().count() <= crate::inboxupdates::MOST_SAID)
        .unwrap_or_else(|| ended_naming(ended, waited, waited.len().min(1)))
}

fn ended_naming(ended: &str, waited: &[(Option<String>, u64)], named: usize) -> String {
    let mut repos: Vec<(Option<&str>, Vec<u64>)> = Vec::new();
    for (repo, request) in &waited[..named] {
        let repo = repo.as_deref();
        match repos.iter_mut().find(|(of, _)| *of == repo) {
            Some((_, requests)) => requests.push(*request),
            None => repos.push((repo, vec![*request])),
        }
    }
    let mut parts: Vec<String> = repos
        .into_iter()
        .map(|(repo, mut requests)| {
            requests.sort_unstable();
            requests.dedup();
            if let [request] = requests.as_slice() {
                return request_of(*request, repo);
            }
            let numbers: Vec<String> = requests.iter().map(u64::to_string).collect();
            let of = repo
                .map(|repo| format!(" of {}", code(repo)))
                .unwrap_or_default();
            format!("requests {}{of}", listed(&numbers))
        })
        .collect();
    if named < waited.len() {
        parts.push(format!("{} more", waited.len() - named));
    }
    let requests = listed(&parts);
    let ended = code(ended);
    match waited.len() {
        1 => format!(
            "{ended} ended. 1 task waiting on a request ended: {requests}. Merge it in the \
             Review tab."
        ),
        tasks => format!(
            "{ended} ended. {tasks} tasks waiting on requests ended: {requests}. Merge them in \
             the Review tab."
        ),
    }
}

/// `parts`, as a sentence lists them.
fn listed(parts: &[String]) -> String {
    match parts {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

/// **Why task `task` ends at its report** (R-085): `most` tasks of its lineage already wait.
pub fn at_the_cap(task: &str, most: usize) -> String {
    format!(
        "{} ended at its report: {most} tasks of this lineage already wait on requests.",
        code(task)
    )
}

/// **Why task `task` ends at its report and does not wait on request `request`** (R-203): `why` says
/// what keeps it from being put to sleep. The way on is a new task on its `branch`.
fn cannot_wait(task: &str, request: u64, why: &str, branch: Option<&str>, gives: bool) -> String {
    let on = match branch.map(code) {
        Some(branch) if gives => format!(" on {branch} and give it that branch"),
        Some(branch) => format!(" on {branch}"),
        None => String::new(),
    };
    format!(
        "{} can't wait on request {request}: {why}. For a fix round, dispatch a new task{on}, or \
         tell the person.",
        code(task)
    )
}

/// Why a chat that can never be put to sleep can't, as [`Became::CannotWait`] says it.
pub fn never_sleeps(why: crate::rested::NotRested) -> &'static str {
    use crate::rested::NotRested;
    match why {
        NotRested::OnARunner => "it runs on a runner",
        NotRested::CannotResume => "its harness can't pick its conversation up again",
        NotRested::CannotSeeItsOwnWork => "its harness doesn't say what work it leaves running",
        _ => "purlis can't put it to sleep",
    }
}

/// Why a task at rest was not put to sleep, where its session host gave `why`.
pub fn not_put_to_sleep(why: &str) -> String {
    format!(
        "purlis could not put it to sleep ({})",
        code(&crate::shown::one_line(why, 200))
    )
}

/// What a waiting task that is closed reported, where no report of its is kept any more.
pub fn reported_and_waited_on(request: u64) -> String {
    format!("The task reported done, and ended while it waited on request {request}.")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(repo: Option<&str>, became: Became) -> WaitWord {
        WaitWord {
            chat: 7,
            id: None,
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
    fn a_task_that_does_not_wait_says_why_and_how_to_send_a_fix() {
        let cannot = |why: String, branch: Option<&str>, gives| {
            let branch = branch.map(str::to_owned);
            wait_said(&word(
                Some("app"),
                Became::CannotWait { why, branch, gives },
            ))
        };
        let on_a_runner = never_sleeps(crate::rested::NotRested::OnARunner).to_owned();
        assert_eq!(
            cannot(on_a_runner.clone(), Some("task/work-1"), false),
            "⬢ purlis: `build the form` can't wait on request 12: it runs on a runner. For a fix \
             round, dispatch a new task on `task/work-1`, or tell the person. This line is \
             purlis's own."
        );
        // The new task pushes nothing until it is given the branch.
        assert_eq!(
            cannot(on_a_runner, Some("task/work-1"), true),
            "⬢ purlis: `build the form` can't wait on request 12: it runs on a runner. For a fix \
             round, dispatch a new task on `task/work-1` and give it that branch, or tell the \
             person. This line is purlis's own."
        );
        assert_eq!(
            cannot(not_put_to_sleep("the `host` said no"), None, true),
            "⬢ purlis: `build the form` can't wait on request 12: purlis could not put it to \
             sleep (`the host said no`). For a fix round, dispatch a new task, or tell the \
             person. This line is purlis's own."
        );
        assert!(
            wait_said(&word(None, Became::AtTheCap { most: 16 }))
                .contains(&at_the_cap("build the form", 16))
        );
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
    fn a_task_that_ended_at_a_restart_is_said_with_its_request_and_the_way_out() {
        assert_eq!(
            wait_said(&word(Some("app"), Became::EndedAtARestart)),
            "⬢ purlis: `build the form` (chat 7) waited on request 12 of `app`, and ended as \
             purlis restarted. Read the request to see whether it is still open; the person can \
             merge it in the Review tab. This line is purlis's own."
        );
    }

    #[test]
    fn a_task_that_had_ended_before_the_launch_is_not_said_to_have_ended_with_it() {
        assert_eq!(
            wait_said(&word(Some("app"), Became::EndedUntold)),
            "⬢ purlis: `build the form` (chat 7) waited on request 12 of `app`, and has ended. \
             Read the request to see whether it is still open; the person can merge it in the \
             Review tab. This line is purlis's own."
        );
    }

    #[test]
    fn a_task_stopped_at_a_limit_is_said_with_the_limit_and_never_as_closed_by_the_person() {
        use crate::dispatchlimits::Reached;
        for (reached, how) in [
            (
                Reached::Time {
                    limit: 30,
                    worked: 30,
                },
                "at its time limit",
            ),
            (
                Reached::Above { limit: 30 },
                "with the task above it, at that task's time limit",
            ),
        ] {
            let became = Became::StoppedAtALimit {
                limit: reached.named().to_owned(),
                merges: StillMerges::ThisChat,
            };
            assert_eq!(
                wait_said(&word(Some("app"), became)),
                format!(
                    "⬢ purlis: `build the form` (chat 7), which had reported, was stopped \
                     {how}. Request 12 of `app` is still open; this chat can still merge it. \
                     This line is purlis's own."
                )
            );
        }
    }

    #[test]
    fn a_resumed_chat_is_told_which_requests_its_tasks_left_open_and_the_way_out() {
        for (waits, how) in [
            (true, "still waits on request 12 of `app`."),
            (false, "ended while request 12 of `app` was still open."),
        ] {
            assert_eq!(
                wait_said(&word(Some("app"), Became::LeftOpen { waits })),
                format!(
                    "⬢ purlis: `build the form`, asked for before this chat was resumed, {how} \
                     The person can merge it in the Review tab. This line is purlis's own."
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
