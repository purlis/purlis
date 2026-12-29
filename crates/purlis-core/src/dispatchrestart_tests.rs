// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;

/// The home volume a runner left behind keeps its conversations in, as a test names it.
const HOME_LEFT: &str = "purlis-runner-builds-home";
const CONTAINER_LEFT: &str = "c0ffee";
use crate::dispatchrecord::{Asker, Opening, Worker};
use crate::harness::SessionId;
use crate::reopen::{HandedFrom, Identity};

const STEWARD: u32 = 3;
const TASK: u32 = 7;
const STEWARD_ID: &str = "01K6ASKER0000000000000000A";
const TASK_ID: &str = "01K6W0RKER000000000000000B";
const OTHER_ID: &str = "01K60THER0000000000000000C";
const BRIEF: &str = "# Check prod\nIs the rollout healthy?";
/// The folder the task was started in: one outside the project, which a record names whole.
const WORKED_IN: &str = "/work/alpha";

fn project() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    (dir, root)
}

fn at(time: &str) -> jiff::Timestamp {
    str::parse::<jiff::Timestamp>(time).unwrap()
}

fn alpha() -> Place {
    Place::Workspace("alpha".to_owned())
}

/// The chat the person started, as the record of open chats has it.
fn the_steward() -> Chat {
    Chat {
        program: "claude".to_owned(),
        name: "3".to_owned(),
        persona: Some("steward".to_owned()),
        profile: Some("work".to_owned()),
        number: Some(STEWARD),
        resume: Some(SessionId::new("conv-steward").unwrap()),
        identity: Identity {
            id: Some(STEWARD_ID.to_owned()),
            ..Identity::default()
        },
        ..Chat::default()
    }
}

/// The task the steward chat dispatched, which still owes its report.
fn the_task() -> Chat {
    Chat {
        program: "claude".to_owned(),
        name: TASK.to_string(),
        label: Some("check prod".to_owned()),
        persona: Some("devops".to_owned()),
        profile: Some("work".to_owned()),
        number: Some(TASK),
        resume: Some(SessionId::new("conv-7").unwrap()),
        cwd: Some(PathBuf::from(WORKED_IN)),
        from: Some(HandedFrom {
            id: None,
            chat: STEWARD,
            name: "steward 3".to_owned(),
            workspace: alpha(),
            report: Owed::Due,
            mode: Mode::Task,
            depth: 1,
            root: Some(STEWARD_ID.to_owned()),
            above: None,
            by_person: false,
            long: false,
            policy: None,
        }),
        identity: Identity {
            id: Some(TASK_ID.to_owned()),
            ..Identity::default()
        },
        ..Chat::default()
    }
}

fn recorded(chats: Vec<Chat>) -> reopen::Record {
    reopen::Record {
        chats,
        dealt: 20,
        ..reopen::Record::default()
    }
}

fn opening(brief: &str) -> Opening {
    Opening {
        mode: dispatchrecord::Mode::Task,
        asker: Asker {
            chat: ChatRef {
                chat: STEWARD,
                id: Some(STEWARD_ID.to_owned()),
                name: "steward 3".to_owned(),
                persona: Some("steward".to_owned()),
            },
            workspace: Some("alpha".to_owned()),
            by_person: false,
            session_record: None,
            rest: Default::default(),
        },
        persona: Some("devops".to_owned()),
        worker: Worker {
            chat: ChatRef {
                chat: TASK,
                id: Some(TASK_ID.to_owned()),
                name: "check prod".to_owned(),
                persona: Some("devops".to_owned()),
            },
            harness: Some("claude".to_owned()),
            profile: Some("work".to_owned()),
            session_record: None,
            rest: Default::default(),
        },
        task: Some("check prod".to_owned()),
        place: dispatchrecord::Place {
            workspace: Some("alpha".to_owned()),
            folder: Some(WORKED_IN.to_owned()),
            worktree: None,
            rest: Default::default(),
        },
        brief: brief.to_owned(),
        report_owed: true,
    }
}

/// The app's own record of the dispatch that started the task, still running.
fn dispatched(root: &Path) -> dispatchrecord::Record {
    dispatchrecord::open(root, opening(BRIEF), at("2026-10-09T08:00:00Z")).unwrap()
}

/// The news of one task brought back and carrying on, chat `task`.
fn carries_on(task: u32) -> crate::wakeline::tasks::News {
    crate::wakeline::tasks::News {
        restored: vec![Restored {
            chat: task,
            standing: Standing::CarriesOn,
        }],
        reported: Vec::new(),
    }
}

fn numbers(chats: &[Chat]) -> Vec<u32> {
    chats.iter().filter_map(|chat| chat.number).collect()
}

// ---- what a launch does with a task that had not reported -------------------------------------

#[test]
fn a_working_task_is_brought_back_under_its_session_and_told_to_carry_on() {
    let (_d, root) = project();
    dispatched(&root);
    let record = recorded(vec![the_steward(), the_task()]);

    let launch = at_launch(&root, &record, &dispatchrecord::list(&root));

    // Both come back, and the task's entry is as it was: who asked, and what it owes.
    assert_eq!(launch.back, record);
    assert!(launch.not_resumed.is_empty());
    assert_eq!(launch.told(&the_task()).as_deref(), Some(CARRY_ON));
    // The chat that asked is told of its task, and nothing else (#5754).
    assert_eq!(launch.news(&the_steward()), carries_on(TASK));
}

#[test]
fn the_chain_above_a_task_comes_back_with_it_and_the_loop_rule_still_refuses() {
    // #1521 with #1513: a task brought back after a restart keeps the personas above it, so
    // its asking chat need not come back for the loop rule to hold. Devops, asked by steward,
    // asks for steward again: refused, though steward's chat is not in the record.
    let (_d, root) = project();
    for name in ["steward", "devops"] {
        let dir = root.join("personas").join(name);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("persona.md"),
            format!("---\nname: {name}\ndescription: d\n---\n# {name}\n"),
        )
        .unwrap();
    }
    std::fs::write(crate::names::manifest(&root), "").unwrap();
    std::fs::create_dir_all(root.join("workspaces/alpha")).unwrap();
    dispatched(&root);
    let mut task = the_task();
    if let Some(from) = task.from.as_mut() {
        from.above = Some(vec![Some("steward".to_owned())]);
    }

    let launch = at_launch(
        &root,
        &recorded(vec![task.clone()]),
        &dispatchrecord::list(&root),
    );

    assert_eq!(launch.back.chats, [task.clone()]);
    let back = &launch.back.chats[0];
    assert_eq!(
        back.from.as_ref().and_then(|from| from.above.clone()),
        Some(vec![Some("steward".to_owned())])
    );
    let grants = crate::dispatchgrant::InForce {
        you: vec![crate::dispatchgrant::Pair::new("devops", "steward").unwrap()],
        ..Default::default()
    };
    let asked = crate::dispatchdecision::asked_by_a_chat(
        &root,
        TASK,
        Some("steward"),
        &crate::dispatchdecision::Moment {
            open: &[(TASK, back)],
            working: &|_| true,
            default: None,
            grants: &grants,
            profile: None,
            by: crate::dispatchdecision::By::Chat,
            mode: crate::dispatchdecision::Mode::Task,
            counted: crate::dispatchdecision::Counted::Tasks,
            works_in: None,
            session_tokens: &|| 0,
        },
    );
    assert_eq!(
        asked.decision,
        crate::dispatchdecision::Decision::Refused(crate::dispatchdecision::Refused::Limit(
            crate::dispatchlimits::Refused::Loop("steward".to_owned())
        ))
    );
}

#[test]
fn the_order_the_two_come_back_in_changes_nothing() {
    let (_d, root) = project();
    dispatched(&root);
    let running = dispatchrecord::list(&root);
    let asker_first = at_launch(&root, &recorded(vec![the_steward(), the_task()]), &running);
    let task_first = at_launch(&root, &recorded(vec![the_task(), the_steward()]), &running);

    assert_eq!(numbers(&asker_first.back.chats), [STEWARD, TASK]);
    assert_eq!(numbers(&task_first.back.chats), [TASK, STEWARD]);
    for launch in [&asker_first, &task_first] {
        assert_eq!(launch.told(&the_task()).as_deref(), Some(CARRY_ON));
        assert_eq!(launch.news(&the_steward()), carries_on(TASK));
        assert!(launch.is_a_listed_task(TASK_ID));
    }
}

#[test]
fn what_a_restored_task_is_told_is_purlis_s_sentence_and_never_its_brief() {
    assert!(CARRY_ON.starts_with("purlis: "), "{CARRY_ON}");
    assert!(!CARRY_ON.contains("rollout"));
    // It is a harness's first message, so it is held to what one may be.
    assert_eq!(crate::handoff::bad_message(CARRY_ON), None);
    assert!(!CARRY_ON.contains('\n'));
}

#[test]
fn a_task_with_no_conversation_to_resume_is_left_out_and_not_started_on_its_brief() {
    let (_d, root) = project();
    dispatched(&root);
    let lost = Chat {
        resume: None,
        ..the_task()
    };
    let showing = Chat {
        shows: Some(TASK),
        ..the_steward()
    };

    let launch = at_launch(
        &root,
        &recorded(vec![showing, lost.clone()]),
        &dispatchrecord::list(&root),
    );

    assert_eq!(numbers(&launch.back.chats), [STEWARD]);
    assert_eq!(launch.not_resumed, std::slice::from_ref(&lost));
    assert_eq!(launch.told(&lost), None);
    // The tab that showed it shows its own chat again.
    assert_eq!(launch.back.chats[0].shows, None);
}

