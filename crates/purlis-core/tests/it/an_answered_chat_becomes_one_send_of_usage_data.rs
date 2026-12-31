// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **On a computer that said yes, the first answered chat becomes one send, listed in the network
//! log and the sent list** (#10706, spec #10702, ADR 0083 as amended 2026-12-27).
//!
//! The report is the one a chat's `Stop` hook makes, the recipient and what carries to it are the
//! recording stand-in, and the bytes asserted are the ones it was handed. What the shared crate
//! decides is tested at its own interface (`crates/usage-data/tests/it`).

use crate::support;

use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use jiff::{SignedDuration, Timestamp};
use purlis_core::dispatchrecord::{self, Asker, ChatRef, Mode, Opening, Place, Worker};
use purlis_core::hookwire::{Conversation, Report};
use purlis_core::machine;
use purlis_core::netlog::{self, Feature, Party};
use purlis_core::reopen;
use purlis_core::state::Event;
use purlis_core::usagedata::recording::Recording;
use purlis_core::usagedata::{
    About, Build, Carried, Carrier, Channel, DIR, Device, Event as UsageEvent, Fact, Milestone, Os,
    Recipient, Request, Sends, Terms, UsageData, answer, answered, follow, open, passed, send_due,
};
use support::forge_cli::{in_a_child, in_child};

const CONVERSATION: &str = "3f1c1a52-7c0e-4d53-9c56-0f1f7f4f7a10";

const TERMS: Terms = Terms {
    company: "Example Company",
    recipient: "a recording",
    notice: 1,
};

fn about() -> About {
    About {
        version: "0.5.2".parse().expect("a version"),
        channel: Channel::Dev,
        os: Os::Linux,
        os_version: Some(7),
        device: Device::Computer,
    }
}

fn data(root: &Path, recording: &Arc<Recording>) -> UsageData {
    let build = Build {
        recipient: recording.clone(),
        about: about(),
    };
    open(root, Some(build), false).expect("opened")
}

/// What a hook of chat 1's own harness says of `event`.
fn report(event: Event) -> Report {
    Report {
        chat: 1,
        event,
        conversation: Conversation::Named(CONVERSATION.into()),
        pid: None,
        agent: None,
        detail: Default::default(),
    }
}

#[test]
fn only_a_turn_the_chats_own_agent_ended_is_an_answer() {
    purlis_core::unsteered!();
    let its_own = Some(CONVERSATION);
    assert!(answered(&report(Event::Stop), its_own).is_some());

    for no_answer in [
        Event::SessionStart,
        Event::UserPromptSubmit,
        Event::Notification,
        Event::SubagentStop,
        // The turn ended in an error.
        Event::StopFailure,
        Event::SessionEnd,
    ] {
        assert_eq!(answered(&report(no_answer), its_own), None, "{no_answer:?}");
    }
    let helper = Report {
        agent: Some("a-helper".into()),
        ..report(Event::Stop)
    };
    assert_eq!(answered(&helper, its_own), None);
    // A harness run inside the chat, under a conversation of its own.
    assert_eq!(answered(&report(Event::Stop), Some("another")), None);
    assert_eq!(answered(&report(Event::Stop), None), None);
}

/// In a child, whose config home and network log are its own.
#[test]
fn a_send_of_usage_data_is_listed_in_a_child_of_its_own() {
    purlis_core::unsteered!();
    in_a_child(
        "an_answered_chat_becomes_one_send_of_usage_data::listed::",
        "bin",
    );
}

/// In a child too, whose network log it spoils.
#[test]
fn a_send_of_usage_data_that_cannot_be_listed_is_refused_in_a_child_of_its_own() {
    purlis_core::unsteered!();
    in_a_child(
        "an_answered_chat_becomes_one_send_of_usage_data::unlisted::",
        "bin",
    );
}

mod listed {
    use super::*;

