// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A chat's task waits for disk, and the person's own act never does** (D5, #8208, design §5.5):
//! what waits, what the asking chat hears, what a reading starts, and Start anyway.
//!
//! Against the app's own records, real git and a pretend session host, with the project's own
//! sweeper and measure worker on a virtual clock, every window hidden, and each disk's free space
//! the test's ([`Volumes`]). What starts does so on a thread of its own, so a test looks until it is
//! there.

use std::sync::atomic::Ordering;
use std::time::Duration;

use purlis_core::diskwait::WAITING_FOR_DISK;
use purlis_core::dispatched::{Answered, Waited, What};
use purlis_core::forge::budget::VirtualClock;
use purlis_core::measure::Volumes;
use purlis_core::measure::worker::Shown;
use purlis_core::reopen::{Choice, Record};
use purlis_core::reposmodel::Pressure;
use purlis_core::sweep::{TASKS_WAIT_AS_SHIPPED, tasks_wait, tasks_wait_for_a_test};

use super::across_restart::{quits, reopens};
use super::*;
use crate::reposmodel::tests as model;

const GB: u64 = 1_000_000_000;
const TB: u64 = 1_000 * GB;
/// What every test's readings come at.
const A_MINUTE: u64 = 60_000;
const A_SIZE: purlis_core::engine::Size = purlis_core::engine::Size {
    columns: 80,
    rows: 24,
};

/// A `Measure` that walks nothing.
struct Nothing;

impl purlis_core::measure::Measure for Nothing {
    fn kb(&self, paths: &[PathBuf]) -> Vec<Option<u64>> {
        vec![Some(4); paths.len()]
    }
}

/// One disk under the project, on one clock, whatever app has it open.
struct OneDisk {
    clock: Arc<VirtualClock>,
    volumes: Arc<Volumes>,
    /// Where the disk is: the folder the project is in.
    at: PathBuf,
    data: tempfile::TempDir,
    _on: tasks_wait::Guard,
}

impl OneDisk {
    /// The disk `plane` is on, `free` of `size` bytes free, with tasks waiting for it or not.
    fn under(plane: &Plane, free: u64, size: u64, wait: bool) -> OneDisk {
        let on = tasks_wait_for_a_test(wait);
        let at = std::fs::canonicalize(&plane.root)
            .expect("the project")
            .parent()
            .expect("its folder")
            .to_path_buf();
        let volumes = Volumes::new().disk(&at, free, size);
        // Reached by the path the project was made at too, where the two differ (macOS).
        let volumes = volumes.also(plane.root.parent().expect("its folder"), &at);
        OneDisk {
            clock: model::a_clock(),
            volumes: Arc::new(volumes),
            at,
            data: tempfile::tempdir().expect("a data home"),
            _on: on,
        }
    }

    /// An app on `host`, its projects swept and measured on this disk's clock.
    fn app(&self, plane: &Plane, host: &Pretend) -> Planes {
        let shown = Shown::new();
        shown.set_every_hidden(true);
        planes_on(host).telling_sweeper(crate::sweeper::counted_measuring(
            Arc::clone(&self.clock) as _,
            model::a_scope(),
            purlis_core::appstate::made(&plane.root).expect("its app state"),
            Some(Arc::new(model::Nobody)),
            crate::sweeper::Measuring {
                measure: Arc::new(Nothing),
                volume: Arc::clone(&self.volumes) as _,
                shown,
                data: Some(self.data.path().to_owned()),
            },
            None,
        ))
    }

    /// It has `free` bytes free from now on.
    fn has(&self, free: u64) {
        self.volumes.set_free(&self.at, free);
    }

    /// The next reading of it for the tasks that wait: a minute passes.
    fn is_read(&self) {
        let before = self.volumes.reads();
        self.clock.advance(A_MINUTE);
        until("its disk is read", || self.volumes.reads() > before);
    }
}

/// What a wait of chat `asker` on its task `of` answers at once.
fn waited(held: &Held, id: &PlaneId, asker: u32, of: u32) -> Waited {
    let said = asks(held, id, asker, What::Wait { of, within_secs: 0 });
    let Answer::Task(answered) = said else {
        panic!("a wait is answered: {said:?}")
    };
    let Answered::Waited { what, .. } = *answered else {
        panic!("a wait's answer: {answered:?}")
    };
    what
}

/// Whether chat `asker`'s list shows task `of` as one that ended, cancelled.
fn listed_cancelled(held: &Held, id: &PlaneId, asker: u32, name: &str) -> bool {
    let said = asks(held, id, asker, What::List);
    let Answer::Task(answered) = said else {
        panic!("the list is answered: {said:?}")
    };
    let Answered::Listed { rows, .. } = *answered else {
        panic!("a list: {answered:?}")
    };
    rows.iter().any(|row| {
        row.name == name
            && row.finished
            && !row.waits_to_start
            && row.state.to_lowercase().contains("cancelled")
    })
}