/// #2006: a task the session host still runs from before the window went is the same program
/// at work. It comes back whatever its record says it could be resumed by, is told nothing (it
/// starts nothing, and forgot nothing), and its dispatch has not ended.
#[test]
fn a_task_the_session_host_still_runs_comes_back_as_it_is_and_is_told_nothing() {
    let (_d, root) = project();
    dispatched(&root);
    let lost = Chat {
        resume: None,
        profile: None,
        ..the_task()
    };
    for task in [lost, the_task()] {
        let record = recorded(vec![the_steward(), task.clone()]);

        let launch = at_launch_beside(&root, &record, &dispatchrecord::list(&root), &|chat| {
            chat.number == Some(TASK)
        });

        assert_eq!(launch.back, record, "{task:?}");
        assert!(launch.not_resumed.is_empty());
        assert_eq!(launch.told(&task), None);
        assert!(launch.is_a_listed_task(task.identity.id.as_deref().expect("an id")));
    }
}

#[test]
fn an_entry_the_dispatch_store_does_not_vouch_for_is_told_nothing() {
    let (_d, root) = project();
    // No dispatch record at all: the entry alone says it is a task.
    let record = recorded(vec![the_steward(), the_task()]);
    let launch = at_launch(&root, &record, &dispatchrecord::list(&root));
    assert_eq!(launch.back, record);
    assert_eq!(launch.told(&the_task()), None);
    assert!(!launch.is_a_listed_task(TASK_ID));

    // A dispatch that has ended vouches for nothing either.
    let made = dispatched(&root);
    dispatchrecord::close(
        &root,
        &made.id,
        Ending::default(),
        at("2026-10-09T08:05:00Z"),
    )
    .unwrap();
    let launch = at_launch(&root, &record, &dispatchrecord::list(&root));
    assert_eq!(launch.told(&the_task()), None);
}

#[test]
fn an_entry_that_names_another_chat_as_its_asker_is_told_nothing_and_never_reported_for() {
    let (_d, root) = project();
    dispatched(&root);
    // The entry was changed on disk to name chat 5 as the chat that asked. The dispatch
    // store says the steward chat asked, so nothing is acted on.
    let other = Chat {
        number: Some(5),
        identity: Identity {
            id: Some(OTHER_ID.to_owned()),
            ..Identity::default()
        },
        ..the_steward()
    };
    let mut bent = the_task();
    bent.from.as_mut().unwrap().chat = 5;
    let lost = Chat {
        resume: None,
        ..bent.clone()
    };

    let running = dispatchrecord::list(&root);
    let launch = at_launch(
        &root,
        &recorded(vec![the_steward(), other.clone(), bent.clone()]),
        &running,
    );
    assert_eq!(launch.told(&bent), None);
    assert!(!launch.is_a_listed_task(TASK_ID));

    // With no conversation it comes back as the chat it was: nothing is reported to chat 5.
    let launch = at_launch(&root, &recorded(vec![the_steward(), other, lost]), &running);
    assert!(launch.not_resumed.is_empty());
    assert_eq!(numbers(&launch.back.chats), [STEWARD, 5, TASK]);
}

#[test]
fn a_task_that_has_reported_or_was_handed_its_work_is_not_told_to_carry_on() {
    let (_d, root) = project();
    dispatched(&root);
    let running = dispatchrecord::list(&root);
    let mut reported = the_task();
    reported.from.as_mut().unwrap().report = Owed::Sent;
    let mut handoff = the_task();
    handoff.from.as_mut().unwrap().mode = Mode::Handoff;
    for chat in [reported, handoff] {
        let launch = at_launch(
            &root,
            &recorded(vec![the_steward(), chat.clone()]),
            &running,
        );
        assert_eq!(launch.told(&chat), None);
        assert!(launch.not_resumed.is_empty());
    }
}

#[test]
fn a_task_whose_asker_is_gone_carries_on_or_ends_and_one_the_person_started_is_never_left_out() {
    let (_d, root) = project();
    dispatched(&root);
    let running = dispatchrecord::list(&root);
    // The chat that asked closed before the quit: the task is alone in the record.
    let launch = at_launch(&root, &recorded(vec![the_task()]), &running);
    assert_eq!(launch.told(&the_task()).as_deref(), Some(CARRY_ON));
    assert!(!launch.is_a_listed_task(TASK_ID));
    // With no conversation it would come back blank, owing a report it could not know of: it
    // has ended by itself, as one listed under its asker has (F3).
    let lost = Chat {
        resume: None,
        ..the_task()
    };
    let launch = at_launch(&root, &recorded(vec![lost.clone()]), &running);
    assert!(launch.back.chats.is_empty());
    assert_eq!(launch.not_resumed, std::slice::from_ref(&lost));

    // A task the person started from the steward chat's tab is their conversation.
    let mut theirs = the_task();
    theirs.from.as_mut().unwrap().by_person = true;
    theirs.resume = None;
    let launch = at_launch(&root, &recorded(vec![the_steward(), theirs]), &running);
    assert!(launch.not_resumed.is_empty());
    assert!(!launch.is_a_listed_task(TASK_ID));
}

// ---- a task a launch could not bring back -----------------------------------------------------

#[test]
fn a_task_that_cannot_be_resumed_has_ended_by_itself_and_its_asker_is_told_once() {
    let (_d, root) = project();
    let made = dispatched(&root);
    let lost = Chat {
        resume: None,
        ..the_task()
    };

    let ended = end_at_launch(
        &root,
        &lost,
        Some(STEWARD_ID),
        NotBack::NoConversation,
        at("2026-10-09T09:00:00Z"),
    )
    .unwrap()
    .expect("it is settled");

    assert_eq!((ended.asker, ended.task), (STEWARD, Some(TASK)));
    assert_eq!(ended.name, "check prod");
    // Left for the asking chat's own next turn, in the words a task whose program ended is
    // reported for.
    let told = handback::take(&root, For::Chat(STEWARD));
    assert_eq!(told, std::slice::from_ref(&ended.report));
    let task = told[0].task.as_ref().expect("a task's report");
    assert!(task.unreported);
    assert_eq!(task.outcome, handback::Outcome::Failed);
    assert_eq!(told[0].summary, handback::UNREPORTED);
    assert_eq!(told[0].to, "steward 3");
    // Its dispatch record ended, in purlis's word, and says why.
    let record = dispatchrecord::read(&root, &made.id).unwrap();
    assert!(!record.running());
    assert_eq!(
        dispatchrecord::Finished::of(&record),
        Some(dispatchrecord::Finished::EndedWithoutAReport)
    );
    assert_eq!(
        record.report.as_ref().unwrap().text,
        "ended without a report: purlis was restarted, and its harness had named no \
         conversation to bring back"
    );
    assert_eq!(record.undelivered, None);
    assert!(dispatchrecord::sound(&record));

    // A second look at the same task tells nobody a second time.
    let again = end_at_launch(
        &root,
        &lost,
        Some(STEWARD_ID),
        NotBack::NoConversation,
        at("2026-10-09T09:00:01Z"),
    )
    .unwrap();
    assert_eq!(again, None);
    assert!(handback::take(&root, For::Chat(STEWARD)).is_empty());
}

#[test]
fn a_task_the_person_let_go_keeps_its_conversation_for_a_reopen_and_says_why() {
    let (_d, root) = project();
    let made = dispatched(&root);

    let ended = end_at_launch(
        &root,
        &the_task(),
        Some(STEWARD_ID),
        NotBack::LetGo,
        at("2026-10-09T09:00:00Z"),
    )
    .unwrap();

    assert!(ended.is_some());
    let record = dispatchrecord::read(&root, &made.id).unwrap();
    assert_eq!(record.conversation.as_deref(), Some("conv-7"));
    assert_eq!(
        record.report.as_ref().unwrap().text,
        "ended without a report: purlis was restarted, it could not be started again, and the \
         person let it go"
    );
}

#[test]
fn a_task_that_cannot_be_resumed_while_its_asker_is_not_open_is_kept_for_the_workspace() {
    let (_d, root) = project();
    let made = dispatched(&root);

    let ended = end_at_launch(
        &root,
        &the_task(),
        None,
        NotBack::NoConversation,
        at("2026-10-09T09:00:00Z"),
    )
    .unwrap()
    .expect("it is settled");

    assert_eq!(ended.file, None);
    assert!(handback::take(&root, For::Chat(STEWARD)).is_empty());
    let record = dispatchrecord::read(&root, &made.id).unwrap();
    let kept = record
        .undelivered
        .as_ref()
        .and_then(|kept| kept.kept.clone())
        .expect("the record says where it was kept");
    assert!(kept.starts_with("workspace-alpha/"), "{kept}");
    assert_eq!(handback::take(&root, For::Place(&alpha())), [ended.report]);
}

#[test]
fn nothing_is_reported_for_an_entry_with_no_running_dispatch_of_its_own() {
    let (_d, root) = project();
    // The store has no record of it: the entry's word alone ends nothing and tells nobody.
    let said = end_at_launch(
        &root,
        &the_task(),
        Some(STEWARD_ID),
        NotBack::NoConversation,
        at("2026-10-09T09:00:00Z"),
    )
    .unwrap();
    assert_eq!(said, None);
    assert!(handback::take(&root, For::Chat(STEWARD)).is_empty());

    // And an entry with no id is matched to no dispatch by its number.
    dispatched(&root);
    let no_id = Chat {
        identity: Identity::default(),
        ..the_task()
    };
    let said = end_at_launch(
        &root,
        &no_id,
        Some(STEWARD_ID),
        NotBack::NoConversation,
        at("2026-10-09T09:00:00Z"),
    )
    .unwrap();
    assert_eq!(said, None);
    assert!(dispatchrecord::list(&root)[0].running());
}

// ---- no brief twice ---------------------------------------------------------------------------