    #[test]
    fn the_first_answered_chat_leaves_once_and_both_lists_say_so() {
        purlis_core::unsteered!();
        if !in_child() {
            return;
        }
        let root = machine::config_root().expect("a config home");
        let recording = Arc::new(Recording::new(TERMS));
        let data = data(&root, &recording);
        let start: Timestamp = "2026-12-27T09:00:00Z".parse().unwrap();
        answer(&data, &root, true, start).expect("kept");

        for _ in 0..2 {
            let fact = answered(&report(Event::Stop), Some(CONVERSATION)).expect("an answer");
            data.record(fact, start).expect("recorded");
        }
        for looks in 0..(6 * 24 * 3) {
            let now = start + SignedDuration::from_mins(10 * looks);
            send_due(&data, &*recording, now).expect("a look");
        }

        let received = recording.received();
        assert_eq!(received.len(), 1, "one send");
        assert!(
            received[0].body.contains("\"first_chat_answered\""),
            "{}",
            received[0].body
        );
        let sent = data.standing(start).expect("read").sent;
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].bytes, received[0].body, "the exact bytes");

        let logged: Vec<_> = netlog::entries(&root)
            .into_iter()
            .map(|one| (one.feature, one.to, one.host, one.method, one.status))
            .collect();
        assert_eq!(
            logged,
            [(
                Feature::UsageData,
                Party::ThirdParty,
                "usage-data.invalid".to_owned(),
                "POST".to_owned(),
                Some(200)
            )]
        );
    }
}

mod unlisted {
    use super::*;

