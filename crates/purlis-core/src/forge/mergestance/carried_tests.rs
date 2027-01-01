// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The line a carried merge writes in its chat's enforcement log before it is sent (#10657), and
//! what becomes of a merge whose line cannot be written.

use std::sync::{Arc, Mutex};

use super::refusal_tests::{sent_by_its_owner, telling};
use super::tests::{app_plane, press};
use super::*;
use crate::forge::proxy::{ChatId, HeldSink, Outcome};

/// Counts the merges the person is asked about.
struct Asks(Arc<Mutex<usize>>);

impl HeldSink for Asks {
    fn ask(&self, _: &ChatId, _: &crate::heldact::Requested) -> String {
        *self.0.lock().unwrap() += 1;
        "asked".to_owned()
    }
}

/// The merge of request 7 by its owner in the project at `root`: what came of it, and how many
/// times the person was asked.
fn merged(root: &Path) -> (Outcome, usize) {
    let asked = Arc::new(Mutex::new(0));
    let pinned = format!(r#"{{"sha":"{}"}}"#, "1".repeat(40));
    let out = sent_by_its_owner(
        PolicyMergeStance::for_chat(root, telling(ChatFloors::fixed(None))),
        Some(Box::new(Asks(asked.clone()))),
        ("PUT", "/repos/acme/app/pulls/7/merge", &pinned),
    );
    let asked = *asked.lock().unwrap();
    (out, asked)
}

/// A project whose person accepted `guards.merge` = `mode`.
fn accepted(mode: &str) -> (tempfile::TempDir, crate::sandbox::local::OwnConfigHome) {
    let (root, home) = app_plane(&format!("[policy]\nguards.merge = \"{mode}\"\n"));
    press(root.path());
    (root, home)
}

/// The chat's log as it stands on the disk.
fn on_disk(root: &Path) -> String {
    let path = enforcement::log_file(root, "chat-1").expect("a log file");
    std::fs::read_to_string(path).unwrap_or_default()
}

/// A log of `lines` lines for the chat.
fn a_log_of(root: &Path, lines: usize) {
    let path = enforcement::log_file(root, "chat-1").expect("a log file");
    std::fs::create_dir_all(path.parent().expect("its folder")).expect("its folder");
    std::fs::write(&path, "{}\n".repeat(lines)).expect("a log");
}

/// What the chat is told of a merge that was held, and that the person was asked about once.
fn held(root: &Path) -> String {
    match merged(root) {
        (Outcome::Held(held), 1) => held.said,
        other => panic!("not held for the person: {other:?}"),
    }
}

#[test]
fn a_carried_merge_has_its_line_in_the_chats_log_before_it_is_sent_under_log_and_off() {
    for mode in ["log", "off"] {
        let (root, _home) = accepted(mode);
        // What `handle` gives back is what the listener then sends: nothing is sent yet.
        let (out, asked) = merged(root.path());
        assert!(matches!(out, Outcome::Forward(_)), "{mode}: {out:?}");
        assert_eq!(asked, 0, "{mode}");
        let text = on_disk(root.path());
        let lines: Vec<serde_json::Value> = text
            .lines()
            .map(|line| serde_json::from_str(line).expect("a line of JSON"))
            .collect();
        assert_eq!(lines.len(), 1, "{mode}: {text}");
        let line = lines[0].as_object().expect("an object");
        let expected = serde_json::json!({
            "at": line["at"], "rule": RULE_MERGE_HOLD, "family": "guards.merge",
            "chat": "chat-1", "host": "github.com/acme/app",
            "request": 7, "head": "1".repeat(40), "voucher": "01JB0000000000000000000009",
        });
        // Nothing has come of it yet, so no ending is said.
        assert_eq!(lines[0], expected, "{mode}");
        // It is counted under Would have blocked, once.
        assert_eq!(enforcement::read_log(root.path(), "chat-1").len(), 1);
    }
}

#[test]
fn a_merge_whose_log_cannot_be_written_is_held_and_names_the_log() {
    for mode in ["log", "off"] {
        let (root, _home) = accepted(mode);
        // A file stands where the logs' folder goes.
        let folder = enforcement::log_dir(root.path());
        std::fs::create_dir_all(folder.parent().expect("its folder")).expect("its folder");
        std::fs::write(&folder, "in the way").expect("a file");
        let log = enforcement::log_file(root.path(), "chat-1").expect("a log file");
        let log = log.strip_prefix(root.path()).expect("in the project");
        assert_eq!(
            held(root.path()),
            format!(
                "asked Held whatever `guards.merge` says: purlis can't write its enforcement log \
                 (`{}`), so it carries no merge without the person.",
                log.display()
            ),
            "{mode}"
        );
    }
}

#[test]
fn a_merge_whose_log_has_no_room_for_its_line_and_its_ending_is_held() {
    use crate::enforcement::MOST_LINES;
    for mode in ["log", "off"] {
        for lines in [MOST_LINES, MOST_LINES - 1] {
            let (root, _home) = accepted(mode);
            a_log_of(root.path(), lines);
            assert_eq!(
                held(root.path()),
                "asked Held whatever `guards.merge` says: this chat's enforcement log is full \
                 (10,000 lines), so the person merges from here.",
                "{mode}, {lines}"
            );
            assert_eq!(on_disk(root.path()).lines().count(), lines, "{mode}");
        }
        let (root, _home) = accepted(mode);
        a_log_of(root.path(), MOST_LINES - 2);
        let (out, _) = merged(root.path());
        assert!(matches!(out, Outcome::Forward(_)), "{mode}: {out:?}");
        assert_eq!(on_disk(root.path()).lines().count(), MOST_LINES - 1);
    }
}

/// #10662: the room for a merge's ending is kept from every other line, before a restart of the app
/// and after it.
#[test]
fn no_other_line_takes_the_room_of_an_ending_that_has_not_come() {
    use crate::enforcement::MOST_LINES;
    let (root, _home) = accepted("log");
    a_log_of(root.path(), MOST_LINES - 3);
    let (out, _) = merged(root.path());
    assert!(matches!(out, Outcome::Forward(_)), "{out:?}");
    let other = |root: &Path| {
        enforcement::write_line(root, "chat-1", Family::Asks, "host-ask", None);
        on_disk(root).lines().count()
    };
    assert_eq!(other(root.path()), MOST_LINES - 1, "there is room for one");
    assert_eq!(
        other(root.path()),
        MOST_LINES - 1,
        "the last is the ending's"
    );
    // A copy is a log this run of the app has not counted.
    let (again, _home) = accepted("log");
    let copy = enforcement::log_file(again.path(), "chat-1").expect("a log file");
    std::fs::create_dir_all(copy.parent().expect("its folder")).expect("its folder");
    std::fs::write(&copy, on_disk(root.path())).expect("the log");
    assert_eq!(other(again.path()), MOST_LINES - 1);
    // Nor does another merge, whose line and ending need two.
    assert!(held(again.path()).contains("enforcement log is full"));
}

/// #10664: a queued merge's line ends twice, and its room is kept until the last.
#[test]
fn a_queued_merges_line_ends_again_when_it_leaves_the_queue() {
    use crate::enforcement::{MOST_LINES, NotLogged, read_log, write_carried, write_ending};
    let head = "1".repeat(40);
    let merge = CarriedMerge {
        repo: "github.com/acme/app",
        request: 7,
        head: &head,
        ..CarriedMerge::default()
    };
    for last in ["merged", "left the queue"] {
        let root = tempfile::tempdir().expect("a project");
        let root = root.path();
        a_log_of(root, MOST_LINES - 3);
        write_carried(root, "chat-1", &merge).expect("its line");
        write_ending(root, "chat-1", &merge, "queued").expect("its place in the queue");
        enforcement::write_line(root, "chat-1", Family::Asks, "host-ask", None);
        assert_eq!(on_disk(root).lines().count(), MOST_LINES - 1, "its room");
        write_ending(root, "chat-1", &merge, last).expect("its last ending");
        let endings: Vec<_> = read_log(root, "chat-1")
            .into_iter()
            .filter_map(|line| line.ending)
            .collect();
        assert_eq!(endings, [last]);
        assert_eq!(
            write_ending(root, "chat-1", &merge, last),
            Err(NotLogged::Full),
            "it ends once"
        );
    }
}

/// A teller that can tell of a merge or not, and keeps what it told or not.
struct Tells {
    can: bool,
    keeps: bool,
    told: std::sync::Mutex<Vec<(String, Option<String>, MergeEnding)>>,
    /// The file that can't be written, where the list of queued requests can't be kept.
    unlisted: Option<Unlisted>,
    /// What the list of queued requests was told, in turn: a merge, or how one was answered.
    listed: std::sync::Mutex<Vec<(u64, Option<MergeEnding>)>>,
}

impl Tells {
    fn of(can: bool, keeps: bool, unlisted: Option<Unlisted>) -> std::sync::Arc<Self> {
        std::sync::Arc::new(Self {
            can,
            keeps,
            told: std::sync::Mutex::default(),
            unlisted,
            listed: std::sync::Mutex::default(),
        })
    }

    /// The stance of a chat whose merges run as `off` says, which tells `self`.
    fn stance(self: &std::sync::Arc<Self>, root: &Path) -> PolicyMergeStance {
        let floors = ChatFloors {
            chat: Some("lasting".to_owned()),
            teller: self.clone(),
            ..ChatFloors::fixed(None)
        };
        PolicyMergeStance::reading_into(root, &floors, || Mode::Off)
    }
}

impl MergeTeller for Tells {
    fn can_tell(&self) -> bool {
        self.can
    }

    fn tell(&self, chat: &str, merge: &CarriedMerge<'_>, ending: &MergeEnding) -> bool {
        self.told.lock().unwrap().push((
            chat.to_owned(),
            merge.pushed_by.map(str::to_owned),
            ending.clone(),
        ));
        self.keeps
    }

    fn will_queue(&self, chat: &str, merge: &CarriedMerge<'_>) -> Result<(), Unlisted> {
        assert_eq!(chat, "lasting");
        if let Some(unlisted) = &self.unlisted {
            return Err(unlisted.clone());
        }
        self.listed.lock().unwrap().push((merge.request, None));
        Ok(())
    }

    fn queue_answered(&self, _: &str, merge: &CarriedMerge<'_>, ending: &MergeEnding) {
        let answered = (merge.request, Some(ending.clone()));
        self.listed.lock().unwrap().push(answered);
    }
}

/// Request 7's merge, or its place in the merge queue where it `queues`.
fn carried(queues: bool) -> Merging {
    Merging::Carried {
        request: 7,
        head: "1".repeat(40),
        voucher: "01JB0000000000000000000009".to_owned(),
        pushed_by: Some("task".to_owned()),
        base: "main".to_owned(),
        queues,
    }
}

/// #11202: a request is listed as queued before its enqueue is sent, and the list is told how the
/// forge answered, whatever became of the person's Update. A merge that queues nothing is not listed.
#[test]
fn an_enqueue_is_listed_before_it_is_sent_and_answered_after() {
    enforcement::set_in_the_app_for_this_test(true);
    for keeps in [true, false] {
        let root = tempfile::tempdir().expect("a project");
        let teller = Tells::of(true, keeps, None);
        let stance = teller.stance(root.path());
        let send = |queues| stance.forwarded("run-1", "github.com", "acme/app", &carried(queues));
        assert_eq!(send(false), Ok(()));
        assert_eq!(*teller.listed.lock().unwrap(), []);
        assert_eq!(send(true), Ok(()));
        assert_eq!(*teller.listed.lock().unwrap(), [(7, None)]);
        for ending in [MergeEnding::NoAnswer, MergeEnding::refused_with(422)] {
            for queues in [false, true] {
                let merging = carried(queues);
                stance.answered("run-1", "github.com", "acme/app", &merging, &ending);
            }
            let last = teller.listed.lock().unwrap().pop();
            assert_eq!(last, Some((7, Some(ending))), "its Update kept: {keeps}");
        }
        assert_eq!(*teller.listed.lock().unwrap(), [(7, None)]);
    }
}

/// #11202, #11212: an enqueue whose request can't be listed is held for the person, naming the file
/// where that is why, and leaves no line of a merge that was not sent. A merge that queues nothing
/// still goes.
#[test]
fn an_enqueue_that_cannot_be_listed_is_held_for_the_person() {
    enforcement::set_in_the_app_for_this_test(true);
    for (unlisted, why) in [
        (
            Unlisted::Unkept {
                list: Some("/data/merge-queued/0a1b.json".into()),
            },
            "purlis can't write its list of requests in a merge queue \
             (`/data/merge-queued/0a1b.json`), so it queues no request without the person.",
        ),
        (
            Unlisted::HeadMoving,
            "a push to this request's branch is on its way to the forge, so purlis doesn't queue it \
             without the person.",
        ),
        (
            Unlisted::OpenedAgain {
                list: Some("/data/merge-queued/0a1b.json".into()),
            },
            "the project was opened again since this chat started, and its list of requests in a \
             merge queue (`/data/merge-queued/0a1b.json`) is kept by that opening, so purlis queues \
             no request from here without the person.",
        ),
    ] {
        let root = tempfile::tempdir().expect("a project");
        let teller = Tells::of(true, true, Some(unlisted));
        let stance = teller.stance(root.path());
        let send = |queues| stance.forwarded("run-1", "github.com", "acme/app", &carried(queues));
        let held = send(true).expect_err("held");
        assert_eq!(
            held.said(),
            format!("Held whatever `guards.merge` says: {why}")
        );
        let log = enforcement::log_file(root.path(), "lasting").expect("a log file");
        assert!(!log.exists(), "no line");
        assert_eq!(send(false), Ok(()));
    }
}

/// #11202: an enqueue that is listed and then not sent, since its line can't be written, is listed no
/// more.
#[test]
fn an_enqueue_whose_line_cannot_be_written_is_taken_off_the_list() {
    enforcement::set_in_the_app_for_this_test(true);
    let root = tempfile::tempdir().expect("a project");
    let log = enforcement::log_file(root.path(), "lasting").expect("a log file");
    std::fs::create_dir_all(&log).expect("a folder where the log would be");
    let teller = Tells::of(true, true, None);
    let sent =
        teller
            .stance(root.path())
            .forwarded("run-1", "github.com", "acme/app", &carried(true));
    assert!(
        matches!(sent, Err(MergeHeldBy::LogUnwritten { .. })),
        "{sent:?}"
    );
    let listed = teller.listed.lock().unwrap().clone();
    assert_eq!(listed.len(), 2, "{listed:?}");
    assert!(
        matches!(&listed[1], (7, Some(MergeEnding::Refused(_)))),
        "{listed:?}"
    );
}

/// #10662: no merge goes without the person where they could not be told of it, and one they were
/// not told of keeps its line open.
#[test]
fn a_merge_the_person_cannot_be_told_of_is_held_and_one_not_told_keeps_its_line_open() {
    enforcement::set_in_the_app_for_this_test(true);
    let merging = carried(false);
    for (can, keeps, lines) in [(false, true, 0), (true, false, 1), (true, true, 2)] {
        let root = tempfile::tempdir().expect("a project");
        let teller = Tells::of(can, keeps, None);
        let stance = teller.stance(root.path());
        let sent = stance.forwarded("run-1", "github.com", "acme/app", &merging);
        if can {
            assert_eq!(sent, Ok(()));
            let ending = MergeEnding::Merged;
            stance.answered("run-1", "github.com", "acme/app", &merging, &ending);
            let told = ("lasting".to_owned(), Some("task".to_owned()), ending);
            assert_eq!(*teller.told.lock().unwrap(), [told]);
        } else {
            assert_eq!(sent, Err(MergeHeldBy::UpdateUnkept));
        }
        let log = enforcement::log_file(root.path(), "lasting").expect("a log file");
        let written = std::fs::read_to_string(log).unwrap_or_default();
        assert_eq!(written.lines().count(), lines, "{written}");
    }
}

/// Taking a request out of the queue merges nothing, so a log that takes no line holds none of
/// it, and `off` writes nothing of it.
#[test]
fn a_dequeue_is_sent_whatever_becomes_of_its_line() {
    use crate::enforcement::MOST_LINES;
    let dequeue = serde_json::json!({
        "query": "mutation{ dequeuePullRequest(input:{id:\"PR_7\"}){ clientMutationId } }"
    })
    .to_string();
    for (mode, before, after) in [
        ("log", 0, 1),
        ("off", 0, 0),
        ("log", MOST_LINES, MOST_LINES),
    ] {
        let (root, _home) = accepted(mode);
        a_log_of(root.path(), before);
        let out = sent_by_its_owner(
            PolicyMergeStance::for_chat(root.path(), telling(ChatFloors::fixed(None))),
            None,
            ("POST", "/graphql", &dequeue),
        );
        assert!(matches!(out, Outcome::Forward(_)), "{mode}: {out:?}");
        assert_eq!(on_disk(root.path()).lines().count(), after, "{mode}");
    }
}

/// The line as builds before #10657 read it: this struct is theirs, frozen.
#[derive(Debug, PartialEq, serde::Deserialize)]
struct LoggedBefore {
    at: String,
    rule: String,
    family: String,
    chat: String,
    #[serde(default)]
    host: Option<String>,
}

#[test]
fn an_older_build_still_reads_a_carried_merges_line() {
    let (root, _home) = accepted("log");
    let (out, _) = merged(root.path());
    assert!(matches!(out, Outcome::Forward(_)), "{out:?}");
    let text = on_disk(root.path());
    assert!(text.contains("\"request\":7"), "{text}");
    assert!(
        text.contains("\"voucher\":\"01JB0000000000000000000009\""),
        "{text}"
    );
    let text = text.trim_end();
    // With every field a later line may hold.
    let whole = text.replace('}', ",\"ending\":\"merged\"}");
    for line in [text, &whole] {
        let read: LoggedBefore = serde_json::from_str(line).expect("an older build reads it");
        assert!(!read.at.is_empty());
        assert_eq!(
            read,
            LoggedBefore {
                at: read.at.clone(),
                rule: "merge-hold".to_owned(),
                family: "guards.merge".to_owned(),
                chat: "chat-1".to_owned(),
                host: Some("github.com/acme/app".to_owned()),
            }
        );
    }
}