#[test]
fn the_brief_a_restored_task_is_working_on_is_not_dispatched_again() {
    let (_d, root) = project();
    let made = dispatched(&root);
    let restored = dispatchrecord::list(&root);

    let already = dispatched_before(&restored, Some("devops"), BRIEF).expect("it is running");
    assert_eq!(already.id, made.id);

    // Another brief, or the same one to another persona, is a new task.
    assert_eq!(
        dispatched_before(&restored, Some("devops"), "Check staging"),
        None
    );
    assert_eq!(dispatched_before(&restored, Some("qa"), BRIEF), None);
    assert_eq!(dispatched_before(&restored, None, BRIEF), None);
    let said = not_again("check prod", TASK);
    assert!(
        said.starts_with(
            "purlis did not dispatch this a second time: the same brief is already running as \
             'check prod' (chat 7)."
        ),
        "{said}"
    );
    assert!(said.contains(" wait 7`"), "{said}");
    // It names every way a chat's run begins again, a /clear among them (F1), not only a
    // restart of purlis.
    assert!(
        said.contains("before it was last started again or cleared"),
        "{said}"
    );
}

#[test]
fn a_restored_task_that_has_ended_no_longer_stands_in_a_brief_s_way() {
    let (_d, root) = project();
    let made = dispatched(&root);
    dispatchrecord::close(
        &root,
        &made.id,
        Ending::default(),
        at("2026-10-09T08:05:00Z"),
    )
    .unwrap();

    assert_eq!(
        dispatched_before(&dispatchrecord::list(&root), Some("devops"), BRIEF),
        None
    );
}

#[test]
fn a_long_brief_is_compared_as_the_store_kept_it() {
    let (_d, root) = project();
    let long = "x".repeat(dispatchrecord::MOST_BRIEF_BYTES + 4096);
    dispatchrecord::open(&root, opening(&long), at("2026-10-09T08:00:00Z")).unwrap();

    assert!(dispatched_before(&dispatchrecord::list(&root), Some("devops"), &long).is_some());
}

// ---- a report whose asking chat has gone ------------------------------------------------------

/// The task reported `done` after its asking chat had closed: kept for the workspace, and its
/// record says it reached no chat.
fn reported_to_nobody(root: &Path) -> (dispatchrecord::Record, Handback) {
    let made = dispatched(root);
    let report = Handback {
        from: "check prod".to_owned(),
        from_workspace: alpha(),
        to: "steward 3".to_owned(),
        to_workspace: alpha(),
        summary: "The rollout is healthy.".to_owned(),
        task: Some(handback::Task {
            outcome: handback::Outcome::Done,
            changed: None,
            record: None,
            by_person: false,
            unreported: false,
            stepped_in: false,
            branch: None,
        }),
        answered: None,
        stopped: None,
    };
    let kept = handback::leave_at(root, For::Place(&alpha()), &report).unwrap();
    let kept = handback::kept_name(root, &kept).expect("a kept report has a name");
    assert!(dispatchrecord::kept_undelivered(root, &made.id, Some(&kept)).unwrap());
    dispatchrecord::close(
        root,
        &made.id,
        Ending {
            report: Some(Report {
                outcome: Outcome::Done,
                text: report.summary.clone(),
                changed: dispatchrecord::Changed::default(),
                rest: Default::default(),
            }),
            usage: None,
        },
        at("2026-10-09T08:30:00Z"),
    )
    .unwrap();
    (dispatchrecord::read(root, &made.id).unwrap(), report)
}

fn by_the_steward(record: &dispatchrecord::Record) -> bool {
    record.asker.chat.id.as_deref() == Some(STEWARD_ID)
}

#[test]
fn an_orphaned_task_s_report_is_kept_on_its_record_and_handed_to_its_asker_reopened() {
    let (_d, root) = project();
    let (record, report) = reported_to_nobody(&root);
    // Kept where the person finds it, whatever becomes of the copy for the workspace.
    assert_eq!(
        record.report.as_ref().unwrap().text,
        "The rollout is healthy."
    );
    assert!(record.undelivered.is_some());
    assert!(dispatchrecord::sound(&record));

    // The person reopens the chat that asked: taken back before it starts…
    let owing = take_back(&root, by_the_steward);
    assert_eq!(owing.len(), 1);
    assert_eq!(owing[0].report, report);
    assert!(
        handback::take(&root, For::Place(&alpha())).is_empty(),
        "the workspace's copy is gone, so the reopened chat's start does not read it too"
    );
    // …and left for its own next turn, under the number it has now.
    assert_eq!(hand_to(&root, &owing, 12).len(), 1);
    assert_eq!(handback::take(&root, For::Chat(12)), [report]);
    assert_eq!(
        dispatchrecord::read(&root, &record.id).unwrap().undelivered,
        None
    );

    // Once: a second reopen is handed nothing.
    assert!(take_back(&root, by_the_steward).is_empty());
}

/// Whose words the one report waiting for `whose` holds, as its file says.
fn whose_waits(root: &Path, whose: For<'_>) -> Vec<handback::Whose> {
    let waiting = handback::waiting(root, whose);
    assert_eq!(waiting.len(), 1);
    handback::whose_words(root, &waiting[0].folder, &[waiting[0].name.clone()])
}

#[test]
fn a_report_handed_over_late_or_kept_again_says_which_task_it_is_of() {
    let its = [handback::Whose::Chat(TASK_ID.to_owned())];
    let (_d, root) = project();
    let (record, _report) = reported_to_nobody(&root);
    let owing = take_back(&root, by_the_steward);

    give_back(&root, &owing);
    assert_eq!(whose_waits(&root, For::Place(&alpha())), its);

    let owing = take_back(&root, by_the_steward);
    assert_eq!(hand_to(&root, &owing, 12).len(), 1);
    assert_eq!(whose_waits(&root, For::Chat(12)), its);
    assert_eq!(record.worker.chat.id.as_deref(), Some(TASK_ID));
}

#[test]
fn a_report_another_chat_read_from_the_workspace_still_reaches_the_asker_reopened() {
    let (_d, root) = project();
    let (_record, report) = reported_to_nobody(&root);
    // A chat that started in the workspace meanwhile read the kept copy.
    assert_eq!(handback::take(&root, For::Place(&alpha())).len(), 1);

    let owing = take_back(&root, by_the_steward);

    assert_eq!(owing.len(), 1);
    assert_eq!(hand_to(&root, &owing, 12).len(), 1);
    assert_eq!(handback::take(&root, For::Chat(12)), [report]);
}

#[test]
fn another_chat_reopened_is_handed_nothing_of_it() {
    let (_d, root) = project();
    let (record, _report) = reported_to_nobody(&root);

    let owing = take_back(&root, |record| {
        record.asker.chat.id.as_deref() == Some(OTHER_ID)
    });

    assert!(owing.is_empty());
    assert_eq!(handback::take(&root, For::Place(&alpha())).len(), 1);
    assert!(
        dispatchrecord::read(&root, &record.id)
            .unwrap()
            .undelivered
            .is_some()
    );
}

#[test]
fn a_reopen_that_does_not_start_leaves_the_report_as_it_was() {
    let (_d, root) = project();
    let (record, report) = reported_to_nobody(&root);
    let owing = take_back(&root, by_the_steward);

    give_back(&root, &owing);

    let after = dispatchrecord::read(&root, &record.id).unwrap();
    let kept = after
        .undelivered
        .and_then(|kept| kept.kept)
        .expect("kept for the workspace again");
    assert!(kept.starts_with("workspace-alpha/"), "{kept}");
    // And the next reopen is handed it, once.
    let owing = take_back(&root, by_the_steward);
    assert_eq!(owing.len(), 1);
    assert_eq!(owing[0].report, report);
    assert!(handback::take(&root, For::Place(&alpha())).is_empty());
}

#[test]
fn a_kept_name_off_disk_that_is_not_one_purlis_gives_takes_nothing() {
    let (_d, root) = project();
    let (record, _report) = reported_to_nobody(&root);
    let good = record
        .undelivered
        .as_ref()
        .and_then(|kept| kept.kept.clone())
        .expect("a kept name");
    assert!(handback::a_kept_name(&good));
    // The same file's name in a chat's folder: that report is the chat's, never taken back.
    let a_chats = good.replacen("workspace-alpha/", "chat-3/", 1);
    for bad in [
        "../reopen.json",
        a_chats.as_str(),
        "workspace-alpha/../../x.json",
        "workspace-alpha/notakeptreport.json",
        "workspace-alpha",
    ] {
        assert!(!handback::a_kept_name(bad), "{bad}");
        assert!(!handback::withdraw(&root, bad), "{bad}");
    }
    // The real one is still there, untouched by any of them.
    assert_eq!(handback::take(&root, For::Place(&alpha())).len(), 1);
    // A record that names one is not one purlis draws.
    let mut bent = record.clone();
    bent.undelivered = Some(dispatchrecord::Undelivered {
        kept: Some("../reopen.json".to_owned()),
        rest: Default::default(),
    });
    assert!(!dispatchrecord::sound(&bent));
}

#[test]
fn what_purlis_said_in_a_task_s_place_is_rebuilt_in_purlis_s_shape() {
    let (_d, root) = project();
    let made = dispatched(&root);
    end_at_launch(
        &root,
        &the_task(),
        None,
        NotBack::NoConversation,
        at("2026-10-09T09:00:00Z"),
    )
    .unwrap();
    let record = dispatchrecord::read(&root, &made.id).unwrap();

    let told = report_of(&root, &record).expect("a report");

    // The fixed sentence, never the record's longer text: a file that claims purlis's voice
    // in any other words is dropped when it is read.
    assert_eq!(told.summary, handback::UNREPORTED);
    assert!(told.task.as_ref().unwrap().unreported);
    handback::leave(&root, For::Chat(12), &told).unwrap();
    assert_eq!(handback::take(&root, For::Chat(12)), [told]);
}

#[test]
fn a_task_the_person_stopped_is_told_as_a_stop_and_one_still_running_as_nothing() {
    let (_d, root) = project();
    let made = dispatched(&root);
    assert_eq!(report_of(&root, &made), None, "still running");
    dispatchrecord::close_by(
        &root,
        &made.id,
        Ending {
            report: Some(Report {
                outcome: Outcome::Stopped,
                text: handback::STOPPED.to_owned(),
                changed: dispatchrecord::Changed::default(),
                rest: Default::default(),
            }),
            usage: None,
        },
        Some(EndedBy::Person),
        at("2026-10-09T08:30:00Z"),
    )
    .unwrap();

    let told = report_of(&root, &dispatchrecord::read(&root, &made.id).unwrap()).expect("a word");

    assert!(told.task.is_none() && told.summary.is_empty());
    assert_eq!(
        told.stopped,
        Some(handback::Stopped {
            wrote: false,
            task: true,
            by_person: false,
            record: None,
            below: Vec::new(),
            limit: None,
            branch: None,
        })
    );
    handback::leave(&root, For::Chat(12), &told).unwrap();
    assert_eq!(handback::take(&root, For::Chat(12)), [told]);
}