    /// The recording stand-in, at an address of its own.
    struct At(&'static str, Recording);

    impl Recipient for At {
        fn terms(&self) -> Terms {
            self.1.terms()
        }
        fn request(&self, events: &[UsageEvent]) -> Request {
            Request {
                url: self.0.to_owned(),
                ..self.1.request(events)
            }
        }
    }

    #[test]
    fn what_cannot_be_listed_in_the_network_log_is_not_sent() {
        purlis_core::unsteered!();
        if !in_child() {
            return;
        }
        let root = machine::config_root().expect("a config home");
        let start: Timestamp = "2026-12-27T09:00:00Z".parse().unwrap();
        // An address with no host to name, one that is no address, and a log that cannot be
        // written: a file is where its folder should be.
        for (url, log_is_there) in [
            ("not an address", true),
            ("/events", true),
            ("https://usage-data.invalid/events", false),
        ] {
            let _ = std::fs::remove_dir_all(netlog::dir(&root));
            let _ = std::fs::remove_file(netlog::dir(&root));
            if !log_is_there {
                std::fs::create_dir_all(machine::dir(&root)).unwrap();
                std::fs::write(netlog::dir(&root), "").unwrap();
            }
            let home = tempfile::tempdir().unwrap();
            let build = Build {
                recipient: Arc::new(At(url, Recording::new(TERMS))),
                about: about(),
            };
            let data = open(home.path(), Some(build), false).expect("opened");
            data.say_yes(&[], start).unwrap();
            let fact = answered(&report(Event::Stop), Some(CONVERSATION)).unwrap();
            assert!(data.record(fact, start).unwrap());
            let carrier = Recording::new(TERMS);
            for looks in 0..(6 * 24 * 3) {
                let now = start + SignedDuration::from_mins(10 * looks);
                assert_eq!(send_due(&data, &carrier, now).expect("a look"), None);
            }
            assert!(carrier.received().is_empty(), "{url} was sent");
            assert!(data.standing(start).unwrap().sent.is_empty(), "{url}");
        }
    }
}

/// A plane whose app dealt `dealt` chats their numbers, remembered by the store under `root`.
fn a_project(root: &Path, dealt: Option<u32>) -> tempfile::TempDir {
    let plane = tempfile::tempdir().unwrap();
    std::fs::write(plane.path().join("charter.toml"), "").unwrap();
    if let Some(dealt) = dealt {
        let record = reopen::Record {
            dealt,
            ..Default::default()
        };
        reopen::write(plane.path(), &record).expect("a record");
    }
    machine::update(root, |store| store.remember(plane.path(), 1)).expect("remembered");
    plane
}

#[test]
fn a_machine_whose_projects_ever_had_a_chat_does_not_look_new() {
    purlis_core::unsteered!();
    use Milestone::{FirstChatAnswered, FirstChatStarted, FirstProjectOpened, FirstTaskDispatched};
    let now = Timestamp::now();
    // What no one can tell any more is taken as passed.
    let cannot_tell = [
        FirstProjectOpened,
        FirstChatStarted,
        FirstChatAnswered,
        FirstTaskDispatched,
    ];
    let new = tempfile::tempdir().unwrap();
    assert_eq!(passed(new.path(), now), []);
    let _never_quit_in = a_project(new.path(), None);
    let _no_chat_yet = a_project(new.path(), Some(0));
    assert_eq!(passed(new.path(), now), [FirstProjectOpened]);

    let used = tempfile::tempdir().unwrap();
    let _every_chat_closed = a_project(used.path(), Some(3));
    assert_eq!(
        passed(used.path(), now),
        [FirstProjectOpened, FirstChatStarted, FirstChatAnswered]
    );

    // A project that is gone cannot be asked.
    let moved = tempfile::tempdir().unwrap();
    drop(a_project(moved.path(), Some(0)));
    assert_eq!(passed(moved.path(), now), cannot_tell);

    // Nor can one it has forgotten, which a device more than a day old may have had.
    let forgetful = tempfile::tempdir().unwrap();
    machine::device_id(forgetful.path()).expect("a device");
    assert_eq!(passed(forgetful.path(), now), []);
    assert_eq!(
        passed(forgetful.path(), now + SignedDuration::from_hours(25)),
        cannot_tell
    );

    // Nor can one the person took off the list, on the first day as on any other.
    let removed = tempfile::tempdir().unwrap();
    let kept = a_project(removed.path(), Some(0));
    let gone = a_project(removed.path(), Some(0));
    assert_eq!(passed(removed.path(), now), [FirstProjectOpened]);
    assert!(machine::forget_project(removed.path(), gone.path()).unwrap());
    assert_eq!(passed(removed.path(), now), cannot_tell);
    drop(kept);

    // Nor can any in a store that is not one purlis wrote, or one whose row does not read.
    let spoiled = tempfile::tempdir().unwrap();
    let _no_chat_in_it = a_project(spoiled.path(), Some(0));
    assert_eq!(passed(spoiled.path(), now), [FirstProjectOpened]);
    for store in [
        "not a store".to_owned(),
        format!(
            r#"{{"version":{},"recents":[{{"plane":"not/absolute"}}]}}"#,
            machine::VERSION
        ),
    ] {
        std::fs::write(machine::file(spoiled.path()), &store).unwrap();
        assert_eq!(passed(spoiled.path(), now), cannot_tell, "{store}");
    }
    // Still so once purlis has written a new store over one that was not its own.
    std::fs::write(machine::file(spoiled.path()), "not a store").unwrap();
    machine::device_id(spoiled.path()).expect("a device");
    assert_eq!(machine::read(spoiled.path()).dropped, []);
    assert_eq!(passed(spoiled.path(), now), cannot_tell);

    // And a yes there keeps the milestone back.
    let recording = Arc::new(Recording::new(TERMS));
    let data = data(used.path(), &recording);
    answer(&data, used.path(), true, now).expect("kept");
    let fact = answered(&report(Event::Stop), Some(CONVERSATION)).unwrap();
    assert!(!data.record(fact, now).unwrap());
}

/// A dispatch's record in `plane`, of a chat that started.
fn a_dispatch(plane: &Path, mode: Mode) -> String {
    let chat = |number: u32| ChatRef {
        chat: number,
        id: None,
        name: format!("chat {number}"),
        persona: None,
    };
    let id = dispatchrecord::mint();
    let opening = Opening {
        mode,
        asker: Asker {
            chat: chat(1),
            workspace: None,
            by_person: false,
            session_record: None,
            rest: Default::default(),
        },
        persona: None,
        worker: Worker {
            chat: chat(2),
            harness: None,
            profile: None,
            session_record: None,
            rest: Default::default(),
        },
        task: None,
        place: Place {
            workspace: None,
            folder: None,
            worktree: None,
            rest: Default::default(),
        },
        brief: "a brief".to_owned(),
        report_owed: mode == Mode::Task,
    };
    dispatchrecord::open_as(plane, id.clone(), opening, Timestamp::now()).expect("a record");
    id
}

#[test]
fn a_task_dispatched_before_the_yes_is_passed_and_a_handoff_is_none() {
    purlis_core::unsteered!();
    let now = Timestamp::now();
    let dispatched = |root: &Path| passed(root, now).contains(&Milestone::FirstTaskDispatched);
    let root = tempfile::tempdir().unwrap();
    let plane = a_project(root.path(), Some(2));
    assert!(!dispatched(root.path()));
    a_dispatch(plane.path(), Mode::Handoff);
    assert!(!dispatched(root.path()), "work that moved is no task");
    a_dispatch(plane.path(), Mode::Task);
    assert!(dispatched(root.path()));

    // A record that does not read may be a task's.
    let root = tempfile::tempdir().unwrap();
    let plane = a_project(root.path(), Some(2));
    let id = a_dispatch(plane.path(), Mode::Handoff);
    let file = dispatchrecord::dir(plane.path()).join(format!("{id}.json"));
    assert!(file.is_file(), "{}", file.display());
    std::fs::write(&file, "cut sho").unwrap();
    assert!(dispatched(root.path()));

    // And so may a store that does not list.
    let root = tempfile::tempdir().unwrap();
    let plane = a_project(root.path(), Some(2));
    let store = dispatchrecord::dir(plane.path());
    std::fs::create_dir_all(store.parent().unwrap()).unwrap();
    std::fs::write(&store, "not a folder").unwrap();
    assert!(dispatched(root.path()));
}

/// The one milestone whose evidence stays: so it is told however old the device is.
#[test]
fn a_phone_is_passed_only_where_one_was_ever_paired() {
    purlis_core::unsteered!();
    let root = tempfile::tempdir().unwrap();
    machine::device_id(root.path()).expect("a device");
    let later = Timestamp::now() + SignedDuration::from_hours(24 * 300);
    assert!(!passed(root.path(), later).contains(&Milestone::PhonePaired));
    // As it is once the last phone was removed, or where it does not read.
    for kept in [r#"{"version":2,"phones":[]}"#, "not a record"] {
        std::fs::write(machine::dir(root.path()).join(machine::PHONES_FILE), kept).unwrap();
        assert!(passed(root.path(), later).contains(&Milestone::PhonePaired));
    }
}

/// The spec's own order (#10806): a yes, `DO_NOT_TRACK` for a while, and the first answer in it.
#[test]
fn a_first_answer_under_do_not_track_is_never_told_later_as_the_first() {
    purlis_core::unsteered!();
    let root = tempfile::tempdir().unwrap();
    let now = Timestamp::now();
    let recording = Arc::new(Recording::new(TERMS));
    answer(&data(root.path(), &recording), root.path(), true, now).expect("kept");
    // Then a chat is answered with it set.
    let build = Build {
        recipient: recording.clone(),
        about: about(),
    };
    let paused = open(root.path(), Some(build), true).expect("opened");
    let fact = answered(&report(Event::Stop), Some(CONVERSATION)).unwrap();
    assert!(!paused.record(fact, now).unwrap());
    // What this machine knows of its projects does not read, so it may have had one.
    std::fs::write(machine::file(root.path()), "not a store").unwrap();

    // purlis opens without it, follows, and hears an answer.
    let (reached, _) = channel();
    let (_, let_go) = channel::<()>();
    let tell = follow(
        data(root.path(), &recording),
        root.path(),
        Box::new(Stuck { reached, let_go }),
        Duration::from_millis(20),
    );
    tell(answered(&report(Event::Stop), Some(CONVERSATION)).unwrap());
    let kept = machine::dir(root.path())
        .join(DIR)
        .join(purlis_usage_data::FILE);
    let until = Instant::now() + Duration::from_secs(30);
    while !std::fs::read_to_string(&kept)
        .unwrap()
        .contains("first_chat_answered")
    {
        assert!(Instant::now() < until, "it was never noted");
        std::thread::sleep(Duration::from_millis(20));
    }
    // Told once more, and heard: what is said after a passed milestone is no event.
    let standing = data(root.path(), &recording).standing(now).unwrap();
    assert_eq!(standing.waiting, None);
}

#[cfg(unix)]
#[test]
fn its_folder_is_its_own_and_the_persons_alone() {
    purlis_core::unsteered!();
    use std::os::unix::fs::PermissionsExt;
    let root = tempfile::tempdir().unwrap();
    let folder = machine::dir(root.path()).join(DIR);
    let mode = || std::fs::metadata(&folder).unwrap().permissions().mode() & 0o777;
    open(root.path(), None, false).unwrap();
    assert_eq!(mode(), 0o700);
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o755)).unwrap();
    open(root.path(), None, false).unwrap();
    assert_eq!(mode(), 0o700, "one made looser is tightened");
}

