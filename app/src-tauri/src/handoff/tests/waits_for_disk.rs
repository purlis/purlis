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

/// A `Measure` that walks nothing.
struct Nothing;

impl purlis_core::measure::Measure for Nothing {
    fn kb(&self, paths: &[PathBuf]) -> Vec<Option<u64>> {
        vec![Some(4); paths.len()]
    }
}

/// One disk under the project, on one clock, whatever app has it open.
struct Disk {
    clock: Arc<VirtualClock>,
    volumes: Arc<Volumes>,
    /// Where the disk is: the folder the project is in.
    at: PathBuf,
    data: tempfile::TempDir,
    _on: tasks_wait::Guard,
}

impl Disk {
    /// The disk `plane` is on, `free` of `size` bytes free, with tasks waiting for it or not.
    fn under(plane: &Plane, free: u64, size: u64, wait: bool) -> Disk {
        let on = tasks_wait_for_a_test(wait);
        let at = std::fs::canonicalize(&plane.root)
            .expect("the project")
            .parent()
            .expect("its folder")
            .to_path_buf();
        let volumes = Volumes::new().disk(&at, free, size);
        // Reached by the path the project was made at too, where the two differ (macOS).
        let volumes = volumes.also(plane.root.parent().expect("its folder"), &at);
        Disk {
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
    disk: Disk,
    host: Pretend,
    planes: Planes,
    id: PlaneId,
    held: Arc<Held>,
    clone: PathBuf,
    steward: u32,
    // Last, so its folder goes after what works in it.
    plane: Plane,
}

fn a_world(free: u64, size: u64, wait: bool) -> World {
    let plane = a_plane_with_personas();
    let disk = Disk::under(&plane, free, size, wait);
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

    fn starts_anyway(&self, number: u32) -> Result<String, String> {
        let start = crate::startanyway::started(&self.planes, &self.id, number)?;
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
    purlis_core::reopen::read(held.root())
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
    let mut disk = Disk::under(&plane, 12 * GB, TB, true);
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
    assert!(!TASKS_WAIT_AS_SHIPPED);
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
    let room = purlis_core::diskwait::Room {
        device: world
            .held
            .with_sweeper(|sweeper| sweeper.measure().cloned())
            .flatten()
            .expect("its measure worker")
            .device(&world.disk.at)
            .expect("its disk"),
        free: 21 * GB,
        size: TB,
    };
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
    // `the_floor_swaps_to_an_unthrottled_child_and_exit_70_runs_plain`.
    let world = a_world(12 * GB, TB, true);
    let runs = || {
        world
            .held
            .with_sweeper(|sweeper| sweeper.seen().runs)
            .expect("its sweeper")
    };
    until("the sweep its opening asks for", || runs() == 1);
    // The clock stands still, so nothing but what waits asks for another.
    crate::worktrees::cut_branch(world.held.root(), None, "alpha", "api", Some("mine"))
        .expect("New branch cuts");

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