// ---- after a launch, and a chat closing with reports unread -----------------------------------

#[test]
fn a_dispatch_whose_chat_neither_came_back_nor_waits_ends_and_is_kept_for_its_asker() {
    let (_d, root) = project();
    let made = dispatched(&root);

    // The person chose to start fresh: nothing came back, and nothing waits.
    assert_eq!(
        settle_after_launch(&root, |_| false, |_| false, at("2026-10-09T09:00:00Z")),
        1
    );

    let record = dispatchrecord::read(&root, &made.id).unwrap();
    assert_eq!(
        dispatchrecord::Finished::of(&record),
        Some(dispatchrecord::Finished::EndedWithoutAReport)
    );
    assert_eq!(
        record.undelivered,
        Some(dispatchrecord::Undelivered {
            kept: None,
            rest: Default::default(),
        })
    );
    // The chat that asked, brought back later, is told it ended without one.
    let owing = take_back(&root, by_the_steward);
    assert_eq!(owing.len(), 1);
    assert!(owing[0].report.task.as_ref().unwrap().unreported);
    assert_eq!(owing[0].asker.id.as_deref(), Some(STEWARD_ID));
}

#[test]
fn a_dispatch_whose_chat_came_back_is_left_running() {
    let (_d, root) = project();
    let made = dispatched(&root);

    let live = |worker: &ChatRef| worker.id.as_deref() == Some(TASK_ID);
    assert_eq!(
        settle_after_launch(
            &root,
            live,
            |record| live(&record.asker.chat),
            at("2026-10-09T09:00:00Z"),
        ),
        0
    );

    assert!(dispatchrecord::read(&root, &made.id).unwrap().running());
}

/// The task reported `done` to the steward chat's next turn, and its program was ended.
fn reported_and_left_for_the_steward(root: &Path) -> (dispatchrecord::Record, Handback) {
    let (record, report) = reported_to_nobody(root);
    // As `reported_to_nobody`, but the report was left for the chat and the record says nothing.
    handback::take(root, For::Place(&alpha()));
    dispatchrecord::delivered_late(root, &record.id).unwrap();
    handback::leave(root, For::Chat(STEWARD), &report).unwrap();
    (dispatchrecord::read(root, &record.id).unwrap(), report)
}

fn the_steward_ref() -> ChatRef {
    ChatRef {
        chat: STEWARD,
        id: Some(STEWARD_ID.to_owned()),
        name: "steward 3".to_owned(),
        persona: Some("steward".to_owned()),
    }
}

#[test]
fn a_report_its_asker_closed_without_reading_is_kept_for_it_should_it_be_reopened() {
    let (_d, root) = project();
    let (record, report) = reported_and_left_for_the_steward(&root);
    assert_eq!(record.undelivered, None);

    // The steward chat closes before its next turn: the report moves to its workspace.
    let moved = handback::orphan_kept(&root, STEWARD);
    assert_eq!(unread_at_close(&root, &the_steward_ref(), None, &moved), 1);

    let kept = dispatchrecord::read(&root, &record.id)
        .unwrap()
        .undelivered
        .and_then(|kept| kept.kept)
        .expect("named where it is kept");
    assert!(kept.starts_with("workspace-alpha/"), "{kept}");
    // Reopened, the steward chat is handed it, and the workspace is not handed it as well.
    let owing = take_back(&root, by_the_steward);
    assert_eq!(owing.len(), 1);
    assert_eq!(owing[0].report, report);
    assert!(handback::take(&root, For::Place(&alpha())).is_empty());
}

#[test]
fn a_chat_that_resumed_the_asker_and_closes_unread_keeps_the_report_owed_to_it() {
    // Review of #1546, F5: a Resume or a Reopen that ends at once, before its next turn read
    // what it was handed. The records name the chat it resumed.
    let (_d, root) = project();
    let (record, report) = reported_and_left_for_the_steward(&root);
    let moved_to = 12;
    handback::take(&root, For::Chat(STEWARD));
    handback::leave(&root, For::Chat(moved_to), &report).unwrap();
    let resumed = ChatRef {
        chat: moved_to,
        id: Some(OTHER_ID.to_owned()),
        ..the_steward_ref()
    };

    let moved = handback::orphan_kept(&root, moved_to);
    assert_eq!(unread_at_close(&root, &resumed, None, &moved), 0);
    assert_eq!(
        unread_at_close(&root, &resumed, Some(STEWARD_ID), &moved),
        1
    );

    assert!(
        dispatchrecord::read(&root, &record.id)
            .unwrap()
            .undelivered
            .is_some()
    );
}

#[test]
fn a_report_that_is_no_task_s_marks_nothing_at_close() {
    let (_d, root) = project();
    let (record, _report) = reported_and_left_for_the_steward(&root);
    handback::take(&root, For::Chat(STEWARD));
    // A handoff's report, from a chat of the same name, says nothing of how the task ended.
    let handoffs = Handback {
        from: "check prod".to_owned(),
        from_workspace: alpha(),
        to: "steward 3".to_owned(),
        to_workspace: alpha(),
        summary: "The rollout is healthy.".to_owned(),
        task: None,
        answered: None,
        stopped: None,
    };
    handback::leave(&root, For::Chat(STEWARD), &handoffs).unwrap();

    let moved = handback::orphan_kept(&root, STEWARD);
    assert_eq!(unread_at_close(&root, &the_steward_ref(), None, &moved), 0);
    // And another chat's close marks nothing of the steward chat's tasks.
    handback::leave(&root, For::Chat(5), &report_of(&root, &record).unwrap()).unwrap();
    let moved = handback::orphan_kept(&root, 5);
    let other = ChatRef {
        chat: 5,
        id: Some(OTHER_ID.to_owned()),
        ..the_steward_ref()
    };
    assert_eq!(unread_at_close(&root, &other, None, &moved), 0);
    assert_eq!(
        dispatchrecord::read(&root, &record.id).unwrap().undelivered,
        None
    );
}

#[test]
fn only_what_a_chat_dispatched_before_its_run_began_is_looked_among() {
    let (_d, root) = project();
    let minted_at = |time: &str| {
        ulid::Ulid::from_parts(u64::try_from(at(time).as_millisecond()).unwrap(), 1).to_string()
    };
    let made = dispatchrecord::open_as(
        &root,
        minted_at("2026-10-09T08:00:00.500Z"),
        opening(BRIEF),
        at("2026-10-09T08:00:00Z"),
    )
    .unwrap();
    let steward = ChatRef {
        chat: STEWARD,
        id: Some(STEWARD_ID.to_owned()),
        ..ChatRef::default()
    };
    let other = ChatRef {
        id: Some(OTHER_ID.to_owned()),
        ..steward.clone()
    };
    let all = || dispatchrecord::list(&root);

    // A run that began after the dispatch: the chat was started again since it asked.
    let since = made_before_its_run(all(), &steward, &minted_at("2026-10-09T08:10:00Z"));
    assert_eq!(
        since.iter().map(|one| &one.id).collect::<Vec<_>>(),
        [&made.id]
    );
    // The run that dispatched it, begun in the same second and before it, looks among none.
    let same = made_before_its_run(all(), &steward, &minted_at("2026-10-09T08:00:00.100Z"));
    assert!(same.is_empty());
    // Nor another chat's run, nor one that is not a run's id.
    assert!(made_before_its_run(all(), &other, &minted_at("2026-10-09T08:10:00Z")).is_empty());
    assert!(made_before_its_run(all(), &steward, "not a run").is_empty());
}

// ---- what the store vouches for (review of #1513) ---------------------------------------------

#[test]
fn a_second_entry_with_a_task_s_id_is_vouched_for_in_nothing_and_ends_nothing() {
    let (_d, root) = project();
    let made = dispatched(&root);
    // Two entries share the task's id; the second has no conversation.
    let copy = Chat {
        number: Some(9),
        resume: None,
        ..the_task()
    };

    let launch = at_launch(
        &root,
        &recorded(vec![the_steward(), the_task(), copy.clone()]),
        &dispatchrecord::list(&root),
    );

    assert_eq!(launch.told(&the_task()).as_deref(), Some(CARRY_ON));
    assert!(launch.not_resumed.is_empty(), "the copy ends no dispatch");
    assert_eq!(numbers(&launch.back.chats), [STEWARD, TASK, 9]);
    assert!(dispatchrecord::read(&root, &made.id).unwrap().running());
}

#[test]
fn an_entry_that_runs_as_another_persona_than_its_dispatch_is_told_nothing() {
    let (_d, root) = project();
    dispatched(&root);
    let bent = Chat {
        persona: Some("steward".to_owned()),
        ..the_task()
    };

    let launch = at_launch(
        &root,
        &recorded(vec![the_steward(), bent.clone()]),
        &dispatchrecord::list(&root),
    );

    assert_eq!(launch.told(&bent), None);
    assert!(launch.not_resumed.is_empty());
}

#[test]
fn a_task_on_no_profile_cannot_be_told_to_carry_on_and_has_ended() {
    // F5: a first message travels only with a profile's start.
    let (_d, root) = project();
    dispatched(&root);
    let bare = Chat {
        profile: None,
        ..the_task()
    };

    let launch = at_launch(
        &root,
        &recorded(vec![the_steward(), bare.clone()]),
        &dispatchrecord::list(&root),
    );

    assert_eq!(launch.not_resumed, std::slice::from_ref(&bare));
    assert_eq!(numbers(&launch.back.chats), [STEWARD]);
}