/// Looks until `there`, and says `what` was looked for where it never came.
fn until(what: &str, there: impl Fn() -> bool) {
    let by = Instant::now() + Duration::from_secs(60);
    while !there() {
        assert!(Instant::now() < by, "{what}: not within a minute");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// A project with a clone in `alpha`, a steward chat standing in it, and its disk.
struct World {
    host: Pretend,
    planes: Planes,
    id: PlaneId,
    held: Arc<Held>,
    clone: PathBuf,
    steward: u32,
    // After the project, which reads it, and before the folder it is under.
    disk: OneDisk,
    // Last, so its folder goes after what works in it.
    plane: Plane,
}

fn a_world(free: u64, size: u64, wait: bool) -> World {
    let world = a_world_not_launched(free, size, wait);
    // Its launch is answered, so what is open is written down from here on, as an app's is.
    world
        .held
        .reopen(A_SIZE, Ok(Record::default()), Choice::ReopenAll);
    world
}

/// [`a_world`] before its launch is answered, which asks for a sweep of its own.
fn a_world_not_launched(free: u64, size: u64, wait: bool) -> World {
    a_world_on_the_clock(model::a_clock(), free, size, wait)
}

/// [`a_world_not_launched`], on `clock`.
fn a_world_on_the_clock(clock: Arc<VirtualClock>, free: u64, size: u64, wait: bool) -> World {
    let plane = a_plane_with_personas();
    let disk = OneDisk {
        clock,
        ..OneDisk::under(&plane, free, size, wait)
    };
    let host = Pretend::default();
    let planes = disk.app(&plane, &host);
    let id = planes.open(&plane.root);
    let held = planes.held(&id).expect("held");
    held.arrival_followed().store(true, Ordering::SeqCst);
    let clone = a_clone(held.root());
    let steward = a_chat_as(&held, &plane.root, Some("steward"), &clone);
    World {
        disk,
        host,
        planes,
        id,
        held,
        clone,
        steward,
        plane,
    }
}

impl World {
    /// The steward dispatches `name`, with a folder of its own.
    fn dispatches(&self, name: &str) -> Answer {
        dispatch_in(
            &self.held,
            &self.id,
            &Tickets::default(),
            self.steward,
            (None, name),
            "worktree",
        )
        .0
    }

    /// The steward dispatches `name`, which waits: the number it was dealt.
    fn waits(&self, name: &str) -> u32 {
        let said = self.dispatches(name);
        let Answer::WaitingForDisk { chat, .. } = said else {
            panic!("it waits for disk, not {said:?}")
        };
        let on = std::fs::canonicalize(self.held.root()).expect("the project");
        until("its disk is read for it", || {
            self.held
                .with_sweeper(|sweeper| sweeper.measure().cloned())
                .flatten()
                .is_some_and(|worker| {
                    worker.disks().disks.iter().any(|disk| {
                        disk.size_bytes > 0.0
                            && on.starts_with(&disk.mount)
                            && disk
                                .waiting_for_disk
                                .iter()
                                .any(|one| one.number == u64::from(chat))
                    })
                })
        });
        chat
    }

    /// Its disk, with `free` bytes free, as a reading has it.
    fn room(&self, free: u64) -> purlis_core::diskwait::Room {
        purlis_core::diskwait::Room {
            device: self
                .held
                .with_sweeper(|sweeper| sweeper.measure().cloned())
                .flatten()
                .expect("its measure worker")
                .device(&self.disk.at)
                .expect("its disk"),
            free,
            size: TB,
        }
    }

    /// What a wait on task `of` answers the steward.
    fn waited(&self, of: u32) -> Waited {
        waited(&self.held, &self.id, self.steward, of)
    }

    /// The steward dispatches `name` to `to`, which waits: the number it was dealt.
    fn waits_for(&self, to: &str, name: &str) -> u32 {
        let (said, _) = dispatch_in(
            &self.held,
            &self.id,
            &Tickets::default(),
            self.steward,
            (Some(to), name),
            "worktree",
        );
        let Answer::WaitingForDisk { chat, .. } = said else {
            panic!("it waits for disk, not {said:?}")
        };
        chat
    }

    /// The steward dispatches `name` to `to`, which needs the person: they allow it for this chat,
    /// and it waits. The number it was dealt.
    fn waits_once_allowed_for_this_chat(&self, to: &str, name: &str) -> u32 {
        let before = waiting_in(&self.held);
        let (said, _) = dispatch_in(
            &self.held,
            &self.id,
            &Tickets::default(),
            self.steward,
            (Some(to), name),
            "worktree",
        );
        assert!(matches!(said, Answer::NeedsGrant { .. }), "{said:?}");
        let pending = self.held.dispatch_grants().waiting(self.steward)[0].id;
        on_the_ground(&self.held, |ground| {
            self.held.dispatch_grants().allow(
                ground,
                pending,
                purlis_core::sandbox::grant::Level::Chat,
            )
        })
        .expect("allowed");
        // The Allow's answer starts it on a thread of its own.
        until("it waits for disk", || {
            waiting_in(&self.held).len() == before.len() + 1
        });
        waiting_in(&self.held)[before.len()]
    }

    /// The app quits and is started again with `choice`, on what it recorded, which `change`
    /// touches first. Answers the new host with it.
    fn relaunched(self, choice: Choice, change: impl FnOnce(&mut Record)) -> World {
        let World {
            disk,
            host,
            planes,
            id: _,
            held,
            clone,
            steward,
            plane,
        } = self;
        let mut at_quit = quits(&held);
        change(&mut at_quit);
        let relaunched = Pretend::default();
        let planes_after = disk.app(&plane, &relaunched);
        let (id, held, _) = reopens(
            &plane,
            (host, planes, held),
            &planes_after,
            Ok(at_quit),
            choice,
        );
        crate::diskwait::chats_are_back(&held);
        World {
            host: relaunched,
            planes: planes_after,
            id,
            held,
            clone,
            steward,
            disk,
            plane,
        }
    }

    fn starts_anyway(&self, number: u32) -> Result<String, String> {
        let start = crate::startanyway::starting_anyway(&self.planes, &self.id, number)?;
        start().map(|taken| taken.id)
    }
}

/// The tasks waiting for disk, oldest first.
fn waiting_in(held: &Held) -> Vec<u32> {
    held.chats()
        .waiting_for_disk()
        .iter()
        .map(purlis_core::diskwait::Waiting::number)
        .collect()
}

/// The branch folders cut in `alpha`, by name.
fn folders(held: &Held) -> Vec<String> {
    let at = held.root().join("workspaces/alpha/.worktrees/api");
    let mut found: Vec<String> = std::fs::read_dir(at)
        .into_iter()
        .flatten()
        .flatten()
        .map(|one| one.file_name().to_string_lossy().into_owned())
        .collect();
    found.sort();
    found
}

fn is_open(held: &Held, chat: u32) -> bool {
    held.chats()
        .open_now()
        .iter()
        .any(|one| one.session == chat)
}

/// Every task the record on disk holds waiting.
fn written(held: &Held) -> Vec<u32> {
    purlis_core::reopen::read_or_refusal(held.root())
        .expect("the record is read")
        .waiting_for_disk
        .iter()
        .map(purlis_core::diskwait::Waiting::number)
        .collect()
}

#[test]
fn below_the_floor_a_task_waits_and_new_branch_cuts_with_the_notice() {
    // R-262. 12 GB of 1 TB on the cut's disk; another disk with 400 GB free lets nothing through.
    let plane = a_plane_with_personas();
    let elsewhere = tempfile::tempdir().expect("another disk");
    let mut disk = OneDisk::under(&plane, 12 * GB, TB, true);
    disk.volumes = Arc::new(
        Volumes::new()
            .disk(&disk.at, 12 * GB, TB)
            .also(plane.root.parent().expect("its folder"), &disk.at)
            .disk(elsewhere.path(), 400 * GB, TB),
    );
    let host = Pretend::default();
    let planes = disk.app(&plane, &host);
    let id = planes.open(&plane.root);
    let held = planes.held(&id).expect("held");
    held.arrival_followed().store(true, Ordering::SeqCst);
    let clone = a_clone(held.root());
    let steward = a_chat_as(&held, &plane.root, Some("steward"), &clone);
    let before = held.chats().open_now().len();

    let (said, told) = dispatch_in(
        &held,
        &id,
        &Tickets::default(),
        steward,
        (None, "tidy up"),
        "worktree",
    );

    let Answer::WaitingForDisk { chat, name, .. } = said else {
        panic!("it waits for disk, not {said:?}")
    };
    assert_eq!(name, "tidy up");
    assert!(told.is_none(), "nothing arrived");
    assert_eq!(waiting_in(&held), [chat]);
    assert_eq!(folders(&held), Vec::<String>::new(), "nothing was cut");
    assert_eq!(held.chats().open_now().len(), before, "nothing started");
    assert!(dispatch_records(&held).is_empty(), "nothing recorded");
    // Its run is queued, and the disk is all that holds it.
    assert!(held.chats().held_for_disk(chat));

    // The person's New branch cuts, on the same disk, and the disk's notice stands.
    crate::worktrees::cut_branch(held.root(), None, "alpha", "api", Some("mine"))
        .expect("New branch cuts");
    assert_eq!(folders(&held), ["mine"]);
    until("the disk's notice", || {
        crate::reposmodel::low_disks_of(&held.measure_disks())
            .pressure
            .iter()
            .any(|one| one.pressure == Pressure::Floor)
    });

    // Nor is the chat's own task in the folder it stands in held, which cuts nothing.
    let (here, _) = dispatch_in(
        &held,
        &id,
        &Tickets::default(),
        steward,
        (None, "look around"),
        "here",
    );
    assert!(matches!(here, Answer::Dispatched { .. }), "{here:?}");
}

#[test]
fn as_shipped_a_task_below_the_floor_is_cut_as_today() {
    // R-631. #8217 turns the switch on, and changes what this expects.
    let world = a_world(12 * GB, TB, TASKS_WAIT_AS_SHIPPED);

    let said = world.dispatches("tidy up");

    assert!(matches!(said, Answer::Dispatched { .. }), "{said:?}");
    assert_eq!(folders(&world.held).len(), 1, "it was cut");
    assert_eq!(waiting_in(&world.held), Vec::<u32>::new());
    assert_eq!(written(&world.held), Vec::<u32>::new());
    assert_eq!(world.held.chats().admission_waits(), 0);
}

#[test]
fn a_disk_that_cannot_be_read_holds_no_task() {
    let world = a_world(12 * GB, TB, true);
    world.disk.volumes.unreadable(&world.disk.at, true);

    let said = world.dispatches("tidy up");

    assert!(matches!(said, Answer::Dispatched { .. }), "{said:?}");
    assert_eq!(waiting_in(&world.held), Vec::<u32>::new());
}

#[test]
fn a_waiting_task_survives_a_relaunch_and_starts_when_space_returns() {
    // R-263.
    let world = a_world(12 * GB, TB, true);
    let (first, second) = (world.waits("tidy up"), world.waits("then this"));
    assert_eq!(written(&world.held), [first, second], "written as it waits");
    let World {
        disk,
        host,
        planes,
        id: _,
        held,
        clone: _,
        steward,
        plane,
    } = world;
    let at_quit: Record = quits(&held);

    let relaunched = Pretend::default();
    let planes_after = disk.app(&plane, &relaunched);
    let (_, held, _) = reopens(
        &plane,
        (host, planes, held),
        &planes_after,
        Ok(at_quit),
        Choice::ReopenAll,
    );
    crate::diskwait::chats_are_back(&held);

    assert!(is_open(&held, steward), "the chat that asked is back");
    assert_eq!(waiting_in(&held), [first, second], "and its tasks wait on");
    assert!(!is_open(&held, first));
    // The number is still its own: nothing else is dealt it.
    let next = a_chat_as(&held, &plane.root, Some("steward"), held.root());
    assert!(next > second, "{next}");

    disk.has(21 * GB);
    disk.is_read();
    until("the first starts", || is_open(&held, first));

    assert_eq!(waiting_in(&held), [second], "one per reading");
    // From the cut: a folder of its own, named for its dispatch, and its brief as its first message.
    let record = record_of(&held, first);
    assert!(record.running() && !record.did_not_start, "{record:?}");
    assert_eq!(folders(&held).len(), 1);
    let sent = relaunched
        .openings()
        .iter()
        .filter(|one| one.args.iter().any(|arg| arg.contains("# Check the queue")))
        .count();
    assert_eq!(sent, 1, "started once, on the brief it asked");
    assert!(
        dispatch_records(&held).iter().all(|one| !one.did_not_start),
        "no row of one that did not start"
    );
    until("the record lets go of it", || written(&held) == [second]);
}

#[test]
fn a_task_whose_dispatch_was_recorded_as_the_app_ended_does_not_wait_again() {
    // Taken to be cut, its dispatch recorded, and the app ended before its queue was written.
    let world = a_world(12 * GB, TB, true);
    let first = world.waits("tidy up");
    let at_quit = quits(&world.held);
    world.starts_anyway(first).expect("started");
    until("it starts", || is_open(&world.held, first));
    let World {
        disk,
        host,
        planes,
        held,
        plane,
        ..
    } = world;
    assert_eq!(at_quit.waiting_for_disk.len(), 1);

    let planes_after = disk.app(&plane, &Pretend::default());
    let (_, held, _) = reopens(
        &plane,
        (host, planes, held),
        &planes_after,
        Ok(at_quit),
        Choice::ReopenAll,
    );

    assert_eq!(waiting_in(&held), Vec::<u32>::new(), "never started twice");
}

#[test]
fn the_asking_chat_reads_waiting_for_disk_and_its_wait_answers_what_it_needs() {
    // R-264.
    let world = a_world(12 * GB, TB, true);
    let said = world.dispatches("tidy up");
    let Answer::WaitingForDisk {
        chat,
        name,
        persona,
    } = said
    else {
        panic!("{said:?}")
    };
    assert_eq!((&*name, persona.as_deref()), ("tidy up", Some("steward")));
    let needs = "needs 20 GB free; 12 GB now. The person can start it from the Chats list.";

    // A wait is answered at once, and the list says the same.
    let waited = asks(
        &world.held,
        &world.id,
        world.steward,
        What::Wait {
            of: chat,
            within_secs: 600,
        },
    );
    assert_eq!(
        waited,
        Answer::Task(Box::new(Answered::Waited {
            of: chat,
            name: "tidy up".to_owned(),
            what: Waited::ForDisk {
                needs: needs.to_owned()
            },
        }))
    );
    let listed = asks(&world.held, &world.id, world.steward, What::List);
    let Answer::Task(answered) = listed else {
        panic!("{listed:?}")
    };
    let Answered::Listed { rows: tasks, .. } = *answered else {
        panic!("{answered:?}")
    };
    let [row] = &tasks[..] else {
        panic!("one row: {tasks:?}")
    };
    assert_eq!((row.chat, &*row.name), (chat, "tidy up"));
    assert_eq!(row.state, format!("{WAITING_FOR_DISK}: {needs}"));
    let text = purlis_core::dispatched::list_text(&tasks);
    assert!(
        text.contains(&format!("chat {chat}")) && text.contains("not started yet"),
        "{text}"
    );

    // And it is sent nothing more, as it waits and as it starts.
    world.disk.has(21 * GB);
    world.disk.is_read();
    until("it starts", || is_open(&world.held, chat));
    until("its start is over", || {
        written(&world.held).is_empty()
            && world
                .held
                .chats()
                .starting_tasks_of(world.steward)
                .is_empty()
    });
    assert_eq!(
        told_on_its_next_turn(&world.held, world.steward),
        Vec::new()
    );
}

#[test]
fn a_second_dispatch_of_a_waiting_tasks_name_is_refused_and_its_slot_counts() {
    let world = a_world(12 * GB, TB, true);
    let first = world.waits("tidy up");

    let again = world.dispatches("tidy up");

    assert!(refused(&again).contains("tidy up"), "{again:?}");
    assert_eq!(waiting_in(&world.held), [first]);
}

#[test]
fn a_cancelled_waiting_task_never_starts() {
    let world = a_world(12 * GB, TB, true);
    let (first, second) = (world.waits("tidy up"), world.waits("then this"));

    // Not by another chat.
    let other = a_chat_as(
        &world.held,
        &world.plane.root,
        Some("steward"),
        &world.clone,
    );
    let said = asks(&world.held, &world.id, other, What::Cancel { of: first });
    assert!(matches!(said, Answer::No { .. }), "{said:?}");
    assert_eq!(waiting_in(&world.held), [first, second]);

    let said = asks(
        &world.held,
        &world.id,
        world.steward,
        What::Cancel { of: first },
    );
    assert!(
        matches!(&said, Answer::Task(answered)
            if matches!(&**answered, Answered::Closed { of, .. } if *of == first)),
        "{said:?}"
    );
    assert_eq!(waiting_in(&world.held), [second]);
    assert_eq!(written(&world.held), [second]);
    world.disk.has(21 * GB);
    world.disk.is_read();
    until("the other starts", || is_open(&world.held, second));
    assert!(!is_open(&world.held, first));
}

#[test]
fn a_waiting_task_starts_though_the_chat_that_asked_has_closed() {
    let world = a_world(12 * GB, TB, true);
    let task = world.waits("tidy up");
    world.held.close_chat(world.steward).expect("closed");
    assert_eq!(waiting_in(&world.held), [task], "never lost");

    world.disk.has(21 * GB);
    world.disk.is_read();
    until("it starts", || is_open(&world.held, task));

    let record = record_of(&world.held, task);
    assert_eq!(record.asker.chat.chat, world.steward);
    assert_eq!(record.asker.workspace.as_deref(), Some("alpha"));
}

#[test]
fn a_chat_cannot_start_a_waiting_task_anyway() {
    // R-264. No tool and no word of the command names it, no link serves it, and it is on the
    // person's list; what a chat may ask of its task starts none.
    assert!(purlis_session_protocol::ui::WINDOW_ONLY.contains(&"task_start_anyway"));
    let entry = crate::personcommands::REGISTRY
        .iter()
        .find(|entry| entry.name == "task_start_anyway")
        .expect("registered");
    assert!(entry.person_only, "the person's alone");
    let tools: Vec<&str> = purlis_core::catalogue::every_tool()
        .map(|tool| tool.name)
        .collect();
    assert!(tools.contains(&"dispatch_cancel"), "the tools are read");
    assert!(
        tools
            .iter()
            .all(|name| !name.contains("anyway") && !name.contains("start_")),
        "{tools:?}"
    );

    let world = a_world(12 * GB, TB, true);
    let task = world.waits("tidy up");
    for what in [
        What::List,
        What::Read { of: task },
        What::Wait {
            of: task,
            within_secs: 0,
        },
    ] {
        let _ = asks(&world.held, &world.id, world.steward, what);
    }
    assert_eq!(waiting_in(&world.held), [task]);
    assert_eq!(folders(&world.held), Vec::<String>::new());
}

#[test]
fn start_anyway_cuts_one_task_below_the_floor_and_leaves_the_others_waiting() {
    // R-265.
    let world = a_world(12 * GB, TB, true);
    let three = ["one", "two", "three"].map(|name| world.waits(name));

    // It answers with no process started: the cut and the start are on a thread of their own.
    let (taken, counted) =
        purlis_core::forklock::counting::counted(|| world.starts_anyway(three[1]));
    assert_eq!(taken, Ok(format!("task-{}", three[1])));
    assert_eq!(counted.started, 0, "{:?}", counted.programs);

    until("the second starts", || is_open(&world.held, three[1]));
    assert_eq!(waiting_in(&world.held), [three[0], three[2]], "in order");
    assert_eq!(folders(&world.held).len(), 1);
    // Still below the floor, so a reading starts none of the others.
    world.disk.is_read();
    world.disk.is_read();
    assert_eq!(waiting_in(&world.held), [three[0], three[2]]);
}

#[test]
fn start_anyway_refuses_a_number_that_is_not_waiting() {
    // R-552: a number that never waited, and one that has started.
    let world = a_world(12 * GB, TB, true);
    let task = world.waits("tidy up");
    let refused = Err(
        "That task is not waiting for disk, so purlis started nothing. It may have \
                       started already."
            .to_owned(),
    );

    assert_eq!(world.starts_anyway(task + 100), refused);
    assert_eq!(world.starts_anyway(world.steward), refused);
    assert_eq!(waiting_in(&world.held), [task]);
    assert_eq!(folders(&world.held), Vec::<String>::new());

    assert!(world.starts_anyway(task).is_ok());
    assert_eq!(world.starts_anyway(task), refused, "taken already");
    until("it starts", || is_open(&world.held, task));
    assert_eq!(world.starts_anyway(task), refused, "started already");
    assert_eq!(folders(&world.held).len(), 1, "cut once");
}

#[test]
fn start_anyway_racing_a_resume_starts_the_task_once() {
    let world = a_world(12 * GB, TB, true);
    let task = world.waits("tidy up");
    world.disk.has(21 * GB);
    let room = world.room(21 * GB);
    let both = std::sync::Barrier::new(2);

    std::thread::scope(|scope| {
        scope.spawn(|| {
            both.wait();
            crate::diskwait::resumes(&Arc::downgrade(&world.held), room);
        });
        scope.spawn(|| {
            both.wait();
            let _ = world.starts_anyway(task);
        });
    });

    until("it starts", || is_open(&world.held, task));
    until("its start is over", || written(&world.held).is_empty());
    assert_eq!(folders(&world.held).len(), 1, "cut once");
    let sent = world
        .host
        .openings()
        .iter()
        .filter(|one| one.args.iter().any(|arg| arg.contains("# Check the queue")))
        .count();
    assert_eq!(sent, 1, "started once");
}

#[test]
fn waiting_tasks_resume_one_per_reading_with_every_window_hidden() {
    // R-267.
    let world = a_world(12 * GB, TB, true);
    let three = ["one", "two", "three"].map(|name| world.waits(name));
    // At the floor again, and short of the step above it: a reading starts none.
    world.disk.has(19 * GB);
    world.disk.is_read();
    assert_eq!(waiting_in(&world.held), three);

    world.disk.has(21 * GB);
    for (n, task) in three.iter().enumerate() {
        world.disk.is_read();
        until("the next starts", || is_open(&world.held, *task));
        assert_eq!(waiting_in(&world.held), three[n + 1..], "reading {n}");
        // Its cut brought a sweep and a reading of its own, which starts no other.
        until("its start is over", || {
            world
                .held
                .chats()
                .starting_tasks_of(world.steward)
                .is_empty()
        });
        assert_eq!(waiting_in(&world.held), three[n + 1..], "after its cut");
    }
}

#[test]
fn a_new_task_joins_the_tail_while_tasks_wait() {
    // R-267: at 17 GB the floor is passed, and two wait.
    let world = a_world(12 * GB, TB, true);
    let (first, second) = (world.waits("one"), world.waits("two"));
    world.disk.has(17 * GB);

    let third = world.waits("three");

    assert_eq!(waiting_in(&world.held), [first, second, third]);
    // With none waiting, one at 17 GB is cut.
    for task in [first, second, third] {
        let _ = asks(
            &world.held,
            &world.id,
            world.steward,
            What::Cancel { of: task },
        );
    }
    let said = world.dispatches("four");
    assert!(matches!(said, Answer::Dispatched { .. }), "{said:?}");
}

#[test]
fn on_a_20_gb_disk_a_waiting_task_resumes_at_3_gb_free() {
    // #8347: the floor is 2 GB there, and the resume point 3.
    let world = a_world(GB, 20 * GB, true);
    let task = world.waits("tidy up");
    let standing = crate::diskwait::standing(&world.held, world.steward, task).expect("it waits");
    assert_eq!(
        standing.1,
        "needs 3.0 GB free; 1.0 GB now. The person can start it from the Chats list."
    );
    world.disk.has(3 * GB - 1);
    world.disk.is_read();
    assert_eq!(waiting_in(&world.held), [task]);

    world.disk.has(3 * GB);
    world.disk.is_read();
    until("it starts at 3 GB", || is_open(&world.held, task));
}

#[test]
fn a_waiting_task_triggers_one_full_sweep_and_the_unthrottled_deleter() {
    // R-266. The deleter's pace at the floor is the core's, read of the same disk:
    // `the_floor_swaps_to_an_unthrottled_child_and_exit_70_runs_plain`. Its launch is not answered:
    // that asks for a sweep too, which would be taken for the wait's.
    let world = a_world_not_launched(12 * GB, TB, true);
    let runs = || {
        world
            .held
            .with_sweeper(|sweeper| sweeper.seen().runs)
            .expect("its sweeper")
    };
    until("the sweep its opening asks for", || runs() == 1);
    // The clock stands still, and a folder git alone makes is told to nobody, as one purlis cuts
    // is: so nothing but what waits asks for another, and only a full sweep finds the folder.
    let mine = world
        .held
        .root()
        .join("workspaces/alpha/.worktrees/api/mine");
    let mine = mine.to_str().expect("a path");
    git(&world.clone, &["worktree", "add", "-q", "-b", "mine", mine]);

    world.waits("tidy up");

    until("the sweep the wait asks for", || runs() == 2);
    let seen = world
        .held
        .with_sweeper(purlis_core::sweep::sweeper::Sweeper::seen)
        .expect("its sweeper");
    assert!(
        seen.answers.keys().any(|folder| folder.piece == "mine"),
        "every folder was read, one cut since the last sweep too: {seen:?}"
    );
    world.disk.is_read();
    assert_eq!(runs(), 2, "one sweep for the wait, and none for a reading");
}

/// A project with the branch folder `mine` on a disk at its floor, whose sweeper has read it for the
/// low disk and does not again for half an hour: the clock stands still, so what is cleared from
/// here on is a waiting task's sweep's doing. The time is three hours on, so what a test builds now
/// has not been used for longer than an hour.
struct AtTheFloor {
    world: World,
    mine: PathBuf,
}

impl AtTheFloor {
    fn new() -> AtTheFloor {
        let three_hours_on = jiff::Timestamp::now().as_millisecond() + 3 * 60 * 60_000;
        let wall = u64::try_from(three_hours_on).expect("after 1970");
        let world = a_world_on_the_clock(Arc::new(VirtualClock::new(wall, 0)), 12 * GB, TB, true);
        let mine = world
            .held
            .root()
            .join("workspaces/alpha/.worktrees/api/mine");
        let this = AtTheFloor { world, mine };
        this.has_swept(1);
        let clone = &this.world.clone;
        std::fs::create_dir_all(clone.join(".git/info")).expect("git's own folder");
        std::fs::write(clone.join(".git/info/exclude"), "target/\n").expect("what git ignores");
        let at = this.mine.to_str().expect("a path");
        git(clone, &["worktree", "add", "-q", "-b", "mine", at]);
        // As purlis's own cut leaves it: its base is recorded.
        git(clone, &["config", "branch.mine.charterBase", "main"]);
        // A `target/` is a build output only beside one.
        std::fs::write(this.mine.join("Cargo.toml"), "[workspace]\n").expect("a manifest");
        this.world.held.hand_to_sweeper(
            purlis_core::sweep::Trigger::ProjectOpened,
            purlis_core::sweep::sweeper::every_folder(this.world.held.root()),
        );
        this.has_swept(2);
        until("its disk is known to be at the floor", || {
            this.pressure() == Pressure::Floor
        });
        // Nothing goes until the clocks have run together for half an hour.
        this.world.disk.clock.advance(30 * A_MINUTE);
        this.has_swept(3);
        this
    }

    /// Looks until its sweeper has made `runs` runs: a run ends with its clearing.
    fn has_swept(&self, runs: usize) {
        until("its sweeper runs", || {
            self.world
                .held
                .with_sweeper(|sweeper| sweeper.seen().runs)
                .expect("its sweeper")
                == runs
        });
    }

    fn pressure(&self) -> Pressure {
        let device = self.world.room(0).device;
        self.world
            .held
            .with_sweeper(|sweeper| sweeper.measure().cloned())
            .flatten()
            .expect("its measure worker")
            .pressure_on(device)
    }

    /// Builds in `mine`: the build output.
    fn builds(&self) -> PathBuf {
        let target = self.mine.join("target");
        std::fs::create_dir_all(target.join("debug")).expect("a build output");
        std::fs::write(target.join("debug/made"), "made").expect("a build output");
        target
    }
}

#[test]
fn a_waiting_task_s_sweep_runs_the_clearing_pass() {
    // R-266, with #8207's pass. Under the floor no yes of the person's is needed.
    let at = AtTheFloor::new();
    let target = at.builds();

    let task = at.world.waits("tidy up");
    at.has_swept(4);

    assert!(!target.exists(), "the wait's sweep cleared it");
    assert!(at.mine.join("README.md").is_file(), "the folder stays");
    assert_eq!(waiting_in(&at.world.held), [task], "it waits for a reading");
}

#[test]
fn a_waiting_task_s_sweep_clears_nothing_above_the_floor_without_the_person_s_yes() {
    // 17 GB of 1 TB: over the floor of 15, short of the 20 a task resumes at.
    let at = AtTheFloor::new();
    let first = at.world.waits("one");
    at.has_swept(4);
    at.world.disk.has(17 * GB);
    at.world.disk.is_read();
    until("its disk is known to be over the floor", || {
        matches!(at.pressure(), Pressure::On { .. })
    });
    let target = at.builds();

    let second = at.world.waits("two");
    at.has_swept(5);

    assert!(target.exists(), "only the floor clears before the yes");
    assert_eq!(waiting_in(&at.world.held), [first, second]);

    // The control: it is one that goes, once its disk is at the floor again.
    at.world.disk.has(12 * GB);
    at.world.disk.is_read();
    until("the floor clears it", || !target.exists());
}

#[test]
fn a_waiting_task_moves_admission_waits_and_its_read_joins_the_hidden_counts() {
    // R-500, I-10.
    let world = a_world(12 * GB, TB, true);
    assert_eq!(world.held.chats().admission_waits(), 0);
    world.waits("tidy up");
    assert_eq!(world.held.chats().admission_waits(), 1);

    // With every window hidden its disk is read each minute; how often exactly is counted in
    // `a_hidden_window_reads_free_space_only_while_a_task_waits`.
    for _ in 1..=3 {
        world.disk.is_read();
    }
    assert_eq!(world.held.chats().admission_waits(), 1, "once a wait");
}

#[test]
fn task_start_anyway_is_a_model_command_on_the_person_only_list() {
    // R-315.
    assert_eq!(
        crate::off_the_main_thread::answer_class("task_start_anyway"),
        crate::off_the_main_thread::Class::Model
    );
    let entry = crate::personcommands::REGISTRY
        .iter()
        .find(|entry| entry.name == "task_start_anyway")
        .expect("registered");
    assert!(entry.person_only && entry.core == Some("start_anyway"));

    let world = a_world(12 * GB, TB, true);
    let task = world.waits("tidy up");
    assert!(world.held.chats().held_for_disk(task), "until it is cut");
    world.starts_anyway(task).expect("taken");
    assert!(!world.held.chats().held_for_disk(task));
    until("it starts", || is_open(&world.held, task));
}

/// What the record of task `task`, which never started, says of its end.
fn cancelled_for(held: &Held, task: u32) -> Option<String> {
    use purlis_core::dispatchrecord::Outcome;
    let record = record_of(held, task);
    assert!(!record.running() && record.did_not_start, "{record:?}");
    record
        .report
        .filter(|report| report.outcome == Outcome::Cancelled)
        .map(|report| report.text)
}

#[test]
fn a_cancelled_waiting_task_reads_as_cancelled_to_its_asking_chat_across_a_relaunch() {
    let world = a_world(12 * GB, TB, true);
    let (first, second) = (world.waits("tidy up"), world.waits("then this"));

    let _ = asks(
        &world.held,
        &world.id,
        world.steward,
        What::Cancel { of: first },
    );

    let cancelled = |world: &World| {
        let what = world.waited(first);
        assert!(
            matches!(&what, Waited::Reported { report }
                if format!("{report:?}").to_lowercase().contains("cancelled")),
            "never waiting, and never hung on: {what:?}"
        );
        assert!(listed_cancelled(
            &world.held,
            &world.id,
            world.steward,
            "tidy up"
        ));
        assert!(
            cancelled_for(&world.held, first).is_some_and(|why| why.contains("waited for disk"))
        );
    };
    cancelled(&world);
    let row = purlis_core::dispatchrecord::Finished::of(&record_of(&world.held, first));
    assert_eq!(row, Some(purlis_core::dispatchrecord::Finished::Cancelled));
    assert!(
        crate::finished::finish_of(&record_of(&world.held, first), first)
            .is_some_and(|finish| !finish.failed),
        "cancelled is no failure"
    );

    let world = world.relaunched(Choice::ReopenAll, |_| {});
    assert_eq!(waiting_in(&world.held), [second], "it does not come back");
    cancelled(&world);
}

#[test]
fn a_fresh_start_ends_the_waiting_tasks_as_cancelled() {
    let world = a_world(12 * GB, TB, true);
    let task = world.waits("tidy up");

    let world = world.relaunched(Choice::StartFresh, |_| {});

    assert_eq!(waiting_in(&world.held), Vec::<u32>::new());
    assert_eq!(written(&world.held), Vec::<u32>::new());
    assert!(
        cancelled_for(&world.held, task)
            .is_some_and(|why| why.contains("started the project fresh")),
    );
    // So a chat that takes the asker up again reads an ended task.
    assert!(
        !record_of(&world.held, task).running(),
        "none is left waiting forever"
    );
}

#[test]
fn a_new_task_joins_the_tasks_that_wait_though_the_disk_cannot_be_read() {
    let world = a_world(12 * GB, TB, true);
    let first = world.waits("one");
    world.disk.volumes.unreadable(&world.disk.at, true);

    let said = world.dispatches("two");

    let Answer::WaitingForDisk { chat, .. } = said else {
        panic!("behind the one that waits, not {said:?}")
    };
    assert_eq!(waiting_in(&world.held), [first, chat]);
}

#[test]
fn a_waiting_task_whose_cut_fails_is_a_failed_task_and_the_next_one_starts() {
    let world = a_world(12 * GB, TB, true);
    let (first, second) = (world.waits("one"), world.waits("two"));
    // A file stands where the branch folders go, so the cut fails.
    let there = world.held.root().join("workspaces/alpha/.worktrees");
    std::fs::write(&there, "in the way").expect("a file in the way");

    crate::diskwait::resume_one(&world.held, world.room(21 * GB));

    assert!(!is_open(&world.held, first));
    assert_eq!(waiting_in(&world.held), [second], "it does not wait again");
    assert_eq!(written(&world.held), [second]);
    let record = record_of(&world.held, first);
    assert!(
        record.did_not_start && !record.running(),
        "a failed task, as any whose cut fails: {record:?}"
    );

    std::fs::remove_file(&there).expect("out of the way");
    crate::diskwait::resume_one(&world.held, world.room(21 * GB));
    until("the next starts", || is_open(&world.held, second));
}

#[test]
fn a_grant_taken_back_while_its_task_waits_starts_nothing() {
    let world = a_world(12 * GB, TB, true);
    let root = world.held.root().to_path_buf();
    purlis_core::sandbox::local::grant_dispatch(&root, "steward", "devops").expect("granted");
    let (first, second) = (
        world.waits_for("devops", "check the cluster"),
        world.waits_for("devops", "check it again"),
    );
    purlis_core::sandbox::local::revoke_dispatch(&root, "steward", "devops").expect("revoked");

    crate::diskwait::resume_one(&world.held, world.room(21 * GB));

    assert!(!is_open(&world.held, first));
    assert_eq!(
        folders(&world.held),
        Vec::<String>::new(),
        "nothing was cut"
    );
    let record = record_of(&world.held, first);
    assert!(record.did_not_start && !record.running(), "{record:?}");
    assert_eq!(waiting_in(&world.held), [second]);

    // Granted again, the next one starts: what is read is what stands at the start.
    purlis_core::sandbox::local::grant_dispatch(&root, "steward", "devops").expect("granted");
    crate::diskwait::resume_one(&world.held, world.room(21 * GB));
    until("it starts", || is_open(&world.held, second));
}

#[test]
fn a_waiting_task_is_passed_a_start_without_the_sandbox_only_while_its_root_runs() {
    use purlis_core::sandbox::passon::Answer as PassOnAnswer;

    let world = a_world(12 * GB, TB, true);
    let number = world.waits("tidy up");
    let mut task = world.held.chats().waiting_for_disk().remove(0);
    assert_eq!(task.number(), number);
    task.passed = Some(world.steward);
    let passed = || {
        LetThrough::waited(&world.held, task.clone())
            .expect("let through")
            .1
            .passed
    };
    let pass_on = world.held.chats().pass_on();
    pass_on.person_started(world.steward, Some("steward"));
    assert_eq!(passed(), None, "nobody answered");
    pass_on
        .answered(world.steward, PassOnAnswer::Run, &[], pass_on.now())
        .expect("the person's answer");
    assert_eq!(passed(), Some(world.steward));

    pass_on.ended(world.steward);

    assert_eq!(passed(), None, "the answer ended with the run it was for");
}

#[test]
fn a_machine_short_on_memory_starts_no_waiting_task_and_the_person_still_can() {
    use purlis_core::memorypressure::Memory;

    let world = a_world(12 * GB, TB, true);
    let (first, second) = (world.waits("one"), world.waits("two"));
    let memory = |is| world.held.held_dispatches().memory().stand_in(Some(is));
    memory(Memory::Short);

    crate::diskwait::resume_one(&world.held, world.room(21 * GB));
    assert_eq!(waiting_in(&world.held), [first, second]);

    world.starts_anyway(second).expect("the person starts it");
    until("the person's starts", || is_open(&world.held, second));
    memory(Memory::Enough);
    crate::diskwait::resume_one(&world.held, world.room(21 * GB));
    until("the other starts", || is_open(&world.held, first));
}

#[test]
fn a_waiting_task_is_cut_from_its_asker_s_branch_though_that_folder_has_gone() {
    let mut world = a_world(12 * GB, TB, true);
    crate::worktrees::cut_branch(world.held.root(), None, "alpha", "api", Some("mine"))
        .expect("New branch cuts");
    let mine = world
        .held
        .root()
        .join("workspaces/alpha/.worktrees/api/mine");
    std::fs::write(mine.join("mine.md"), "only on this branch\n").expect("a file");
    git(&mine, &["add", "-A"]);
    git(&mine, &["commit", "-q", "-m", "mine"]);
    world.steward = a_chat_as(&world.held, &world.plane.root, Some("steward"), &mine);
    let task = world.waits("tidy up");
    git(
        &world.clone,
        &["worktree", "remove", "--force", &mine.to_string_lossy()],
    );
    assert!(!mine.exists());

    crate::diskwait::resume_one(&world.held, world.room(21 * GB));
    until("it starts", || is_open(&world.held, task));

    let cut = folders(&world.held);
    let [cut] = &cut[..] else {
        panic!("one folder: {cut:?}")
    };
    assert!(
        mine.with_file_name(cut).join("mine.md").is_file(),
        "cut from the asking chat's branch, never from the clone's"
    );
}

#[test]
fn a_pool_chat_s_waiting_task_starts_by_the_person_alone_after_a_launch() {
    let world = a_world(12 * GB, TB, true);
    let (first, second) = (world.waits("one"), world.waits("two"));

    let world = world.relaunched(Choice::ReopenAll, |record| {
        record.waiting_for_disk[0].pool = Some("crew".to_owned());
    });
    assert_eq!(waiting_in(&world.held), [first, second], "both are listed");
    assert!(matches!(world.waited(first), Waited::ForDisk { needs }
            if needs.contains("only the person starts it")),);

    crate::diskwait::resume_one(&world.held, world.room(21 * GB));
    until("the one behind it starts", || is_open(&world.held, second));
    crate::diskwait::resume_one(&world.held, world.room(21 * GB));
    assert_eq!(waiting_in(&world.held), [first], "no reading starts it");

    world.starts_anyway(first).expect("the person starts it");
    until("the person's starts", || is_open(&world.held, first));
}

#[test]
fn a_dispatch_past_the_room_kept_for_waiting_tasks_is_refused_and_nothing_is_lost() {
    let world = a_world(12 * GB, TB, true);
    let first = world.waits("one");
    let one = world.held.chats().waiting_for_disk().remove(0);
    // Other chats' tasks: with as long a brief as there is until no more go in, then with a short
    // one, so what is left holds not even the steward's next.
    let mut number = 9_000;
    for bytes in [purlis_core::handoff::FIRST_MESSAGE_MAX_BYTES - 100, 1] {
        let brief = "b".repeat(bytes);
        loop {
            number += 1;
            let mut task = one.clone();
            task.chat.number = Some(number);
            task.chat.label = Some(format!("task {number}"));
            if let Some(from) = &mut task.chat.from {
                from.chat = number + 1_000;
                from.id = None;
                from.root = None;
            }
            task.id = format!("01K6E8ZK6V4Q9T0N3M2B{number:06}");
            task.message = format!("[a stamp]\n\n{brief}");
            task.brief.clone_from(&brief);
            if !world.held.chats().has_room_to_wait(&task) {
                break;
            }
            let slot = world.held.chats().reserve(number, task.chat.clone());
            world.held.chats().waits_for_disk(task, slot);
        }
    }
    let full = waiting_in(&world.held);
    assert!(full.len() > 30, "{full:?}");

    let said = world.dispatches("two");
    assert_eq!(
        refused(&said),
        "this task has to wait for disk, and the tasks waiting for disk already fill the room \
         purlis keeps for them, so nothing was started. Dispatch it again once one of them has \
         started. `purlis dispatch list` shows which of them are yours, and `purlis dispatch \
         cancel <number>` cancels one you no longer need."
    );
    assert_eq!(waiting_in(&world.held), full, "each still waits");
    assert_eq!(
        folders(&world.held),
        Vec::<String>::new(),
        "nothing was cut"
    );
    let record = purlis_core::reopen::read_or_refusal(world.held.root()).expect("it reads back");
    assert!(
        record
            .chats
            .iter()
            .any(|chat| chat.number == Some(world.steward)),
        "the open chat is in it"
    );
    assert_eq!(written(&world.held), full, "and every task");

    // One that is cancelled makes room, and the same dispatch waits: its refusal kept no slot.
    crate::diskwait::cancel(&world.held, 10_001, 9_001, "no longer needed").expect("it waits");
    let said = world.dispatches("two");
    assert!(matches!(said, Answer::WaitingForDisk { .. }), "{said:?}");
    assert_eq!(waiting_in(&world.held)[0], first);
}

#[test]
fn a_task_of_one_project_waits_behind_another_project_s_on_the_same_disk() {
    let mut world = a_world(12 * GB, TB, true);
    let other = a_plane_with_personas();
    let there = std::fs::canonicalize(other.root.parent().expect("its folder")).expect("its path");
    let at = world.disk.at.clone();
    let volumes = Volumes::new()
        .disk(&at, 12 * GB, TB)
        .also(world.plane.root.parent().expect("its folder"), &at)
        .also(&there, &at)
        .also(other.root.parent().expect("its folder"), &at);
    world.disk.volumes = Arc::new(volumes);
    // Both open on the one disk, each in an app of its own.
    let World {
        disk,
        host,
        planes,
        held,
        plane,
        ..
    } = world;
    bounded("the first app, closing its project", move || {
        drop((host, planes, held));
    });
    let open = |plane: &Plane, clone_too: bool| {
        let planes = disk.app(plane, &Pretend::default());
        let id = planes.open(&plane.root);
        let held = planes.held(&id).expect("held");
        held.arrival_followed().store(true, Ordering::SeqCst);
        if clone_too {
            a_clone(held.root());
        }
        let clone = held.root().join("workspaces/alpha/api");
        let steward = a_chat_as(&held, &plane.root, Some("steward"), &clone);
        (planes, id, held, steward)
    };
    let one = open(&plane, false);
    let two = open(&other, true);
    let dispatches = |of: &(Planes, PlaneId, Arc<Held>, u32), name: &str| {
        dispatch_in(
            &of.2,
            &of.1,
            &Tickets::default(),
            of.3,
            (None, name),
            "worktree",
        )
        .0
    };
    let Answer::WaitingForDisk { chat: first, .. } = dispatches(&one, "one") else {
        panic!("below the floor it waits")
    };
    // Past the floor and short of the step above it: a disk nobody waited for would be cut on.
    disk.has(17 * GB);

    let said = dispatches(&two, "two");

    let Answer::WaitingForDisk { chat: second, .. } = said else {
        panic!("behind the other project's, not {said:?}")
    };
    let room = purlis_core::diskwait::Room {
        device: purlis_core::measure::Volume::mount(&*disk.volumes, &at)
            .expect("the disk")
            .device,
        free: 21 * GB,
        size: TB,
    };
    crate::diskwait::resume_one(&two.2, room);
    assert_eq!(waiting_in(&two.2), [second], "the later one waits its turn");
    crate::diskwait::resume_one(&one.2, room);
    until("the earlier starts", || is_open(&one.2, first));
    crate::diskwait::resume_one(&two.2, room);
    until("then the later", || is_open(&two.2, second));
}

/// What let each waiting task through, oldest first.
fn let_by(world: &World) -> Vec<purlis_core::diskwait::LetBy> {
    world
        .held
        .chats()
        .waiting_for_disk()
        .iter()
        .map(|task| task.let_by)
        .collect()
}

#[test]
fn a_task_a_chat_s_grant_let_through_starts_after_a_launch() {
    use purlis_core::diskwait::LetBy;

    let world = a_world(12 * GB, TB, true);
    let task = world.waits_once_allowed_for_this_chat("devops", "check the cluster");
    assert_eq!(let_by(&world), [LetBy::Chat]);

    // The launch forgets the chat's grant, which nobody took back.
    let world = world.relaunched(Choice::ReopenAll, |_| {});
    crate::diskwait::resume_one(&world.held, world.room(21 * GB));

    until("it starts", || is_open(&world.held, task));
}

#[test]
fn a_chat_s_grant_taken_back_while_its_task_waits_is_still_taken_back_after_a_launch() {
    use purlis_core::diskwait::LetBy;

    let world = a_world(12 * GB, TB, true);
    let task = world.waits_once_allowed_for_this_chat("devops", "check the cluster");
    world.held.dispatch_grants().clear_grants();
    crate::diskwait::chat_grants_taken_back(&world.held);

    let world = world.relaunched(Choice::ReopenAll, |_| {});
    assert_eq!(let_by(&world), [LetBy::Standing]);
    crate::diskwait::resume_one(&world.held, world.room(21 * GB));

    assert!(!is_open(&world.held, task));
    assert!(record_of(&world.held, task).did_not_start);
}