/// A carrier that says it was reached, and answers only when it is let go of.
struct Stuck {
    reached: Sender<()>,
    let_go: Receiver<()>,
}

impl Carrier for Stuck {
    fn carry(&self, _: &Request) -> Carried {
        let _ = self.reached.send(());
        let _ = self.let_go.recv();
        Carried::NoAnswer
    }
}

/// In a child, whose network log can list the send: one that cannot be listed is not made.
#[test]
fn a_send_that_is_never_answered_is_made_in_a_child_of_its_own() {
    purlis_core::unsteered!();
    in_a_child(
        "an_answered_chat_becomes_one_send_of_usage_data::unanswered::",
        "bin",
    );
}

mod unanswered {
    use super::*;

    #[test]
    fn a_due_send_does_not_leave_as_a_chat_is_answered() {
        purlis_core::unsteered!();
        if !in_child() {
            return;
        }
        let root = tempfile::tempdir().unwrap();
        open(root.path(), None, false).unwrap();
        let recording = Arc::new(Recording::new(TERMS));
        let folder = machine::dir(root.path()).join(DIR);
        let soon = purlis_usage_data::UsageData::at(
            &folder,
            purlis_usage_data::Host {
                build: Some(Build {
                    recipient: recording.clone(),
                    about: about(),
                }),
                do_not_track: false,
                // Due as soon as it is recorded.
                random: Box::new(|| Ok(0)),
            },
        );
        soon.say_yes(&[], Timestamp::now()).unwrap();
        let (reached, at_the_service) = channel();
        let (_, let_go) = channel::<()>();
        let carrier = Box::new(Stuck { reached, let_go });
        let tell = follow(soon, root.path(), carrier, Duration::from_secs(3600));
        tell(answered(&report(Event::Stop), Some(CONVERSATION)).unwrap());
        let until = Instant::now() + Duration::from_secs(30);
        while data(root.path(), &recording)
            .standing(Timestamp::now())
            .unwrap()
            .waiting
            .is_none()
        {
            assert!(Instant::now() < until, "it was never kept");
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(
            at_the_service.recv_timeout(Duration::from_secs(1)).is_err(),
            "it left as the chat was answered"
        );
    }

    #[test]
    fn a_service_that_never_answers_holds_up_nothing_that_tells_a_fact() {
        purlis_core::unsteered!();
        if !in_child() {
            return;
        }
        let root = tempfile::tempdir().unwrap();
        let recording = Arc::new(Recording::new(TERMS));
        let fact = answered(&report(Event::Stop), Some(CONVERSATION)).unwrap();
        // Opened first, which makes the folder. Then something waits, drawn to leave at once.
        open(root.path(), None, false).unwrap();
        let soon = purlis_usage_data::UsageData::at(
            machine::dir(root.path()).join(DIR),
            purlis_usage_data::Host {
                build: Some(Build {
                    recipient: recording.clone(),
                    about: about(),
                }),
                do_not_track: false,
                random: Box::new(|| Ok(0)),
            },
        );
        let now = Timestamp::now();
        soon.say_yes(&[], now).unwrap();
        assert!(soon.record(fact, now).unwrap());

        let (reached, at_the_service) = channel();
        let (let_go, held) = channel::<()>();
        let carrier = Box::new(Stuck {
            reached,
            let_go: held,
        });
        let tell = follow(soon, root.path(), carrier, Duration::from_millis(20));
        at_the_service
            .recv_timeout(Duration::from_secs(30))
            .expect("the send was made");

        let started = Instant::now();
        for _ in 0..1_000 {
            tell(fact);
        }
        // And letting go of it, as a quit does, waits for nothing.
        drop(tell);
        assert!(
            started.elapsed() < Duration::from_secs(1),
            "told in {:?}",
            started.elapsed()
        );
        drop(let_go);
    }

    /// Told while the answer was no, and heard only once it was yes again.
    #[test]
    fn what_was_told_before_a_new_yes_is_not_kept_under_it() {
        purlis_core::unsteered!();
        if !in_child() {
            return;
        }
        let root = tempfile::tempdir().unwrap();
        let recording = Arc::new(Recording::new(TERMS));
        open(root.path(), None, false).unwrap();
        let soon = purlis_usage_data::UsageData::at(
            machine::dir(root.path()).join(DIR),
            purlis_usage_data::Host {
                build: Some(Build {
                    recipient: recording.clone(),
                    about: about(),
                }),
                do_not_track: false,
                random: Box::new(|| Ok(0)),
            },
        );
        let now = Timestamp::now();
        soon.say_yes(&[], now).unwrap();
        let answered = answered(&report(Event::Stop), Some(CONVERSATION)).unwrap();
        assert!(soon.record(answered, now).unwrap());
        let (reached, at_the_service) = channel();
        let (let_go, held) = channel::<()>();
        let carrier = Box::new(Stuck {
            reached,
            let_go: held,
        });
        let tell = follow(soon, root.path(), carrier, Duration::from_secs(3600));
        at_the_service
            .recv_timeout(Duration::from_secs(30))
            .expect("the send was made");

        // The thread waits for the service, so what is told now waits too.
        let person = data(root.path(), &recording);
        answer(&person, root.path(), false, now).unwrap();
        tell(Fact::milestone(Milestone::PhonePaired));
        answer(&person, root.path(), true, now).unwrap();
        tell(Fact::milestone(Milestone::FirstTaskDispatched));
        drop(let_go);

        let kept = machine::dir(root.path())
            .join(DIR)
            .join(purlis_usage_data::FILE);
        let until = Instant::now() + Duration::from_secs(30);
        let mut read = String::new();
        while !read.contains("first_task_dispatched") {
            assert!(Instant::now() < until, "it was never kept: {read}");
            std::thread::sleep(Duration::from_millis(20));
            read = std::fs::read_to_string(&kept).unwrap();
        }
        assert!(!read.contains("phone_paired"), "{read}");
    }
}

#[test]
fn a_build_with_no_recipient_takes_no_yes_and_keeps_nothing() {
    purlis_core::unsteered!();
    let root = tempfile::tempdir().unwrap();
    let data = open(root.path(), None, false).unwrap();
    let now = Timestamp::now();
    assert!(answer(&data, root.path(), true, now).is_err());
    let fact = answered(&report(Event::Stop), Some(CONVERSATION)).unwrap();
    assert!(!data.record(fact, now).unwrap());
    assert_eq!(data.standing(now).unwrap().sends, Sends::NoRecipient);
    let kept = std::fs::read_dir(machine::dir(root.path()).join(DIR))
        .unwrap()
        .count();
    assert_eq!(kept, 0, "a file was kept");
}