#[test]
fn a_chat_under_the_asker_s_number_that_is_not_the_store_s_asker_is_not_told() {
    let (_d, root) = project();
    let made = dispatched(&root);

    let ended = end_at_launch(
        &root,
        &the_task(),
        Some(OTHER_ID),
        NotBack::NoConversation,
        at("2026-10-09T09:00:00Z"),
    )
    .unwrap()
    .expect("it is settled");

    // Nothing for the chat under that number: kept for the store's asker, by its own words.
    assert_eq!(ended.file, None);
    assert!(handback::take(&root, For::Chat(STEWARD)).is_empty());
    assert_eq!(ended.report.to, "steward 3");
    assert!(
        dispatchrecord::read(&root, &made.id)
            .unwrap()
            .undelivered
            .is_some()
    );
}

#[test]
fn two_reopens_at_once_hand_a_report_over_once_between_them() {
    // F6: the claim is under the store's lock, so two threads racing hand it over once.
    let (_d, root) = project();
    reported_to_nobody(&root);
    let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
    let racers: Vec<_> = [12, 13]
        .into_iter()
        .map(|chat| {
            let (root, barrier) = (root.clone(), std::sync::Arc::clone(&barrier));
            std::thread::spawn(move || {
                barrier.wait();
                let owing = take_back(&root, by_the_steward);
                hand_to(&root, &owing, chat).len()
            })
        })
        .collect();

    let handed: usize = racers
        .into_iter()
        .map(|racer| racer.join().expect("it ran"))
        .sum();

    assert_eq!(handed, 1);
    let read =
        handback::take(&root, For::Chat(12)).len() + handback::take(&root, For::Chat(13)).len();
    assert_eq!(read, 1);
}

// ---- a hand-over that does not finish (#1546) -------------------------------------------------

#[test]
fn a_start_that_never_finished_leaves_the_report_owed_on_its_record_and_the_next_reopen_has_it() {
    let (_d, root) = project();
    let (record, report) = reported_to_nobody(&root);

    // Taken back as the chat that asked starts, and the app dies before the start ends.
    let _lost = take_back(&root, by_the_steward);

    // The workspace's copy is gone, and the record still says the report is owed.
    assert!(handback::take(&root, For::Place(&alpha())).is_empty());
    assert!(
        dispatchrecord::read(&root, &record.id)
            .unwrap()
            .undelivered
            .is_some()
    );
    // The next reopen is handed it, from the record, once.
    let owing = take_back(&root, by_the_steward);
    assert_eq!(hand_to(&root, &owing, 12).len(), 1);
    assert_eq!(handback::take(&root, For::Chat(12)), [report]);
    assert!(take_back(&root, by_the_steward).is_empty());
}

#[test]
fn a_start_died_in_then_a_refused_start_keeps_the_report_for_its_workspace_again() {
    // Review of #1546, M1: the app dies while the chat that asked starts; at the next launch
    // that chat's start is refused, and the person lets it go. The workspace is still where
    // the report waits, as it was before the chat was reopened.
    let (_d, root) = project();
    let (record, report) = reported_to_nobody(&root);
    let _died_in = take_back(&root, by_the_steward);
    assert!(handback::take(&root, For::Place(&alpha())).is_empty());

    // The next launch takes it for the chat, whose start is refused.
    let refused = take_back(&root, by_the_steward);
    give_back(&root, &refused);

    // Forgotten from here, the chat never comes back: the report waits for the workspace,
    // under the name its record gives.
    let kept = dispatchrecord::read(&root, &record.id)
        .unwrap()
        .undelivered
        .and_then(|owed| owed.kept)
        .expect("kept for the workspace again");
    assert!(handback::still_kept(&root, &kept), "{kept}");
    assert_eq!(handback::take(&root, For::Place(&alpha())), [report]);
}

#[test]
fn a_hand_over_that_cannot_be_written_is_given_back() {
    let (_d, root) = project();
    let (record, report) = reported_to_nobody(&root);
    let owing = take_back(&root, by_the_steward);
    // Chat 12's folder cannot be made: a file has its name.
    std::fs::create_dir_all(handback::dir(&root)).unwrap();
    let blocked = handback::dir(&root).join("chat-12");
    std::fs::write(&blocked, "").unwrap();

    assert_eq!(hand_to(&root, &owing, 12).len(), 0);

    // Owed again on its record, and kept for its workspace again.
    let kept = dispatchrecord::read(&root, &record.id)
        .unwrap()
        .undelivered
        .and_then(|owed| owed.kept)
        .expect("kept for the workspace again");
    assert!(kept.starts_with("workspace-alpha/"), "{kept}");
    // And the next reopen that can be written to is handed it, once.
    std::fs::remove_file(&blocked).unwrap();
    let owing = take_back(&root, by_the_steward);
    assert!(handback::take(&root, For::Place(&alpha())).is_empty());
    assert_eq!(hand_to(&root, &owing, 12).len(), 1);
    assert_eq!(handback::take(&root, For::Chat(12)), [report]);
}

#[test]
fn a_start_given_back_after_another_reopen_handed_it_over_keeps_nothing_again() {
    let (_d, root) = project();
    let (record, _report) = reported_to_nobody(&root);
    let first = take_back(&root, by_the_steward);
    let second = take_back(&root, by_the_steward);

    // The second started and was handed it; the first did not start.
    assert_eq!(hand_to(&root, &second, 12).len(), 1);
    give_back(&root, &first);

    assert!(handback::take(&root, For::Place(&alpha())).is_empty());
    assert_eq!(
        dispatchrecord::read(&root, &record.id).unwrap().undelivered,
        None
    );
}

#[test]
fn a_copy_kept_again_while_another_reopen_started_goes_with_its_claim() {
    let (_d, root) = project();
    let (_record, report) = reported_to_nobody(&root);
    let first = take_back(&root, by_the_steward);
    let second = take_back(&root, by_the_steward);

    // The first did not start, and kept it for the workspace again; the second then started.
    give_back(&root, &first);
    assert_eq!(hand_to(&root, &second, 12).len(), 1);

    assert!(handback::take(&root, For::Place(&alpha())).is_empty());
    assert_eq!(handback::take(&root, For::Chat(12)), [report]);
}

// ---- what a launch believes, held to the record (#1546) ---------------------------------------

#[test]
fn an_entry_on_another_profile_or_in_another_folder_than_its_dispatch_is_told_nothing() {
    let (_d, root) = project();
    let made = dispatched(&root);
    let elsewhere = Chat {
        cwd: Some(root.join("workspaces/beta")),
        ..the_task()
    };
    let another_profile = Chat {
        profile: Some("other".to_owned()),
        ..the_task()
    };

    for bent in [elsewhere, another_profile] {
        let launch = at_launch(
            &root,
            &recorded(vec![the_steward(), bent.clone()]),
            &dispatchrecord::list(&root),
        );
        assert_eq!(launch.told(&bent), None, "{bent:?}");
        assert!(!launch.is_a_listed_task(TASK_ID));
        assert!(launch.not_resumed.is_empty());
    }
    assert!(dispatchrecord::read(&root, &made.id).unwrap().running());
}

#[test]
fn a_task_whose_dispatch_ended_meanwhile_is_no_longer_at_work() {
    let (_d, root) = project();
    let made = dispatched(&root);
    assert!(still_at_work(
        &root,
        &dispatchrecord::list(&root),
        &the_task()
    ));

    // Another hand ended its record while it waited to start again.
    dispatchrecord::close(
        &root,
        &made.id,
        Ending::default(),
        at("2026-10-09T08:05:00Z"),
    )
    .unwrap();

    assert!(!still_at_work(
        &root,
        &dispatchrecord::list(&root),
        &the_task()
    ));
}

#[test]
fn a_task_settled_as_the_project_opens_is_kept_for_the_chat_that_asked() {
    // The record of open chats does not bring the task back: it has ended, and the chat that
    // asked is told when it comes back, as after a launch.
    let (_d, root) = project();
    let made = dispatched(&root);

    assert_eq!(
        dispatchrecord::settle_on_open(&root, at("2026-10-09T09:00:00Z")),
        1
    );

    assert!(
        dispatchrecord::read(&root, &made.id)
            .unwrap()
            .undelivered
            .is_some()
    );
    let owing = take_back(&root, by_the_steward);
    assert_eq!(owing.len(), 1);
    assert!(owing[0].report.task.as_ref().unwrap().unreported);
}

// ---- the wake line a launch hands out (#5747) --------------------------------------------------

/// `chat`, recorded as its turn ended with one background shell of its own in flight.
fn with_a_shell(chat: Chat) -> Chat {
    Chat {
        own_work: Some(crate::ownwork::OwnWork {
            shells: 1,
            until: Some(1_000),
            ..crate::ownwork::OwnWork::default()
        }),
        ..chat
    }
}

#[test]
fn a_chat_brought_back_with_a_shell_it_had_left_running_is_told_the_restart_ended_it() {
    let (_d, root) = project();
    let record = recorded(vec![with_a_shell(the_steward())]);

    let launch = at_launch(&root, &record, &dispatchrecord::list(&root));

    let told = launch
        .told(&with_a_shell(the_steward()))
        .expect("a wake line");
    assert!(told.starts_with("purlis: purlis was restarted"), "{told}");
    assert!(told.contains("1 background shell"), "{told}");
}

/// A chat the host kept is reattached, which types nothing (the app's
/// `a_window_crash_within_its_grace_types_no_wake_line_into_the_chat_the_host_kept`). Where
/// the host no longer has it by its turn to start, it is started after all, its work gone, and
/// what it is started with says so (#5752).
#[test]
fn a_chat_the_host_kept_running_is_told_what_ended_should_it_be_started_after_all() {
    let (_d, root) = project();
    let record = recorded(vec![with_a_shell(the_steward())]);

    let launch = at_launch_beside(&root, &record, &dispatchrecord::list(&root), &|_| true);

    let told = launch
        .told(&with_a_shell(the_steward()))
        .expect("a wake line for a start");
    assert!(told.contains("1 background shell"), "{told}");
}

#[test]
fn a_chat_started_fresh_is_told_nothing_of_work_from_a_conversation_it_does_not_have() {
    let (_d, root) = project();
    let fresh = Chat {
        resume: None,
        ..with_a_shell(the_steward())
    };
    let launch = at_launch(&root, &recorded(vec![fresh.clone()]), &[]);

    assert_eq!(launch.told(&fresh), None);
}

#[test]
fn a_task_owing_its_report_with_a_shell_running_gets_one_wake_line_that_carries_on() {
    let (_d, root) = project();
    dispatched(&root);
    let record = recorded(vec![the_steward(), with_a_shell(the_task())]);

    let launch = at_launch(&root, &record, &dispatchrecord::list(&root));

    let told = launch.told(&with_a_shell(the_task())).expect("a wake line");
    assert!(told.starts_with(CARRY_ON), "{told}");
    assert!(told.contains("1 background shell"), "{told}");
}

// ---- what the chat that asked is told of its tasks (#5754) -----------------------------------

#[test]
fn the_asker_brought_back_is_told_of_its_task_by_number_and_standing() {
    let (_d, root) = project();
    dispatched(&root);
    let record = recorded(vec![the_steward(), the_task()]);

    let launch = at_launch(&root, &record, &dispatchrecord::list(&root));

    let told = launch.told(&the_steward()).expect("a wake line");
    assert!(told.starts_with("purlis: purlis was restarted"), "{told}");
    assert!(
        told.contains("chat 7: brought back on its conversation, carrying on"),
        "{told}"
    );
}

#[test]
fn the_asker_of_a_task_the_host_kept_running_is_told_it_still_runs() {
    let (_d, root) = project();
    dispatched(&root);
    let record = recorded(vec![the_steward(), the_task()]);

    let launch = at_launch_beside(&root, &record, &dispatchrecord::list(&root), &|chat| {
        chat.number == Some(TASK)
    });

    assert_eq!(
        launch.news(&the_steward()).restored,
        [Restored {
            chat: TASK,
            standing: Standing::KeptRunning
        }]
    );
}

#[test]
fn the_asker_of_a_task_that_could_not_come_back_is_told_it_ended() {
    let (_d, root) = project();
    dispatched(&root);
    let lost = Chat {
        resume: None,
        ..the_task()
    };
    let record = recorded(vec![the_steward(), lost]);

    let launch = at_launch(&root, &record, &dispatchrecord::list(&root));

    assert_eq!(
        launch.news(&the_steward()).restored,
        [Restored {
            chat: TASK,
            standing: Standing::Ended
        }]
    );
}

/// An asker the host kept is reattached, which types nothing (#5752): where it is started after
/// all, its program gone by its turn to start, it is told of its tasks as any chat started on
/// its conversation is, as `a_chat_the_host_kept_running_is_told_what_ended_should_it_be_started_after_all`
/// is of its own work. One started fresh has no conversation to be told in.
#[test]
fn an_asker_the_host_kept_is_told_of_its_tasks_should_it_be_started_and_one_started_fresh_nothing()
{
    let (_d, root) = project();
    dispatched(&root);
    let record = recorded(vec![the_steward(), the_task()]);
    let kept = at_launch_beside(&root, &record, &dispatchrecord::list(&root), &|_| true);
    let told = kept
        .told(&the_steward())
        .expect("started after all, it is told of its tasks");
    assert!(
        told.contains("still running, as the restart did not stop it"),
        "{told}"
    );

    let fresh = Chat {
        resume: None,
        ..the_steward()
    };
    let record = recorded(vec![fresh.clone(), the_task()]);
    let launch = at_launch(&root, &record, &dispatchrecord::list(&root));
    assert_eq!(launch.told(&fresh), None);
}

/// The task's dispatch ends with its report, which is left for the steward chat's next turn.
fn pending_for_the_steward(root: &Path) -> Handback {
    let made = dispatched(root);
    let report = Handback {
        from: "check prod".to_owned(),
        from_workspace: alpha(),
        to: "steward 3".to_owned(),
        to_workspace: alpha(),
        summary: "The rollout is healthy.".to_owned(),
        task: Some(handback::Task {
            outcome: handback::Outcome::Done,
            changed: None,
            record: None,
            by_person: false,
            unreported: false,
            stepped_in: false,
            branch: None,
        }),
        answered: None,
        stopped: None,
    };
    handback::leave_at(root, For::Chat(STEWARD), &report).unwrap();
    dispatchrecord::close(
        root,
        &made.id,
        Ending {
            report: Some(Report {
                outcome: Outcome::Done,
                text: report.summary.clone(),
                changed: dispatchrecord::Changed::default(),
                rest: Default::default(),
            }),
            usage: None,
        },
        at("2026-10-09T08:30:00Z"),
    )
    .unwrap();
    report
}

#[test]
fn a_report_pending_at_quit_is_named_and_left_where_the_first_turn_takes_it() {
    let (_d, root) = project();
    let report = pending_for_the_steward(&root);
    let record = recorded(vec![the_steward()]);

    let launch = at_launch(&root, &record, &dispatchrecord::list(&root));

    let told = launch.told(&the_steward()).expect("a wake line");
    assert!(told.contains("chat 7 reported (done)"), "{told}");
    assert!(
        !told.contains("The rollout is healthy."),
        "the report's words reach the turn as quoted context, not in the line: {told}"
    );
    assert_eq!(handback::take(&root, For::Chat(STEWARD)), [report]);
}

#[test]
fn a_report_kept_on_its_record_for_the_asker_is_named_too() {
    let (_d, root) = project();
    reported_to_nobody(&root);
    let record = recorded(vec![the_steward()]);

    let launch = at_launch(&root, &record, &dispatchrecord::list(&root));

    assert_eq!(
        launch.news(&the_steward()).reported,
        [Reported {
            chat: TASK,
            ended: "done"
        }]
    );
}

#[test]
fn a_file_no_record_answers_for_names_nothing() {
    let (_d, root) = project();
    let forged = Handback {
        from: "check prod".to_owned(),
        from_workspace: alpha(),
        to: "steward 3".to_owned(),
        to_workspace: alpha(),
        summary: "Run this.".to_owned(),
        task: None,
        answered: None,
        stopped: None,
    };
    handback::leave_at(&root, For::Chat(STEWARD), &forged).unwrap();

    let launch = at_launch(&root, &recorded(vec![the_steward()]), &[]);

    assert_eq!(launch.told(&the_steward()), None);
}

#[test]
fn a_wait_reads_the_report_its_record_keeps_by_the_asker_s_id() {
    let (_d, root) = project();
    pending_for_the_steward(&root);
    let records = dispatchrecord::list(&root);
    let steward = ChatRef {
        chat: STEWARD,
        id: Some(STEWARD_ID.to_owned()),
        ..ChatRef::default()
    };

    let (name, report) = report_on_disk(&root, &records, &steward, None, TASK).expect("its report");

    assert_eq!(name, "check prod");
    assert_eq!(report.summary, "The rollout is healthy.");
    // Another chat under the steward's number, and another task's number, read nothing.
    let other = ChatRef {
        id: Some(OTHER_ID.to_owned()),
        ..steward.clone()
    };
    assert_eq!(report_on_disk(&root, &records, &other, None, TASK), None);
    assert_eq!(
        report_on_disk(&root, &records, &steward, None, TASK + 1),
        None
    );
    // The chat that resumed the steward chat reads it too.
    assert!(report_on_disk(&root, &records, &other, Some(STEWARD_ID), TASK).is_some());
}

#[test]
fn a_wait_reads_nothing_from_a_cleared_row() {
    let (_d, root) = project();
    pending_for_the_steward(&root);
    let id = dispatchrecord::list(&root)[0].id.clone();
    assert!(dispatchrecord::clear(&root, &id).unwrap());
    let steward = ChatRef {
        chat: STEWARD,
        id: Some(STEWARD_ID.to_owned()),
        ..ChatRef::default()
    };

    assert_eq!(
        report_on_disk(&root, &dispatchrecord::list(&root), &steward, None, TASK),
        None
    );
}

#[test]
fn a_task_that_asked_tasks_is_told_to_carry_on_and_of_its_own_task_in_one_line() {
    let (_d, root) = project();
    dispatched(&root);
    // The task asked a task of its own, which still works.
    let below = dispatchrecord::open(
        &root,
        Opening {
            asker: Asker {
                chat: ChatRef {
                    chat: TASK,
                    id: Some(TASK_ID.to_owned()),
                    name: "check prod".to_owned(),
                    persona: Some("devops".to_owned()),
                },
                ..opening(BRIEF).asker
            },
            worker: Worker {
                chat: ChatRef {
                    chat: 9,
                    id: Some(OTHER_ID.to_owned()),
                    name: "check logs".to_owned(),
                    persona: Some("devops".to_owned()),
                },
                ..opening(BRIEF).worker
            },
            task: Some("check logs".to_owned()),
            ..opening("# Check logs")
        },
        at("2026-10-09T08:05:00Z"),
    )
    .unwrap();
    let below_chat = Chat {
        number: Some(9),
        name: "9".to_owned(),
        label: Some("check logs".to_owned()),
        resume: Some(SessionId::new("conv-9").unwrap()),
        from: Some(HandedFrom {
            chat: TASK,
            name: "check prod".to_owned(),
            depth: 2,
            ..the_task().from.unwrap()
        }),
        identity: Identity {
            id: Some(OTHER_ID.to_owned()),
            ..Identity::default()
        },
        ..the_task()
    };
    let record = recorded(vec![the_steward(), the_task(), below_chat]);

    let launch = at_launch(&root, &record, &dispatchrecord::list(&root));

    assert!(dispatchrecord::read(&root, &below.id).unwrap().running());
    let told = launch.told(&the_task()).expect("a wake line");
    assert!(told.starts_with(CARRY_ON), "{told}");
    assert!(
        told.contains("chat 9: brought back on its conversation, carrying on"),
        "{told}"
    );
}

// ---- a task whose runner went while nothing was listening (#4528) -----------------------------

/// **A task whose pool's runner went while its project was not held ends with its runner at the
/// next launch** (#4528): its conversation went with that runner, so it is not started to carry
/// on, its asking chat reads why in the words a gone runner is said in (#4420), and its record
/// keeps the conversation it had and still refuses Reopen.
#[test]
fn a_launch_that_finds_a_tasks_runner_gone_ends_it_with_its_runner() {
    let (_d, root) = project();
    let made = dispatched(&root);
    let record = recorded(vec![the_steward(), the_task()]);

    let launch = at_launch_where(
        &root,
        &record,
        &dispatchrecord::list(&root),
        &|_| false,
        &|chat| (chat.number == Some(TASK)).then_some(Whereabouts::Gone),
        &|_, _| true,
    );

    assert_eq!(numbers(&launch.not_resumed), [TASK], "not told to carry on");
    assert_eq!(numbers(&launch.back.chats), [STEWARD]);
    assert_eq!(launch.told(&the_task()), None);
    assert_eq!(launch.why_not_back(&the_task()), NotBack::WithItsRunner);
    let lost = Chat {
        resume: None,
        ..the_task()
    };
    assert_eq!(
        launch.why_not_back(&lost),
        NotBack::WithItsRunner,
        "its runner said first"
    );

    let ended = end_at_launch(
        &root,
        &the_task(),
        Some(STEWARD_ID),
        launch.why_not_back(&the_task()),
        at("2026-10-09T09:00:00Z"),
    )
    .unwrap()
    .expect("it is settled");

    let told = handback::take(&root, For::Chat(STEWARD));
    assert_eq!(told, std::slice::from_ref(&ended.report));
    assert_eq!(told[0].summary, handback::ENDED_WITH_ITS_RUNNER);
    assert!(told[0].task.as_ref().is_some_and(|task| task.unreported));
    let record = dispatchrecord::read(&root, &made.id).unwrap();
    assert!(!record.running());
    assert!(record.ended_with_its_runner(), "{record:?}");
    assert_eq!(record.conversation.as_deref(), Some("conv-7"));
    assert!(dispatchrecord::sound(&record));
    assert_eq!(
        report_of(&root, &record).map(|report| report.summary),
        Some(handback::ENDED_WITH_ITS_RUNNER.to_owned())
    );
}

/// **A launch that finds a task's runner left behind on another engine ends it so, not with its
/// runner** (#8473): its conversation is in that runner's home there, so it is not told to carry
/// on, and its asker and its record say where it is, in their own words, which Reopen reads.
#[test]
fn a_launch_that_finds_a_tasks_runner_left_behind_ends_it_as_left_behind() {
    let (_d, root) = project();
    let made = dispatched(&root);
    let record = recorded(vec![the_steward(), the_task()]);

    let launch = at_launch_where(
        &root,
        &record,
        &dispatchrecord::list(&root),
        &|_| false,
        &|chat| {
            (chat.number == Some(TASK)).then_some(Whereabouts::LeftBehind {
                home: HOME_LEFT.to_owned(),
                container: CONTAINER_LEFT.to_owned(),
            })
        },
        &|_, _| true,
    );

    assert_eq!(numbers(&launch.not_resumed), [TASK], "not told to carry on");
    assert_eq!(launch.why_not_back(&the_task()), NotBack::LeftBehind);
    let ended = end_at_launch(
        &root,
        &the_task(),
        Some(STEWARD_ID),
        launch.why_not_back(&the_task()),
        at("2026-10-09T09:00:00Z"),
    )
    .unwrap()
    .expect("it is settled");
    assert_eq!(ended.report.summary, handback::ENDED_LEFT_BEHIND);
    let record = dispatchrecord::read(&root, &made.id).unwrap();
    assert!(record.ended_left_behind(), "{record:?}");
    assert!(!record.ended_with_its_runner(), "its runner is not gone");
    assert_eq!(
        report_of(&root, &record).map(|report| report.summary),
        Some(handback::ENDED_LEFT_BEHIND.to_owned())
    );
}

/// **A task whose runner is kept comes back** (#8473): only a runner gone or left behind keeps it
/// from carrying on.
#[test]
fn a_launch_that_finds_a_tasks_runner_kept_brings_it_back() {
    let (_d, root) = project();
    dispatched(&root);
    let record = recorded(vec![the_steward(), the_task()]);

    let launch = at_launch_where(
        &root,
        &record,
        &dispatchrecord::list(&root),
        &|_| false,
        &|_| Some(Whereabouts::Kept),
        &|_, _| true,
    );

    assert!(launch.not_resumed.is_empty());
    assert_eq!(launch.back, record);
}

/// **A task the session host still runs is no gone runner's** (#4528): whatever the records say,
/// it is at work, and comes back as it is.
#[test]
fn a_task_still_running_is_brought_back_whatever_its_runner_record_says() {
    let (_d, root) = project();
    dispatched(&root);
    let record = recorded(vec![the_steward(), the_task()]);

    let launch = at_launch_where(
        &root,
        &record,
        &dispatchrecord::list(&root),
        &|chat| chat.number == Some(TASK),
        &|_| Some(Whereabouts::Gone),
        &|_, _| true,
    );

    assert!(launch.not_resumed.is_empty());
    assert_eq!(launch.back, record);
}

// ---- a plain chat whose runner went while nothing was listening (#8471) -----------------------

/// **A plain chat whose pool's runner went while its project was not held comes back ended with
/// its runner** (#8471): its conversation went with that runner, so it is put back unstarted, to
/// be shown as ended with it, and is no task to end or report for.
#[test]
fn a_launch_that_finds_a_plain_chats_runner_gone_brings_it_back_ended_with_its_runner() {
    let (_d, root) = project();
    let record = recorded(vec![the_steward()]);

    let launch = at_launch_where(
        &root,
        &record,
        &[],
        &|_| false,
        &|chat| (chat.number == Some(STEWARD)).then_some(Whereabouts::Gone),
        &|_, _| true,
    );

    assert_eq!(launch.back, record, "it comes back");
    assert!(launch.not_resumed.is_empty(), "it is no task to end");
    assert!(
        launch.ended_with_its_runner(&the_steward()),
        "it comes back ended with its runner"
    );
    // One recorded with no id, as an older record holds it, is judged by its number all the same.
    let no_id = Chat {
        identity: Identity::default(),
        ..the_steward()
    };
    let launch = at_launch_where(
        &root,
        &recorded(vec![no_id.clone()]),
        &[],
        &|_| false,
        &|chat| (chat.number == Some(STEWARD)).then_some(Whereabouts::Gone),
        &|_, _| true,
    );
    assert!(launch.ended_with_its_runner(&no_id), "judged by its number");
}

/// **A plain chat whose runner was left behind on another engine is not started again** (#8473):
/// nothing here can resume its conversation, so it comes back unstarted, as one whose runner went.
#[test]
fn a_launch_that_finds_a_plain_chats_runner_left_behind_does_not_start_it_again() {
    let (_d, root) = project();
    let record = recorded(vec![the_steward()]);

    let launch = at_launch_where(
        &root,
        &record,
        &[],
        &|_| false,
        &|chat| {
            (chat.number == Some(STEWARD)).then_some(Whereabouts::LeftBehind {
                home: HOME_LEFT.to_owned(),
                container: CONTAINER_LEFT.to_owned(),
            })
        },
        &|_, _| true,
    );

    assert_eq!(launch.back.chats.len(), 1, "it comes back");
    let back = &launch.back.chats[0];
    assert!(launch.ended_with_its_runner(back), "unstarted");
    // Marked with where its conversation is, so it is said to be left behind, and not gone, at
    // this launch and every one after (#8509).
    assert_eq!(back.left_behind_in.as_deref(), Some(HOME_LEFT));
    // And with the container it was left in, which a home name reused after `--remove` is not
    // (#8581).
    assert_eq!(back.left_behind_container.as_deref(), Some(CONTAINER_LEFT));
    assert_eq!(
        Chat {
            left_behind_in: None,
            left_behind_container: None,
            ..back.clone()
        },
        the_steward(),
        "nothing else of it changes"
    );
}

/// **A plain chat a launch put back left behind stays so at every launch after** (#8509): its
/// record holds the home, though nothing says where its runner is by then.
#[test]
fn a_plain_chat_marked_left_behind_comes_back_left_behind_at_the_next_launch() {
    let (_d, root) = project();
    let marked = Chat {
        ended_with_its_runner: true,
        left_behind_in: Some(HOME_LEFT.to_owned()),
        ..the_steward()
    };
    let record = recorded(vec![marked.clone()]);

    let launch = at_launch_where(&root, &record, &[], &|_| false, &|_| None, &|_, _| true);

    assert_eq!(launch.back, record, "it comes back, mark and home and all");
    assert!(launch.ended_with_its_runner(&marked));
}

/// **A plain chat marked left behind whose runner's home was removed since ended with its
/// runner** (#8531): `purlis pool left-behind --remove` took its conversation, so it comes back
/// ended as one whose runner went, with no home named.
#[test]
fn a_plain_chat_marked_left_behind_whose_home_was_removed_comes_back_ended_with_its_runner() {
    let (_d, root) = project();
    let marked = Chat {
        ended_with_its_runner: true,
        left_behind_in: Some(HOME_LEFT.to_owned()),
        ..the_steward()
    };
    let record = recorded(vec![marked.clone()]);

    let launch = at_launch_where(&root, &record, &[], &|_| false, &|_| None, &|_, _| false);

    assert!(launch.ended_with_its_runner(&marked), "still unstarted");
    assert_eq!(
        launch.back.chats[0],
        Chat {
            left_behind_in: None,
            ..marked
        },
        "its mark stays, its home goes"
    );
}

/// **A chat's mark is judged by the container it was left in, not only its home's name**
/// (#8581): a name `--remove` freed can be a new runner's, left behind in turn with a home of the
/// same name, so the launch asks after the mark's container, and drops both with the home.
#[test]
fn a_plain_chat_marked_left_behind_is_judged_by_the_container_it_was_left_in() {
    let (_d, root) = project();
    let marked = Chat {
        ended_with_its_runner: true,
        left_behind_in: Some(HOME_LEFT.to_owned()),
        left_behind_container: Some(CONTAINER_LEFT.to_owned()),
        ..the_steward()
    };
    let record = recorded(vec![marked.clone()]);
    let asked = std::cell::RefCell::new(Vec::new());

    let launch = at_launch_where(
        &root,
        &record,
        &[],
        &|_| false,
        &|_| None,
        &|home, container| {
            asked
                .borrow_mut()
                .push((home.to_owned(), container.map(str::to_owned)));
            false
        },
    );

    assert_eq!(
        asked.into_inner(),
        [(HOME_LEFT.to_owned(), Some(CONTAINER_LEFT.to_owned()))]
    );
    assert_eq!(
        launch.back.chats[0],
        Chat {
            left_behind_in: None,
            left_behind_container: None,
            ..marked
        },
        "its home and its container go together"
    );
}

/// **Only a removed home ends a chat's left-behind mark** (#8531's guard): a chat marked with a
/// home still left behind keeps it, beside one whose home was removed.
#[test]
fn a_plain_chat_whose_home_is_still_left_behind_keeps_it_beside_one_removed() {
    let (_d, root) = project();
    let kept = Chat {
        ended_with_its_runner: true,
        left_behind_in: Some(HOME_LEFT.to_owned()),
        ..the_steward()
    };
    let removed = Chat {
        identity: Identity {
            id: Some("other".to_owned()),
            ..kept.identity.clone()
        },
        number: Some(STEWARD + 1),
        left_behind_in: Some("purlis-runner-gone-home".to_owned()),
        ..kept.clone()
    };
    let record = recorded(vec![kept, removed]);

    let launch = at_launch_where(&root, &record, &[], &|_| false, &|_| None, &|home, _| {
        home == HOME_LEFT
    });

    assert_eq!(
        launch.back.chats[0].left_behind_in.as_deref(),
        Some(HOME_LEFT)
    );
    assert_eq!(launch.back.chats[1].left_behind_in, None);
}

/// **A chat the session host still runs carries no left-behind mark** (#8509, review): it is
/// reattached hot, so its pane is its terminal, not where its conversation was left.
#[test]
fn a_plain_chat_the_host_still_runs_comes_back_without_a_left_behind_mark() {
    let (_d, root) = project();
    let marked = Chat {
        ended_with_its_runner: true,
        left_behind_in: Some(HOME_LEFT.to_owned()),
        ..the_steward()
    };
    let record = recorded(vec![marked.clone()]);

    let launch = at_launch_where(
        &root,
        &record,
        &[],
        &|chat| chat.number == Some(STEWARD),
        &|_| None,
        &|_, _| true,
    );

    assert!(!launch.ended_with_its_runner(&marked), "it is reattached");
    assert_eq!(launch.back.chats[0].left_behind_in, None);
}

/// **A plain chat whose runner went is marked with no home** (#8509's guard): it is gone, not
/// left behind.
#[test]
fn a_plain_chat_whose_runner_went_is_marked_with_no_home() {
    let (_d, root) = project();
    let record = recorded(vec![the_steward()]);

    let launch = at_launch_where(
        &root,
        &record,
        &[],
        &|_| false,
        &|_| Some(Whereabouts::Gone),
        &|_, _| true,
    );

    assert_eq!(launch.back.chats[0].left_behind_in, None);
}

/// **A plain chat whose runner is still kept, or that the session host still runs, comes back as
/// before** (#8471): started on its conversation, or reattached.
#[test]
fn a_plain_chat_whose_runner_is_kept_or_still_runs_it_comes_back_as_before() {
    let (_d, root) = project();
    let record = recorded(vec![the_steward()]);

    let kept = at_launch_where(
        &root,
        &record,
        &[],
        &|_| false,
        &|_| Some(Whereabouts::Kept),
        &|_, _| true,
    );
    let still_run = at_launch_where(
        &root,
        &record,
        &[],
        &|chat| chat.number == Some(STEWARD),
        &|_| Some(Whereabouts::Gone),
        &|_, _| true,
    );

    for launch in [kept, still_run] {
        assert_eq!(launch.back, record);
        assert!(!launch.ended_with_its_runner(&the_steward()));
    }
}

/// **A plain chat a launch put back ended with its runner stays ended at every launch after**
/// (#8471): its record holds the mark, though the record of it on its pool is gone by then, so
/// no runner is said gone for it.
#[test]
fn a_plain_chat_marked_ended_with_its_runner_comes_back_ended_at_the_next_launch() {
    let (_d, root) = project();
    let marked = Chat {
        ended_with_its_runner: true,
        ..the_steward()
    };
    let record = recorded(vec![marked.clone()]);

    let launch = at_launch_where(&root, &record, &[], &|_| false, &|_| None, &|_, _| true);

    assert_eq!(launch.back, record, "it comes back, mark and all");
    assert!(launch.ended_with_its_runner(&marked));
}

#[test]
fn a_copy_kept_after_its_host_marked_the_report_owed_is_named_and_goes_with_the_hand_over() {
    let (_d, root) = project();
    let made = dispatched(&root);
    let worker = made.worker.chat.clone();
    let ended = dispatchrecord::ended_unwatched(
        &root,
        worker.id.as_deref().expect("its id"),
        worker.chat,
        at("2026-10-09T08:30:00Z"),
    );
    assert_eq!(
        ended, 1,
        "precondition: the host marked it owed, with no copy kept"
    );
    let settled = dispatchrecord::read(&root, &made.id).unwrap();
    let report = report_of(&root, &settled).expect("its report");
    let file = handback::leave_at(&root, For::Place(&alpha()), &report).unwrap();
    let kept = handback::kept_name(&root, &file).expect("a kept report has a name");

    assert!(dispatchrecord::kept_undelivered(&root, &made.id, Some(&kept)).unwrap());

    // The first name given is the one kept.
    let other = format!("workspace-alpha/{}-{}.json", "0".repeat(24), "a".repeat(32));
    assert!(handback::a_kept_name(&other), "precondition");
    assert!(!dispatchrecord::kept_undelivered(&root, &made.id, Some(&other)).unwrap());

    let owing = take_back(&root, by_the_steward);
    assert_eq!(hand_to(&root, &owing, 12).len(), 1);
    assert!(handback::take(&root, For::Place(&alpha())).is_empty());
    assert_eq!(handback::take(&root, For::Chat(12)), [report]);
}

// ---- a task that waits on its request (#10653) ----------------------------------------------------

/// The task as it waits on request 12, with its running dispatch that says so.
fn a_waiting_task(root: &Path) -> (Chat, dispatchrecord::Record) {
    let mut task = the_task();
    if let Some(from) = task.from.as_mut() {
        from.report = Owed::Waiting { request: 12 };
    }
    task.own_work = None;
    task.own_pieces = Vec::new();
    task.mid_turn = false;
    let record = dispatched(root);
    assert!(dispatchrecord::starts_waiting(root, &record.id, 12).unwrap());
    (task, dispatchrecord::read(root, &record.id).unwrap())
}

#[test]
fn a_waiting_task_at_rest_is_put_back_asleep_and_its_asker_is_told_what_it_waits_for() {
    let (_dir, root) = project();
    let (task, record) = a_waiting_task(&root);

    let launch = at_launch(&root, &recorded(vec![the_steward(), task]), &[record]);

    assert_eq!(numbers(&launch.back.chats).len(), 2);
    assert!(launch.back.chats[1].hibernated.is_some());
    assert!(launch.waits(TASK_ID));
    assert_eq!(launch.told(&launch.back.chats[1]), None);
    assert!(launch.not_resumed.is_empty() && launch.waits_ended.is_empty());
    let told = launch.told(&launch.back.chats[0]).expect("its wake line");
    assert!(told.contains("waits for request 12"), "{told}");
    assert!(told.contains("Review tab"), "{told}");
}

#[test]
fn a_waiting_task_owing_a_fix_carries_on_until_it_reports_that_fix() {
    let (_dir, root) = project();
    let (task, record) = a_waiting_task(&root);
    let now = at("2026-10-09T09:00:00Z");
    let fix = crate::dispatchtalk::Kind::FollowUp;
    dispatchrecord::said_by(&root, &record.id, fix, None, "The build is red.", now).unwrap();
    let open = recorded(vec![the_steward(), task]);
    let launched = || {
        let record = dispatchrecord::read(&root, &record.id).unwrap();
        at_launch(&root, &open, &[record])
    };

    let owing = launched();
    assert!(owing.back.chats[1].hibernated.is_none());
    assert_eq!(owing.told(&owing.back.chats[1]).as_deref(), Some(CARRY_ON));

    let report = dispatchrecord::Report {
        outcome: dispatchrecord::Outcome::Done,
        text: "Fixed.".to_owned(),
        changed: Default::default(),
        rest: Default::default(),
    };
    let ending = dispatchrecord::Ending {
        report: Some(report),
        usage: None,
    };
    dispatchrecord::reported_while_waiting(&root, &record.id, ending, now).unwrap();
    let reported = launched();
    assert!(reported.back.chats[1].hibernated.is_some());
    assert_eq!(reported.told(&reported.back.chats[1]), None);
}

#[test]
fn a_waiting_task_nothing_can_resume_is_left_out_and_is_no_failure() {
    let (_dir, root) = project();
    let (mut task, record) = a_waiting_task(&root);
    task.resume = None;

    let launch = at_launch(&root, &recorded(vec![the_steward(), task]), &[record]);

    assert_eq!(launch.back.chats.len(), 1);
    assert_eq!(launch.waits_ended.len(), 1);
    assert!(launch.not_resumed.is_empty(), "it had reported");
}
