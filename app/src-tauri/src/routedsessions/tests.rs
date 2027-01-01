// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A project's chats routed by workspace (#2046): this machine's host and a pool's runner, each
//! a host that runs nothing, so where each chat and each command goes is what is seen.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::{Arc, Mutex};

use purlis_core::engine::Size;
use purlis_core::session::Exit;

use super::*;
use crate::host::pretend::Pretend;

/// `app` runs on pool `builds`, `stale` names a pool this machine does not keep, every other
/// workspace runs here.
/// A start's own choice comes first, as `purlis_core::machine::Store::chat_place` orders it.
fn runs_on() -> RunsOn {
    use purlis_core::machine::StartChoice;
    Arc::new(|workspace, start| match (start, workspace) {
        (Some(StartChoice::ThisMachine), _) => Ok(None),
        (Some(StartChoice::Pool(pool)), _) if pool == "builds" => Ok(Some(pool.clone())),
        (Some(StartChoice::Pool(pool)), _) => Err(format!(
            "This chat was to start on pool {pool}: it is not kept"
        )),
        (None, Some("app")) => Ok(Some("builds".to_owned())),
        (None, Some("stale")) => {
            Err("Workspace stale runs its chats on pool gone: it is not kept".to_owned())
        }
        (None, _) => Ok(None),
    })
}

fn on_pools() -> OnPools {
    Arc::new(|| BTreeMap::from([("builds".to_owned(), vec!["app".to_owned()])]))
}

struct World {
    here: Pretend,
    builds: Pretend,
    made: Arc<Mutex<Vec<String>>>,
    sessions: RoutedSessions,
}

fn a_world() -> World {
    let (here, builds) = (Pretend::default(), Pretend::default());
    builds.on_a_runner();
    let made: Arc<Mutex<Vec<String>>> = Arc::default();
    let to_a_pool: ToAPool = {
        let (builds, made) = (builds.clone(), Arc::clone(&made));
        Arc::new(move |pool| {
            made.lock().unwrap().push(pool.to_owned());
            match pool {
                "builds" => Ok(Box::new(builds.clone()) as Box<dyn SessionHost>),
                other => Err(format!("pool {other} is not kept")),
            }
        })
    };
    let sessions = RoutedSessions::new(
        Path::new("/planes/a"),
        Box::new(here.clone()),
        runs_on(),
        on_pools(),
        to_a_pool,
    );
    World {
        here,
        builds,
        made,
        sessions,
    }
}

fn named_in(workspace: &str) -> Named {
    Named {
        workspace: Some(workspace.to_owned()),
        ..crate::hostedsessions::tests::by_its_names()
    }
}

fn a_sink() -> Sink {
    Box::new(|_| {})
}

/// What this machine's store keeps of the project's runner chats, which outlives a window.
#[derive(Default)]
struct TheStore {
    chats: Mutex<BTreeMap<u32, purlis_core::machine::ChatOnPool>>,
    owed: Mutex<BTreeMap<String, BTreeSet<String>>>,
    all_recorded: Mutex<bool>,
}

impl TheStore {
    fn owes(&self, pool: &str, workspace: &str) {
        self.owed
            .lock()
            .unwrap()
            .entry(pool.to_owned())
            .or_default()
            .insert(workspace.to_owned());
    }
}

impl KeptPlaces for TheStore {
    fn keep(&self, number: u32, pool: &str, workspace: &str) {
        self.chats.lock().unwrap().insert(
            number,
            purlis_core::machine::ChatOnPool {
                pool: pool.to_owned(),
                workspace: workspace.to_owned(),
                runner: None,
                rest: Default::default(),
            },
        );
    }

    fn leave(&self, number: u32) {
        let left = self.chats.lock().unwrap().remove(&number);
        if let Some(chat) = left {
            self.owes(&chat.pool, &chat.workspace);
        }
    }

    fn forget(&self, number: u32) {
        self.chats.lock().unwrap().remove(&number);
    }

    fn fetched(&self, pool: &str, workspace: &str) {
        if let Some(workspaces) = self.owed.lock().unwrap().get_mut(pool) {
            workspaces.remove(workspace);
        }
    }

    fn chats(&self) -> BTreeMap<u32, purlis_core::machine::ChatOnPool> {
        self.chats.lock().unwrap().clone()
    }

    fn owed(&self) -> BTreeMap<String, BTreeSet<String>> {
        self.owed.lock().unwrap().clone()
    }

    fn all_recorded(&self) -> bool {
        *self.all_recorded.lock().unwrap()
    }

    fn mark_all_recorded(&self) {
        *self.all_recorded.lock().unwrap() = true;
    }
}

/// A machine with two pools, whose store and hosts outlive each window started on it, and whose
/// setting moves: each `window` is a new router, as a restart makes.
struct AMachine {
    here: Pretend,
    builds: Pretend,
    tests: Pretend,
    made: Arc<Mutex<Vec<String>>>,
    store: Arc<TheStore>,
    setting: Arc<Mutex<BTreeMap<String, String>>>,
}

impl AMachine {
    /// `app` runs on pool `builds`.
    fn new() -> AMachine {
        let (builds, tests) = (Pretend::default(), Pretend::default());
        builds.on_a_runner();
        tests.on_a_runner();
        AMachine {
            here: Pretend::default(),
            builds,
            tests,
            made: Arc::default(),
            store: Arc::default(),
            setting: Arc::new(Mutex::new(BTreeMap::from([(
                "app".to_owned(),
                "builds".to_owned(),
            )]))),
        }
    }

    /// `app` runs on `pool` from now on, or on this machine.
    fn moves_app_to(&self, pool: Option<&str>) {
        let mut setting = self.setting.lock().unwrap();
        match pool {
            Some(pool) => setting.insert("app".to_owned(), pool.to_owned()),
            None => setting.remove("app"),
        };
    }

    fn window(&self) -> RoutedSessions {
        self.window_at(Path::new("/planes/a"))
    }

    fn window_at(&self, root: &Path) -> RoutedSessions {
        let runs_on: RunsOn = {
            let setting = Arc::clone(&self.setting);
            Arc::new(move |workspace, _start| {
                Ok(workspace.and_then(|workspace| setting.lock().unwrap().get(workspace).cloned()))
            })
        };
        let on_pools: OnPools = {
            let setting = Arc::clone(&self.setting);
            Arc::new(move || {
                let mut on: BTreeMap<String, Vec<String>> = BTreeMap::new();
                for (workspace, pool) in setting.lock().unwrap().iter() {
                    on.entry(pool.clone()).or_default().push(workspace.clone());
                }
                on
            })
        };
        let to_a_pool: ToAPool = {
            let (builds, tests) = (self.builds.clone(), self.tests.clone());
            let made = Arc::clone(&self.made);
            Arc::new(move |pool| {
                made.lock().unwrap().push(pool.to_owned());
                match pool {
                    "builds" => Ok(Box::new(builds.clone()) as Box<dyn SessionHost>),
                    "tests" => Ok(Box::new(tests.clone()) as Box<dyn SessionHost>),
                    other => Err(format!("pool {other} is not kept")),
                }
            })
        };
        let store: Arc<dyn KeptPlaces> = self.store.clone();
        RoutedSessions::new(
            root,
            Box::new(self.here.clone()),
            runs_on,
            on_pools,
            to_a_pool,
        )
        .keeping_chats(ChatsKept::in_places(store))
    }

    /// A chat of `app` running on its pool, its window gone.
    fn a_chat_left_on_builds(&self) -> u32 {
        let window = self.window();
        let number = window
            .open_named(None, &named_in("app"), Default::default(), &|_| {})
            .expect("it starts on the pool")
            .number;
        window.chats_kept.settled();
        self.builds.leaves_running(number, None);
        number
    }

    fn pools_reached(&self) -> Vec<String> {
        self.made.lock().unwrap().clone()
    }

    fn kept(&self) -> Vec<u32> {
        self.store.chats().into_keys().collect()
    }

    fn owed_from(&self, pool: &str) -> Vec<String> {
        self.store
            .owed()
            .remove(pool)
            .unwrap_or_default()
            .into_iter()
            .collect()
    }
}

#[test]
fn a_chat_is_taken_back_from_the_pool_it_ran_on_by_a_window_started_after_the_setting_moved() {
    for moved_to in [None, Some("tests")] {
        let machine = AMachine::new();
        let number = machine.a_chat_left_on_builds();
        machine.moves_app_to(moved_to);
        machine.made.lock().unwrap().clear();

        let back = machine.window();
        assert!(back.left_running_in(number, Some("app")));
        assert_eq!(back.pool_of(number).as_deref(), Some("builds"));
        assert_eq!(back.reattach(number, &|_| {}), Ok(number));
        assert_eq!(machine.builds.reattached(), vec![number]);
        assert_eq!(machine.pools_reached(), vec!["builds".to_owned()]);
        assert_eq!(machine.kept(), vec![number], "it runs there still");
    }
}

/// **A chat with no record is taken back on its pool's word once per project, at the first
/// restart, and never after** (ruled 2026-11-08, amending D-4683-1): from then on every chat this
/// window starts on a pool has a record, so a number the pool claims with none is not one of ours.
#[test]
fn a_chat_with_no_record_is_taken_back_at_the_first_restart_alone() {
    let machine = AMachine::new();
    let first = machine.window();
    first.close_what_was_not_reattached();
    first.chats_kept.settled();
    let number = 41;
    machine.builds.leaves_running(number, None);

    let again = machine.window();

    assert!(!again.left_running_in(number, Some("app")));
    assert!(machine.kept().is_empty());
}

#[test]
fn a_chat_with_no_record_is_kept_where_a_restart_takes_it_back_and_found_there_after_the_setting_moves()
 {
    let machine = AMachine::new();
    // Started on its pool by a window from before records were kept (#4683).
    let number = 41;
    machine.builds.leaves_running(number, None);

    let back = machine.window();
    assert!(back.left_running_in(number, Some("app")));
    assert_eq!(back.reattach(number, &|_| {}), Ok(number));
    back.close_what_was_not_reattached();
    back.chats_kept.settled();
    assert_eq!(
        machine.kept(),
        vec![number],
        "the window took it back there"
    );

    // Its window goes, it runs on, and the setting moves.
    machine.builds.leaves_running(number, None);
    machine.moves_app_to(Some("tests"));
    machine.tests.leaves_running(number, None);
    machine.made.lock().unwrap().clear();
    let again = machine.window();
    assert!(again.left_running_in(number, Some("app")));
    assert_eq!(again.pool_of(number).as_deref(), Some("builds"));
    assert_eq!(machine.pools_reached(), vec!["builds".to_owned()]);
}

#[test]
fn a_chat_with_no_record_its_pool_says_it_runs_is_kept_only_once_it_is_taken_back() {
    let machine = AMachine::new();
    machine.builds.leaves_running(41, None);
    machine.builds.leaves_running(42, None);

    let back = machine.window();
    assert!(back.left_running_in(41, Some("app")));
    assert!(back.left_running_in(42, Some("app")));
    back.chats_kept.settled();
    assert!(
        machine.kept().is_empty(),
        "a runner's word alone keeps none"
    );
    back.reattach(41, &|_| {}).unwrap();
    back.close_what_was_not_reattached();
    back.chats_kept.settled();
    assert_eq!(machine.kept(), vec![41], "42 was closed, not taken back");
}

#[test]
fn a_chat_found_with_no_record_and_not_taken_back_by_the_put_back_is_never_kept_after() {
    let machine = AMachine::new();
    machine.builds.leaves_running(41, None);
    let back = machine.window();
    assert!(back.left_running_in(41, Some("app")));
    back.close_what_was_not_reattached();
    machine.builds.leaves_running(41, None);
    let _ = back.reattach(41, &|_| {});
    back.chats_kept.settled();
    assert!(machine.kept().is_empty(), "{:?}", machine.kept());
}

#[test]
fn a_record_for_another_workspace_is_left_as_it_is_when_its_number_is_found_on_the_setting() {
    let machine = AMachine::new();
    machine.store.keep(41, "tests", "fleet");
    machine.builds.leaves_running(41, None);
    let back = machine.window();
    assert!(back.left_running_in(41, Some("app")));
    back.reattach(41, &|_| {}).unwrap();
    back.chats_kept.settled();
    assert_eq!(
        machine.store.chats().get(&41).map(|chat| chat.pool.clone()),
        Some("tests".to_owned())
    );
}

#[test]
fn a_kept_chat_is_asked_of_its_one_pool_and_not_of_the_one_its_workspace_moved_to() {
    let machine = AMachine::new();
    let number = machine.a_chat_left_on_builds();
    machine.builds.close_what_was_not_reattached();
    machine.moves_app_to(Some("tests"));
    machine.tests.leaves_running(number, None);
    machine.made.lock().unwrap().clear();

    let back = machine.window();
    assert!(!back.left_running_in(number, Some("app")));
    assert_eq!(machine.pools_reached(), vec!["builds".to_owned()]);
    assert_eq!(back.pool_of(number), None);
}

#[test]
fn a_kept_pool_is_asked_only_for_the_workspace_the_chat_ran_in() {
    let machine = AMachine::new();
    let number = machine.a_chat_left_on_builds();
    machine.moves_app_to(None);
    machine.made.lock().unwrap().clear();

    let back = machine.window();
    assert!(!back.left_running_in(number, Some("fleet")));
    assert!(!back.left_running_in(number, None));
    assert!(machine.pools_reached().is_empty(), "no pool was asked");
    assert_eq!(back.pool_of(number), None);
}

#[test]
fn a_chat_closed_on_a_pool_is_never_asked_for_again_and_its_branches_stay_owed() {
    let machine = AMachine::new();
    let window = machine.window();
    let number = window
        .open_named(None, &named_in("app"), Default::default(), &|_| {})
        .unwrap()
        .number;
    window.close(number).expect("it closes");
    window.chats_kept.settled();
    assert!(machine.kept().is_empty());
    assert_eq!(machine.owed_from("builds"), vec!["app".to_owned()]);

    // A runner that says otherwise, with the setting moved, is not asked.
    machine.moves_app_to(None);
    machine.builds.leaves_running(number, None);
    machine.made.lock().unwrap().clear();
    assert!(!machine.window().left_running_in(number, Some("app")));
    assert!(machine.pools_reached().is_empty(), "no pool was asked");
}

#[test]
fn a_start_that_lands_here_takes_its_number_out_of_what_a_restart_asks() {
    let machine = AMachine::new();
    machine.store.keep(7, "builds", "app");
    machine.store.keep(8, "builds", "app");
    machine.store.keep(9, "builds", "app");
    machine.moves_app_to(None);
    machine.here.on_a_runner();
    let window = machine.window();

    window.open(Some(7), &Opening::default(), &|_| {}).unwrap();
    window
        .open_named(Some(8), &named_in("fleet"), Default::default(), &|_| {})
        .unwrap();
    machine.here.leaves_running(9, None);
    assert!(window.left_running_in(9, Some("app")));
    window.reattach(9, &|_| {}).unwrap();
    window.chats_kept.settled();

    assert!(machine.kept().is_empty());
    assert_eq!(
        machine.owed_from("builds"),
        vec!["app".to_owned()],
        "what ran there still comes back"
    );
    for number in [7, 8, 9] {
        assert_eq!(window.pool_of(number), None);
    }
}

#[test]
fn a_start_a_runner_refuses_keeps_no_record() {
    let machine = AMachine::new();
    let window = machine.window();
    machine.builds.refuses(Some("the runner is full"));
    window
        .open_named(None, &named_in("app"), Default::default(), &|_| {})
        .map(|composed| composed.number)
        .expect_err("refused");
    window.chats_kept.settled();
    assert!(machine.kept().is_empty());
    assert!(
        machine.owed_from("builds").is_empty(),
        "nothing ran there to come back"
    );
}

#[test]
fn a_chat_is_kept_before_its_runner_starts_it_so_a_quick_end_leaves_no_record() {
    let machine = AMachine::new();
    let window = machine.window();
    window.when_one_ends(Arc::new(|_, _| {}));
    let number = window
        .open_named(None, &named_in("app"), Default::default(), &|announced| {
            window.chats_kept.settled();
            assert_eq!(machine.kept(), vec![announced]);
        })
        .unwrap()
        .number;
    machine.builds.program_ends(number, Exit::Code(0));
    window.chats_kept.settled();
    assert!(machine.kept().is_empty());
}

#[test]
fn a_chat_that_ends_comes_back_from_its_own_pool_alone_and_only_a_clean_fetch_settles_it() {
    let machine = AMachine::new();
    let window = machine.window();
    window.when_one_ends(Arc::new(|_, _| {}));
    let number = window
        .open_named(None, &named_in("app"), Default::default(), &|_| {})
        .unwrap()
        .number;
    // Another workspace on the pool the setting moved to, and a chat of it.
    machine.moves_app_to(Some("tests"));
    let there = machine.window();
    let other = there
        .open_named(None, &named_in("app"), Default::default(), &|_| {})
        .unwrap()
        .number;
    there.chats_kept.settled();

    machine.builds.fetch_fails_with(Some("the link went"));
    machine.builds.program_ends(number, Exit::Code(0));
    let wait_for = |fetches: usize| {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while machine.builds.fetched().len() < fetches {
            assert!(std::time::Instant::now() < deadline, "never fetched");
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let _one_at_a_time = lock(&window.shared.fetching);
        window.chats_kept.settled();
    };
    wait_for(1);
    assert_eq!(
        machine.builds.fetched(),
        vec![("app".to_owned(), "builds".to_owned())],
        "from the pool it ran on, whatever the setting says now"
    );
    assert!(machine.tests.fetched().is_empty(), "from no other pool");
    assert_eq!(
        machine.owed_from("builds"),
        vec!["app".to_owned()],
        "a fetch that failed leaves it owed"
    );

    // The next one, as the window's focus asks for it, finds it owed and settles it.
    machine.builds.fetch_fails_with(None);
    let (failed, _) = fetch_back_all(
        &window.shared,
        &window.on_pools,
        &window.fetch_from,
        &window.to_a_pool,
        &window.draining_of,
        &window.chats_kept,
    );
    assert_eq!(failed, Vec::<String>::new());
    window.chats_kept.settled();
    assert!(machine.owed_from("builds").is_empty());
    assert!(
        machine
            .builds
            .fetched()
            .iter()
            .filter(|one| one.1 == "builds")
            .count()
            >= 2
    );
    assert_eq!(machine.kept(), vec![other], "a chat running stays kept");
}

#[test]
fn a_chat_whose_link_went_stays_kept_for_the_next_window_to_ask() {
    let machine = AMachine::new();
    let window = machine.window();
    window.when_one_ends(Arc::new(|_, _| {}));
    let number = window
        .open_named(None, &named_in("app"), Default::default(), &|_| {})
        .unwrap()
        .number;
    machine.builds.program_ends_with_its_host(number);
    window.chats_kept.settled();
    assert_eq!(machine.kept(), vec![number]);
}

#[test]
fn a_program_a_runner_says_ended_by_a_hangup_is_an_end_like_any_other() {
    let machine = AMachine::new();
    let window = machine.window();
    window.when_one_ends(Arc::new(|_, _| {}));
    let number = window
        .open_named(None, &named_in("app"), Default::default(), &|_| {})
        .unwrap()
        .number;
    machine.builds.program_ends(
        number,
        Exit::Signal(crate::hostedsessions::ENDED_WITH_THE_HOST.to_owned()),
    );
    window.chats_kept.settled();
    assert!(machine.kept().is_empty());
}

#[test]
fn a_put_back_keeps_a_record_where_a_pools_draining_runners_cant_be_told() {
    let machine = AMachine::new();
    machine.store.keep(7, "builds", "app");
    machine.moves_app_to(None);
    let window =
        machine
            .window()
            .taking_back_from(Arc::new(|_: &str| -> Vec<Result<String, String>> {
                vec![Err("docker did not answer".to_owned())]
            }));
    window.close_what_was_not_reattached();
    window.chats_kept.settled();
    assert_eq!(machine.kept(), vec![7]);
}

#[test]
fn a_chat_whose_runner_went_leaves_its_record_and_fetches_nothing() {
    let machine = AMachine::new();
    let window = machine.window();
    window.when_one_ends(Arc::new(|_, _| {}));
    let number = window
        .open_named(None, &named_in("app"), Default::default(), &|_| {})
        .unwrap()
        .number;
    machine.builds.program_ends(
        number,
        Exit::Signal(crate::hostedsessions::ITS_RUNNER_WENT.to_owned()),
    );
    window.chats_kept.settled();
    assert!(machine.kept().is_empty());
    assert!(machine.builds.fetched().is_empty());
}

#[test]
fn a_put_back_settles_a_record_its_pool_said_no_to_and_keeps_one_it_could_not_ask() {
    let machine = AMachine::new();
    machine.store.keep(7, "builds", "app");
    machine.moves_app_to(None);
    let window = machine.window();
    window.close_what_was_not_reattached();
    window.chats_kept.settled();
    assert!(machine.kept().is_empty(), "its pool says it isn't there");

    machine.store.keep(8, "builds", "app");
    machine.builds.cannot_say_what_it_left();
    let window = machine.window();
    window.close_what_was_not_reattached();
    window.chats_kept.settled();
    assert_eq!(machine.kept(), vec![8], "not while its answer is unknown");

    machine.store.keep(9, "gone", "app");
    let window = machine.window();
    window.close_what_was_not_reattached();
    window.chats_kept.settled();
    assert_eq!(machine.kept(), vec![8, 9], "a pool that can't be reached");
}

#[test]
fn a_put_back_closes_only_what_was_kept_on_a_pool_no_workspace_runs_on() {
    let machine = AMachine::new();
    let taken_back = machine.a_chat_left_on_builds();
    let no_tab = machine.a_chat_left_on_builds();
    let not_ours = 900;
    machine.builds.leaves_running(not_ours, None);
    machine.moves_app_to(None);

    let back = machine.window();
    assert!(back.left_running_in(taken_back, Some("app")));
    back.reattach(taken_back, &|_| {}).unwrap();
    back.close_what_was_not_reattached();
    back.chats_kept.settled();

    assert_eq!(machine.builds.closed_left(), vec![no_tab]);
    assert!(
        machine.builds.left_running(not_ours),
        "it isn't this window's"
    );
    assert_eq!(machine.kept(), vec![taken_back]);
}

#[test]
fn a_put_back_on_a_pool_a_workspace_runs_on_still_closes_all_it_did_not_take_back() {
    let machine = AMachine::new();
    let no_tab = machine.a_chat_left_on_builds();
    let unrecorded = 900;
    machine.builds.leaves_running(unrecorded, None);
    let back = machine.window();
    assert!(back.left_running_in(unrecorded, Some("app")));
    machine.builds.leaves_running(901, None);
    back.close_what_was_not_reattached();
    let closed: BTreeSet<u32> = machine.builds.closed_left().into_iter().collect();
    assert!(
        closed.contains(&no_tab) && closed.contains(&901),
        "{closed:?}"
    );
}

#[test]
fn a_chat_in_a_workspace_set_to_a_pool_starts_on_its_runner_and_every_command_follows_it() {
    let world = a_world();
    assert!(
        world
            .sessions
            .composes_its_harness_chats_in(Some("app"), None)
    );
    assert!(
        !world
            .sessions
            .composes_its_harness_chats_in(Some("fleet"), None)
    );
    assert!(
        world.made.lock().unwrap().is_empty(),
        "no runner is reached to say so"
    );

    let on_the_runner = world
        .sessions
        .open_named(None, &named_in("app"), Default::default(), &|_| {})
        .expect("started on the runner")
        .number;
    assert_eq!(world.builds.named().len(), 1, "the runner composed it");
    assert!(world.here.named().is_empty());

    // Its view, its input, its size, its readiness and its stop go to the runner.
    world.sessions.watch(on_the_runner, a_sink()).unwrap();
    world.sessions.input(on_the_runner, b"go\r").unwrap();
    world
        .sessions
        .resize(
            on_the_runner,
            Size {
                columns: 100,
                rows: 30,
            },
        )
        .unwrap();
    world.sessions.readiness(on_the_runner).unwrap();
    assert_eq!(world.builds.typed(on_the_runner), vec![b"go\r".to_vec()]);
    assert!(world.here.typed(on_the_runner).is_empty());
    assert_eq!(world.sessions.running(), vec![on_the_runner]);
    world.sessions.close(on_the_runner).unwrap();
    assert!(world.builds.running().is_empty());

    // A shell in that workspace runs here, where the window composed it.
    let shell = world
        .sessions
        .open(None, &Opening::default(), &|_| {})
        .unwrap();
    assert_eq!(world.here.running(), vec![shell]);
    world.sessions.input(shell, b"ls\r").unwrap();
    assert_eq!(world.here.typed(shell), vec![b"ls\r".to_vec()]);
}

#[test]
fn a_start_that_chose_where_it_runs_runs_there_whatever_its_workspace_says() {
    use purlis_core::machine::StartChoice;
    let world = a_world();
    let on_builds = Some(StartChoice::Pool("builds".to_owned()));
    let here = Some(StartChoice::ThisMachine);
    assert_eq!(
        world.sessions.pool_for(Some("fleet"), on_builds.as_ref()),
        Some("builds".to_owned())
    );
    assert_eq!(world.sessions.pool_for(Some("app"), here.as_ref()), None);
    assert!(
        world
            .sessions
            .composes_its_harness_chats_in(Some("fleet"), on_builds.as_ref())
    );
    assert!(
        !world
            .sessions
            .composes_its_harness_chats_in(Some("app"), here.as_ref())
    );

    let chose_the_pool = Named {
        runs_on: on_builds.clone(),
        ..named_in("fleet")
    };
    let on_the_runner = world
        .sessions
        .open_named(None, &chose_the_pool, Default::default(), &|_| {})
        .expect("started on the pool it chose")
        .number;
    assert_eq!(world.builds.named().len(), 1, "the runner composed it");
    assert_eq!(
        world.sessions.pool_of(on_the_runner).as_deref(),
        Some("builds")
    );

    let chose_here = Named {
        runs_on: here,
        ..named_in("app")
    };
    // This machine's stand-in composes no chat by its names: its own refusal says it went there.
    let went_here = world
        .sessions
        .open_named(None, &chose_here, Default::default(), &|_| {})
        .expect_err("this machine's stand-in composes none");
    assert_eq!(went_here, crate::host::NOT_COMPOSED_HERE);
    assert_eq!(
        world.builds.named().len(),
        1,
        "nothing more went to the runner"
    );

    let chose_a_gone_pool = Named {
        runs_on: Some(StartChoice::Pool("gone".to_owned())),
        ..named_in("fleet")
    };
    let refused = world
        .sessions
        .open_named(None, &chose_a_gone_pool, Default::default(), &|_| {})
        .expect_err("a pool that is gone starts nothing");
    assert!(refused.contains("pool gone"), "{refused}");
    assert!(
        world.here.named().is_empty(),
        "never started here in its place"
    );
}

#[test]
fn chat_numbers_never_collide_between_this_machine_and_a_pool() {
    let world = a_world();
    let mut numbers = Vec::new();
    for workspace in ["app", "fleet", "app", "fleet", "app"] {
        let number = world
            .sessions
            .open_named(None, &named_in(workspace), Default::default(), &|_| {})
            .map(|composed| composed.number)
            .or_else(|_| {
                // This machine's pretend host composes nothing: a chat here starts from its
                // window's launch.
                world.sessions.open(None, &Opening::default(), &|_| {})
            })
            .unwrap();
        numbers.push(number);
    }
    let mut unique = numbers.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), numbers.len(), "{numbers:?}");
    // Each runner chat's number was dealt by this machine's host, which knows it went out.
    assert!(world.sessions.dealt() >= *numbers.iter().max().unwrap());
    // A number that went out is said to every host, a pool's made after it included.
    world.sessions.already_dealt(40);
    assert!(world.builds.dealt() >= 40);
    assert!(world.sessions.deal() > 40);
}

#[test]
fn a_workspace_naming_a_pool_this_machine_does_not_keep_starts_nothing_anywhere() {
    let world = a_world();
    let refused = world
        .sessions
        .open_named(None, &named_in("stale"), Default::default(), &|_| {})
        .map(|composed| composed.number)
        .expect_err("refused");
    assert!(refused.contains("is not kept"), "{refused}");
    assert!(world.here.named().is_empty() && world.builds.named().is_empty());
    assert!(world.here.running().is_empty() && world.builds.running().is_empty());
}

#[test]
fn a_runner_chat_left_running_before_this_window_is_taken_back_from_its_pool() {
    let world = a_world();
    world.builds.leaves_running(7, None);
    assert!(world.sessions.left_running_in(7, Some("app")));
    assert_eq!(world.sessions.reattach(7, &|_| {}).unwrap(), 7);
    assert_eq!(world.builds.reattached(), vec![7]);
    assert!(world.here.reattached().is_empty());
}

const FRESH: &str = "builds/fresh-0123456789abcdef";

/// A world with a chat's fresh runner, reached by [`FRESH`], beside pool `builds`.
fn a_world_with_a_fresh_runner() -> (World, Pretend) {
    let mut world = a_world();
    let fresh = Pretend::default();
    fresh.on_a_runner();
    let to_a_pool: ToAPool = {
        let (builds, fresh) = (world.builds.clone(), fresh.clone());
        Arc::new(move |pool| match pool {
            "builds" => Ok(Box::new(builds.clone()) as Box<dyn SessionHost>),
            FRESH => Ok(Box::new(fresh.clone()) as Box<dyn SessionHost>),
            other => Err(format!("pool {other} is not kept")),
        })
    };
    world.sessions = RoutedSessions::new(
        Path::new("/planes/a"),
        Box::new(world.here.clone()),
        runs_on(),
        on_pools(),
        to_a_pool,
    );
    (world, fresh)
}

/// A chat left running on its fresh runner is its pool's for what asks, and every command after
/// reaches that runner (#4569).
#[test]
fn a_chat_left_running_on_its_own_runner_is_taken_back_from_there() {
    let (world, fresh) = a_world_with_a_fresh_runner();
    fresh.leaves_running(7, None);
    assert!(
        !world.sessions.left_running_in(7, Some("app")),
        "the pool's own runner does not have it"
    );
    assert!(world.sessions.left_running_on(7, FRESH));
    assert_eq!(world.sessions.reattach(7, &|_| {}).unwrap(), 7);
    assert_eq!(fresh.reattached(), vec![7]);
    assert_eq!(world.sessions.pool_of(7).as_deref(), Some("builds"));
    assert!(!world.sessions.left_running_on(8, FRESH));
}

/// Waits for what a fresh runner's end is told, by the thread it runs on.
fn told_of_its_end(sessions: &RoutedSessions, goes: bool) -> Vec<String> {
    let (tell, told) = std::sync::mpsc::channel();
    sessions.take_back_fresh(
        FRESH,
        Some("app"),
        Box::new(move |failed| {
            tell.send(failed).expect("the test waits");
            goes
        }),
    );
    let failed = told
        .recv_timeout(Duration::from_secs(30))
        .expect("the end is told");
    // The host is let go of on that thread, after it is told.
    std::thread::sleep(Duration::from_millis(200));
    failed
}

/// **A fresh runner's work is fetched first, and what ends it hears whether it came** (#4569), and
/// the way to a runner that went goes with it.
#[test]
fn a_fresh_runners_work_comes_back_before_it_goes_and_its_host_with_it() {
    let (world, fresh) = a_world_with_a_fresh_runner();
    assert_eq!(told_of_its_end(&world.sessions, true), Vec::<String>::new());
    assert_eq!(
        fresh.fetched(),
        vec![("app".to_owned(), FRESH.to_owned())],
        "from that runner, by its name"
    );
    assert_eq!(fresh.let_go(), 1, "its link goes with it");
    assert!(!lock(&world.sessions.shared.pools).contains_key(FRESH));
}

/// A runner nothing ran on is asked nothing on its way out (#4569): a refused start's runner goes
/// though the link that would fetch from it is what failed.
#[test]
fn a_runner_nothing_ran_on_goes_with_nothing_fetched() {
    let (world, fresh) = a_world_with_a_fresh_runner();
    fresh.fetch_fails("the link went");
    let (tell, told) = std::sync::mpsc::channel();
    world.sessions.take_back_fresh(
        FRESH,
        None,
        Box::new(move |failed| {
            tell.send(failed).expect("the test waits");
            true
        }),
    );
    let failed: Vec<String> = told
        .recv_timeout(Duration::from_secs(30))
        .expect("the end is told");
    assert_eq!(failed, Vec::<String>::new());
    assert!(fresh.fetched().is_empty());
}

/// **A check that takes minutes holds up no other chat's fetch-back** (#5393), and only what it
/// finds decides whether the runner goes.
#[test]
fn a_fresh_runners_check_holds_up_no_other_fetch_and_decides_whether_it_goes() {
    let (world, fresh) = a_world_with_a_fresh_runner();
    world.sessions.when_one_ends(Arc::new(|_, _| {}));
    let there = world
        .sessions
        .open_named(None, &named_in("app"), Default::default(), &|_| {})
        .unwrap()
        .number;
    let check = Arc::new(std::sync::Barrier::new(2));
    fresh.holds_its_proof(Arc::clone(&check));
    fresh.not_home_says(&["it holds more"]);
    let (tell, told) = std::sync::mpsc::channel();
    world.sessions.take_back_fresh(
        FRESH,
        Some("app"),
        Box::new(move |failed| {
            tell.send(failed).expect("the test waits");
            true
        }),
    );
    check.wait();

    world.builds.program_ends(there, Exit::Code(0));
    let until = std::time::Instant::now() + Duration::from_secs(30);
    while world.builds.fetched().is_empty() {
        assert!(
            std::time::Instant::now() < until,
            "the other chat's fetch waited on the check"
        );
        std::thread::sleep(Duration::from_millis(10));
    }

    check.wait();
    let failed = told
        .recv_timeout(Duration::from_secs(30))
        .expect("the end is told");
    assert_eq!(failed, ["it holds more"]);
}

/// A runner whose work did not come is not looked through: it stays whatever that would find.
#[test]
fn a_fresh_runner_whose_fetch_failed_is_not_looked_through() {
    let (world, fresh) = a_world_with_a_fresh_runner();
    fresh.fetch_fails("the link went");
    assert_eq!(
        told_of_its_end(&world.sessions, false),
        vec!["the link went".to_owned()]
    );
    assert_eq!(fresh.proofs(), 0);
}

/// A window with `app`'s chats on `builds`, one of whose runners, `old`, drains, reached under its
/// own name, as a window that started again reaches it.
fn a_window_with_a_draining_runner(machine: &AMachine) -> (RoutedSessions, Pretend) {
    a_window_with_a_draining_runner_at(machine, Path::new("/planes/a"))
}

/// [`a_window_with_a_draining_runner`], of the project at `root`.
fn a_window_with_a_draining_runner_at(
    machine: &AMachine,
    root: &Path,
) -> (RoutedSessions, Pretend) {
    let old = Pretend::default();
    old.on_a_runner();
    let to_a_pool: ToAPool = {
        let (builds, old) = (machine.builds.clone(), old.clone());
        Arc::new(move |pool| match pool {
            "builds" => Ok(Box::new(builds.clone()) as Box<dyn SessionHost>),
            "builds/old" => Ok(Box::new(old.clone()) as Box<dyn SessionHost>),
            other => Err(format!("pool {other} is not kept")),
        })
    };
    let setting = Arc::clone(&machine.setting);
    let runs_on: RunsOn = Arc::new(move |workspace, _start| {
        Ok(workspace.and_then(|workspace| setting.lock().unwrap().get(workspace).cloned()))
    });
    let store: Arc<dyn KeptPlaces> = machine.store.clone();
    let window = RoutedSessions::new(
        root,
        Box::new(machine.here.clone()),
        runs_on,
        on_pools(),
        to_a_pool,
    )
    .keeping_chats(ChatsKept::in_places(store))
    .taking_back_from(Arc::new(|_: &str| -> Vec<Result<String, String>> {
        vec![Ok("builds/old".to_owned())]
    }));
    (window, old)
}

/// The window's fetch for `workspace` of `builds`, as a chat's end or its focus runs it.
fn fetches_what_is_owed(window: &RoutedSessions) -> Vec<String> {
    let (failed, folders) = fetch_back_owed(
        &window.shared,
        &window.to_a_pool,
        &window.draining_of,
        &window.on_pools,
        &window.chats_kept,
        "builds",
        &BTreeSet::from(["app".to_owned()]),
    );
    folders.iter().for_each(MayGo::ask);
    failed
}

/// **What a draining runner holds is fetched before what is owed from its pool is settled**
/// (#5393), though no chat of this window is on it: its removal goes by that record.
#[test]
fn a_fetch_asks_a_draining_runner_no_host_reaches_and_settles_only_once_it_answered() {
    let machine = AMachine::new();
    machine.store.owes("builds", "app");
    let (window, old) = a_window_with_a_draining_runner(&machine);

    old.fetch_fails_with(Some("the runner did not answer"));
    assert_eq!(fetches_what_is_owed(&window), ["the runner did not answer"]);
    window.chats_kept.settled();
    assert!(
        !machine.store.owed().is_empty(),
        "its runner's work is still owed"
    );

    old.fetch_fails_with(None);
    assert_eq!(fetches_what_is_owed(&window), Vec::<String>::new());
    window.chats_kept.settled();
    assert!(
        old.fetched()
            .contains(&("app".to_owned(), "builds".to_owned())),
        "{:?}",
        old.fetched()
    );
    assert!(machine.store.owed().values().all(BTreeSet::is_empty));
}

/// **A program still running on a draining runner may yet commit**, so a fetch settles nothing
/// until it has ended (#5393): a close is answered before its program ends.
#[test]
fn a_fetch_settles_nothing_while_a_program_still_runs_on_a_draining_runner() {
    let machine = AMachine::new();
    machine.store.owes("builds", "app");
    let (window, old) = a_window_with_a_draining_runner(&machine);
    old.program_still_runs(Some("1 program still runs"));

    assert_eq!(fetches_what_is_owed(&window), ["1 program still runs"]);
    window.chats_kept.settled();
    assert!(!machine.store.owed().values().all(BTreeSet::is_empty));

    old.program_still_runs(None);
    assert_eq!(fetches_what_is_owed(&window), Vec::<String>::new());
    window.chats_kept.settled();
    assert!(machine.store.owed().values().all(BTreeSet::is_empty));
}

/// The pool's own host, whose link is still on a draining runner, is asked the same.
#[test]
fn a_fetch_settles_nothing_while_a_program_runs_where_the_pools_link_still_is() {
    let machine = AMachine::new();
    machine.store.owes("builds", "app");
    let (window, _) = a_window_with_a_draining_runner(&machine);
    machine.builds.reaches("old");
    machine
        .builds
        .program_still_runs(Some("1 program still runs"));

    assert_eq!(fetches_what_is_owed(&window), ["1 program still runs"]);
}

/// A program on the pool's next runner holds nothing owed back, or a busy pool would never settle.
#[test]
fn a_program_on_the_pools_next_runner_holds_nothing_back() {
    let machine = AMachine::new();
    machine.store.owes("builds", "app");
    let (window, _) = a_window_with_a_draining_runner(&machine);
    machine
        .builds
        .program_still_runs(Some("1 program still runs"));

    assert_eq!(fetches_what_is_owed(&window), Vec::<String>::new());
    window.chats_kept.settled();
    assert!(machine.store.owed().values().all(BTreeSet::is_empty));
}

/// **A chat that leaves its record during a fetch owes what that fetch may have missed** (#5393):
/// the fetch had read the runner already, so it settles nothing and the next one does.
#[test]
fn a_chat_that_ends_during_a_fetch_is_still_owed_after_it() {
    let machine = AMachine::new();
    machine.store.keep(7, "builds", "app");
    machine.store.owes("builds", "app");
    let (window, _) = a_window_with_a_draining_runner(&machine);
    let kept = window.chats_kept.clone();

    let leaves_meanwhile: DrainingOf = Arc::new(move |_: &str| {
        kept.leave(7);
        Vec::new()
    });
    let (failed, _) = fetch_back_owed(
        &window.shared,
        &window.to_a_pool,
        &leaves_meanwhile,
        &window.on_pools,
        &window.chats_kept,
        "builds",
        &BTreeSet::from(["app".to_owned()]),
    );

    assert_eq!(failed, Vec::<String>::new());
    window.chats_kept.settled();
    assert!(!machine.store.owed().values().all(BTreeSet::is_empty));

    assert_eq!(fetches_what_is_owed(&window), Vec::<String>::new());
    window.chats_kept.settled();
    assert!(machine.store.owed().values().all(BTreeSet::is_empty));
}

/// A draining runner that can't be told about settles nothing.
#[test]
fn a_draining_runner_that_cant_be_told_of_keeps_what_is_owed() {
    let machine = AMachine::new();
    machine.store.owes("builds", "app");
    let (window, _) = a_window_with_a_draining_runner(&machine);
    let window = window.taking_back_from(Arc::new(|_: &str| -> Vec<Result<String, String>> {
        vec![Err("docker did not answer".to_owned())]
    }));

    assert_eq!(fetches_what_is_owed(&window), ["docker did not answer"]);
    window.chats_kept.settled();
    assert!(!machine.store.owed().values().all(BTreeSet::is_empty));
}

/// A runner's word that it holds no such repository is nothing to fetch, or a runner a workspace
/// never ran on could never go.
#[test]
fn a_runner_that_holds_no_such_repository_owes_nothing() {
    let machine = AMachine::new();
    machine.store.owes("builds", "app");
    let (window, old) = a_window_with_a_draining_runner(&machine);
    old.fetch_fails_with(Some(purlis_core::codelink::NO_REPOSITORY_THERE));

    assert_eq!(fetches_what_is_owed(&window), Vec::<String>::new());
    window.chats_kept.settled();
    assert!(machine.store.owed().values().all(BTreeSet::is_empty));
}

/// A host whose link is on the draining runner already asks it: a second link under its name would
/// be refused, and what is owed never settled.
#[test]
fn a_draining_runner_a_host_reaches_already_gets_no_second_link() {
    let machine = AMachine::new();
    machine.store.owes("builds", "app");
    let (window, old) = a_window_with_a_draining_runner(&machine);
    machine.builds.reaches("old");

    assert_eq!(fetches_what_is_owed(&window), Vec::<String>::new());

    assert!(old.fetched().is_empty());
    assert!(!machine.builds.fetched().is_empty());
}

/// A runner whose work did not come keeps its host, and is said to have failed: what ends it holds
/// on to the claim.
#[test]
fn a_fresh_runner_whose_work_did_not_come_is_told_so_and_stays() {
    let (world, fresh) = a_world_with_a_fresh_runner();
    fresh.fetch_fails("the link went");
    assert_eq!(
        told_of_its_end(&world.sessions, false),
        vec!["the link went".to_owned()]
    );
    assert_eq!(fresh.let_go(), 0);
    assert!(lock(&world.sessions.shared.pools).contains_key(FRESH));
}

/// A chat with a runner of its own stays on it whichever pool, if any, its workspace runs on now.
#[test]
fn a_chat_with_a_runner_of_its_own_starts_there_though_its_workspace_moved() {
    let (world, fresh) = a_world_with_a_fresh_runner();
    let named = Named {
        runner: Some(FRESH.to_owned()),
        ..named_in("runs-here-now")
    };
    let composed = world
        .sessions
        .open_named(
            None,
            &named,
            purlis_core::sandbox::plan::Hearing::default(),
            &|_| {},
        )
        .expect("it starts");
    assert!(fresh.running().contains(&composed.number));
}

#[test]
fn a_pool_is_never_asked_for_a_chat_of_a_workspace_that_does_not_run_on_it() {
    let world = a_world();
    // The runner says it runs 7 and 8; neither worked in a workspace that runs on it.
    world.builds.leaves_running(7, None);
    world.builds.leaves_running(8, None);
    assert!(!world.sessions.left_running_in(7, Some("fleet")));
    assert!(!world.sessions.left_running_in(8, None));
    assert!(!world.sessions.left_running(7));
    assert!(world.made.lock().unwrap().is_empty(), "no runner was asked");
    world.sessions.input(7, b"x").unwrap_or_default();
    assert!(
        world.builds.typed(7).is_empty(),
        "7 is not routed to the pool"
    );
}

#[test]
fn the_kill_switch_and_every_end_reach_every_host() {
    let mut world = a_world();
    let switch = crate::killswitch::KillSwitch::unthrown();
    world.sessions.stopped_by(Arc::clone(&switch));
    let ended: Arc<Mutex<Vec<u32>>> = Arc::default();
    world.sessions.when_one_ends({
        let ended = Arc::clone(&ended);
        Arc::new(move |id, _| ended.lock().unwrap().push(id))
    });
    let there = world
        .sessions
        .open_named(None, &named_in("app"), Default::default(), &|_| {})
        .unwrap()
        .number;
    let here = world
        .sessions
        .open(None, &Opening::default(), &|_| {})
        .unwrap();
    assert_eq!(world.sessions.stop_every_program(), 2);
    world.builds.program_ends(there, Exit::Code(0));
    world.here.program_ends(here, Exit::Code(0));
    assert_eq!(*ended.lock().unwrap(), vec![there, here]);
}

#[test]
fn a_runner_chats_pool_is_known_before_it_starts_and_forgotten_where_its_start_fails() {
    let world = a_world();
    let routes = routes_of(&world.sessions.shared);
    let seen: Mutex<Vec<Option<String>>> = Mutex::default();
    let number = world
        .sessions
        .open_named(None, &named_in("app"), Default::default(), &|announced| {
            seen.lock().unwrap().push(routes(announced));
        })
        .unwrap()
        .number;
    assert_eq!(*seen.lock().unwrap(), vec![Some("builds".to_owned())]);
    assert_eq!(routes(number).as_deref(), Some("builds"));

    world.builds.refuses(Some("the runner is full"));
    let refused = world
        .sessions
        .open_named(None, &named_in("app"), Default::default(), &|_| {})
        .map(|composed| composed.number)
        .expect_err("refused");
    assert!(refused.contains("full"), "{refused}");
    assert_eq!(
        lock(&world.sessions.shared.chats).len(),
        1,
        "a start that failed runs nowhere"
    );
}

#[test]
fn runner_chats_that_end_together_fetch_their_branches_once_at_a_time() {
    let world = a_world();
    world.sessions.when_one_ends(Arc::new(|_, _| {}));
    let numbers: Vec<u32> = (0..4)
        .map(|_| {
            world
                .sessions
                .open_named(None, &named_in("app"), Default::default(), &|_| {})
                .unwrap()
                .number
        })
        .collect();
    for number in &numbers {
        world.builds.program_ends(*number, Exit::Code(0));
    }
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while world.builds.fetched().is_empty() || !lock(&world.sessions.shared.ending).is_empty() {
        assert!(std::time::Instant::now() < deadline, "never fetched");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    std::thread::sleep(std::time::Duration::from_millis(200));
    let fetched = world.builds.fetched();
    assert!(
        (1..=2).contains(&fetched.len()),
        "four ends fetched {} times",
        fetched.len()
    );
    assert!(
        fetched
            .iter()
            .all(|one| *one == ("app".to_owned(), "builds".to_owned()))
    );
    assert_eq!(world.builds.most_fetching_at_once(), 1);
}

/// A runner task's commits come home while its chat is open (#9796), and what asks during a
/// fetch shares the one that follows it.
#[test]
fn commits_of_a_chat_still_running_are_fetched_once_at_a_time_and_once_more() {
    let mut world = a_world();
    world.sessions.commits_every = Duration::ZERO;
    let number = world
        .sessions
        .open_named(None, &named_in("app"), Default::default(), &|_| {})
        .unwrap()
        .number;
    let settled = || {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !lock(&world.sessions.shared.ending).is_empty() {
            assert!(std::time::Instant::now() < deadline, "never fetched");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        // The one that left the list holds this until it is done.
        let _one_at_a_time = lock(&world.sessions.shared.fetching);
    };

    // Asked for while a fetch runs: one more follows it, however many ask.
    let committed = std::time::Instant::now();
    let a_fetch_runs = lock(&world.sessions.shared.fetching);
    for _ in 0..500 {
        world.sessions.bring_home_soon(number, "app");
    }
    // Its program's end, in the same moment, waits with them.
    world
        .sessions
        .fetches()
        .soon(&world.sessions.shared, "builds", None);
    assert_eq!(lock(&world.sessions.shared.ending).len(), 1);
    assert!(world.builds.fetched().is_empty(), "nothing waited on it");
    assert!(!world.sessions.fetched_since(number, "app", committed));
    drop(a_fetch_runs);
    settled();
    let app = ("app".to_owned(), "builds".to_owned());
    assert_eq!(world.builds.fetched(), vec![app.clone()]);
    assert!(world.sessions.fetched_since(number, "app", committed));
    let later = std::time::Instant::now();
    assert!(
        !world.sessions.fetched_since(number, "app", later),
        "a fetch begun before a commit did not bring it"
    );

    // One that fails brought nothing anyone may count on.
    world.builds.fetch_fails_with(Some("the link went"));
    world.sessions.bring_home_soon(number, "app");
    settled();
    assert!(!world.sessions.fetched_since(number, "app", later));
    world.builds.fetch_fails_with(None);

    // A commit made after it is fetched for too, with the program still running.
    world.sessions.bring_home_soon(number, "app");
    settled();
    assert_eq!(world.builds.fetched(), vec![app.clone(), app.clone(), app]);
    assert!(world.sessions.fetched_since(number, "app", later));
    assert_eq!(world.builds.most_fetching_at_once(), 1);
}

/// **Commits are fetched for at most once in each gap, and the last is never lost** (#9796): what
/// is committed inside the gap is fetched once it is over, all of it together.
#[test]
fn commits_made_close_together_are_fetched_for_once_the_gap_is_over() {
    let mut world = a_world();
    world.sessions.commits_every = Duration::from_millis(400);
    let number = world
        .sessions
        .open_named(None, &named_in("app"), Default::default(), &|_| {})
        .unwrap()
        .number;
    let fetches = |many: usize| {
        let deadline = Instant::now() + Duration::from_secs(10);
        while world.builds.fetched().len() < many {
            assert!(Instant::now() < deadline, "fetch {many} never came");
            std::thread::sleep(Duration::from_millis(5));
        }
        let _one_at_a_time = lock(&world.sessions.shared.fetching);
    };
    let began = Instant::now();
    world.sessions.bring_home_soon(number, "app");
    fetches(1);

    for _ in 0..20 {
        world.sessions.bring_home_soon(number, "app");
    }
    let last = Instant::now();
    world.sessions.bring_home_soon(number, "app");
    fetches(2);

    assert!(began.elapsed() >= Duration::from_millis(400), "too soon");
    assert!(world.sessions.fetched_since(number, "app", last));
    assert_eq!(world.builds.fetched().len(), 2, "one for all of them");
}

/// A chat's end does not wait for the gap its commits wait for.
#[test]
fn a_chats_end_is_fetched_for_at_once_inside_the_gap() {
    let mut world = a_world();
    world.sessions.commits_every = Duration::from_secs(3600);
    let number = world
        .sessions
        .open_named(None, &named_in("app"), Default::default(), &|_| {})
        .unwrap()
        .number;
    lock(&world.sessions.shared.began).insert("builds".to_owned(), Instant::now());
    world.sessions.bring_home_soon(number, "app");
    assert!(world.builds.fetched().is_empty());

    world
        .sessions
        .fetches()
        .soon(&world.sessions.shared, "builds", None);

    let deadline = Instant::now() + Duration::from_secs(10);
    while world.builds.fetched().is_empty() {
        assert!(Instant::now() < deadline, "it waited for the gap");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// **A fetch is clean with the chat that asked for it still open on a draining runner** (#9796):
/// its commits are here, though more may come, so what its pool owes is not settled (#5393).
#[test]
fn a_fetch_from_a_draining_runner_is_clean_while_its_chat_runs_and_settles_nothing() {
    let machine = AMachine::new();
    let (window, old) = a_window_with_a_draining_runner(&machine);
    old.program_still_runs(Some("its chat still runs"));
    lock(&window.shared.chats).insert(7, "builds".to_owned());
    let committed = Instant::now();

    let said = fetches_what_is_owed(&window);

    assert!(!said.is_empty(), "more may come, which is said");
    assert!(window.fetched_since(7, "app", committed));
    let (back, _) = fetch_back_pool(
        &window.shared,
        &window.to_a_pool,
        &window.draining_of,
        "builds",
        "app",
        false,
    );
    assert!(back.failed.is_empty() && !back.settles(), "{back:?}");
}

#[test]
fn a_chat_on_this_machine_has_nothing_to_bring_home() {
    let world = a_world();
    world.sessions.bring_home_soon(41, "app");
    assert!(lock(&world.sessions.shared.ending).is_empty());
    assert!(world.builds.fetched().is_empty());
}

#[test]
fn a_chat_on_a_pool_is_named_by_its_pool_and_one_here_by_none() {
    let world = a_world();
    let there = world
        .sessions
        .open_named(None, &named_in("app"), Default::default(), &|_| {})
        .unwrap()
        .number;
    let here = world
        .sessions
        .open(None, &Opening::default(), &|_| {})
        .unwrap();
    // What the window holds a chat's writes to the project for the person by (#2046).
    assert_eq!(world.sessions.pool_of(there).as_deref(), Some("builds"));
    assert_eq!(world.sessions.pool_of(here), None);
    world.sessions.close(there).unwrap();
    assert_eq!(world.sessions.pool_of(there), None);
}

/// **Who a chat is reaches the host it runs in** (#8926): a pool's runner for one on a pool,
/// which answers who is open there, and this machine's host for one here.
#[test]
fn who_a_chat_is_is_told_to_the_host_it_runs_in() {
    let world = a_world();
    let there = world
        .sessions
        .open_named(None, &named_in("app"), Default::default(), &|_| {})
        .unwrap()
        .number;
    let here = world
        .sessions
        .open(None, &Opening::default(), &|_| {})
        .unwrap();

    world.sessions.known_as(there, "01J9ONAPOOL000000000000000");
    world.sessions.known_as(here, "01J9HERE000000000000000000");

    assert_eq!(
        world.builds.known(),
        [format!("known {there} as 01J9ONAPOOL000000000000000")]
    );
    assert_eq!(
        world.here.known(),
        [format!("known {here} as 01J9HERE000000000000000000")]
    );
}

/// #2025: the browsers this machine's host kept from before this window reach the put back
/// through the routing, which every app's project is held through: none was taken back before.
#[test]
fn the_browsers_left_on_this_machines_host_reach_the_put_back_through_the_routing() {
    let world = a_world();
    world
        .here
        .leaves_a_browser(purlis_session_protocol::session::HeldProgram {
            program: "01J9BRWSR000000000000000000".into(),
            kind: purlis_session_protocol::session::ProgramKind::Browser,
            number: 0,
            process: Some(4343),
            run: None,
            exit: None,
            confined: None,
            plan: None,
            sandbox: None,
            cols: 1280,
            rows: 800,
            driver: None,
            note: None,
            logins: Vec::new(),
            prompt_key: None,
            armed_skills: None,
            skills_not_there: None,
            pools_held: None,
            start_policy: None,
        });

    let left = world.sessions.browsers_left();

    assert_eq!(left.len(), 1);
    assert_eq!(left[0].browser.program, "01J9BRWSR000000000000000000");
    assert_eq!(left[0].pool, None, "this machine's own");
    assert!(world.sessions.browsers_left().is_empty(), "each once");
}

/// #3380, #4434: a browser left on a pool's runner reaches the put back too, named by its pool,
/// so it is taken back or ended there: none runs on with no row or tab.
#[test]
fn the_browsers_left_on_a_pools_runner_reach_the_put_back_named_by_their_pool() {
    let world = a_world();
    world
        .sessions
        .open_named(None, &named_in("app"), Default::default(), &|_| {})
        .unwrap();
    world
        .builds
        .leaves_a_browser(a_left_browser("01J9BRWSR000000000000000001"));
    world
        .here
        .leaves_a_browser(a_left_browser("01J9BRWSR000000000000000002"));

    let mut left: Vec<(Option<String>, String)> = world
        .sessions
        .browsers_left()
        .into_iter()
        .map(|left| (left.pool, left.browser.program))
        .collect();
    left.sort();

    assert_eq!(
        left,
        [
            (None, "01J9BRWSR000000000000000002".to_owned()),
            (
                Some("builds".to_owned()),
                "01J9BRWSR000000000000000001".to_owned()
            ),
        ]
    );
}

fn a_left_browser(program: &str) -> purlis_session_protocol::session::HeldProgram {
    purlis_session_protocol::session::HeldProgram {
        program: program.into(),
        kind: purlis_session_protocol::session::ProgramKind::Browser,
        number: 0,
        process: Some(4343),
        run: None,
        exit: None,
        confined: None,
        plan: None,
        sandbox: None,
        cols: 1280,
        rows: 800,
        driver: None,
        note: None,
        logins: Vec::new(),
        prompt_key: None,
        armed_skills: None,
        skills_not_there: None,
        pools_held: None,
        start_policy: None,
    }
}

/// Every method of the window's chats' host that has a default is one the routing says, so no
/// answer of this machine's host is lost to the default on the way (#2025: `browsers_left` was).
#[test]
fn the_routing_says_every_method_of_a_chats_host() {
    let trait_source = include_str!("../host.rs");
    let routed_source = include_str!("../routedsessions.rs");
    let methods = |source: &str, opening: &str| -> Vec<String> {
        let at = source.find(opening).expect("the block");
        let block = &source[at..];
        let end = block.find("\n}\n").expect("its end");
        // A `#[cfg(test)]` method (`notes_have_settled`, #7431) is a test's wait on the host
        // it is given, never an answer the routing could lose: production does not have it.
        let lines: Vec<&str> = block[..end].lines().collect();
        lines
            .iter()
            .enumerate()
            .filter(|(at, _)| *at == 0 || lines[*at - 1].trim() != "#[cfg(test)]")
            .filter_map(|(_, line)| line.strip_prefix("    fn "))
            .filter_map(|rest| rest.split(['(', '<']).next())
            .map(str::to_owned)
            .collect()
    };
    let every = methods(trait_source, "pub trait SessionHost");
    let said = methods(routed_source, "impl SessionHost for RoutedSessions");
    // `fetch_back` and `fetch_back_left` are the routing's own, through its saver
    // (`FetchingBack`), and what a fresh runner's end asks, and a fetch asks of each host, is that
    // host's own. `link_down` and `link_now` (#7134) are each host's own too: the routing answers
    // for them by pool, as `runners_down` and `link_pool_now`.
    // `stayed_on` (#8506) is what the routing asks each host it left on a draining runner, as it
    // names that host's browsers, and `let_go_of_its_link` (#8507) what it asks of a host it
    // made to ask a pool no workspace runs on now. `when_a_program_ends` (#8680) is what it asks
    // of a host it holds for a browser left running for want of a driver.
    let its_own = [
        "link_down",
        "link_now",
        "fetch_back",
        "fetch_back_left",
        "fetch_back_whole",
        "not_home_of_runner",
        "programs_have_ended",
        "reaches_runner",
        "let_go_of_runner",
        "stayed_on",
        "let_go_of_its_link",
        "when_a_program_ends",
        // What a resume asks of each runner of the pool (#9798): the routing is asked to ready one.
        "conversation_there",
        "keeps_conversation",
        "uncommitted_there",
        // What a fetch that settled asks of each host it asked (#10328).
        "let_fetched_folders_go",
    ];
    let unsaid: Vec<&String> = every
        .iter()
        .filter(|one| !said.contains(one) && !its_own.contains(&one.as_str()))
        .collect();
    assert!(unsaid.is_empty(), "the routing does not say {unsaid:?}");
}

#[test]
fn a_move_is_asked_of_the_pool_it_goes_to_or_comes_from_and_never_of_this_machine() {
    let world = a_world();
    let chat = crate::host::Moving {
        workspace: "fleet".into(),
        profile: "claude".into(),
        conversation: "0d6f3c1e".into(),
    };
    world.sessions.move_ahead("builds", "fleet").unwrap();
    world
        .sessions
        .move_in("builds", std::slice::from_ref(&chat))
        .unwrap();
    world
        .sessions
        .move_out("builds", std::slice::from_ref(&chat))
        .unwrap();
    assert_eq!(
        world.builds.moved(),
        vec![
            ("ahead", "builds".to_owned(), "fleet".to_owned()),
            ("in", "builds".to_owned(), "fleet".to_owned()),
            ("out", "builds".to_owned(), "fleet".to_owned()),
        ]
    );
    assert!(world.here.moved().is_empty());
    assert!(
        world
            .sessions
            .move_in("gone", std::slice::from_ref(&chat))
            .is_err(),
        "a pool this machine does not keep moves nothing"
    );
}

/// **A chat whose start chose a pool is looked for there after a restart** (#4536), where no
/// record of it was kept: its own choice, never its workspace's this machine.
#[test]
fn a_chat_its_start_put_on_a_pool_is_taken_back_from_that_pool() {
    use purlis_core::machine::StartChoice;
    let world = a_world();
    world.builds.leaves_running(7, None);
    assert!(!world.sessions.left_running_in(7, Some("fleet")));
    assert!(world.sessions.left_running_as_started(
        7,
        Some("fleet"),
        Some(&StartChoice::Pool("builds".to_owned())),
    ));
    assert_eq!(world.sessions.reattach(7, &|_| {}).unwrap(), 7);
    assert_eq!(world.builds.reattached(), vec![7]);
}

/// **A chat's end asks only about what can come back** (#4591): `docs` follows the pool too, by
/// the settings a put-back closes by, and never ran a chat there, so its end asks nothing of it.
#[test]
fn a_chats_end_asks_nothing_about_a_workspace_that_never_ran_on_its_pool() {
    let machine = AMachine::new();
    machine
        .setting
        .lock()
        .unwrap()
        .insert("docs".to_owned(), "builds".to_owned());
    let window = machine.window().fetching_from(Arc::new(|| {
        BTreeMap::from([("builds".to_owned(), vec!["app".to_owned()])])
    }));
    window.when_one_ends(Arc::new(|_, _| {}));
    let number = window
        .open_named(None, &named_in("app"), Default::default(), &|_| {})
        .unwrap()
        .number;
    machine.builds.program_ends(number, Exit::Code(0));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while machine.builds.fetched().is_empty() || !lock(&window.shared.ending).is_empty() {
        assert!(std::time::Instant::now() < deadline, "never fetched");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let _one_at_a_time = lock(&window.shared.fetching);
    assert_eq!(
        machine.builds.fetched(),
        vec![("app".to_owned(), "builds".to_owned())]
    );
    assert!(window.routed_pools().contains("builds"));
}

/// **A finished task a restart found on a pool the settings no longer route is read there, then
/// closed there, and its record goes** (#6504's review): finding it keeps it as that pool's, so
/// the settling of records skips it, and the sweep closes only what routed pools hold.
#[test]
fn a_finished_task_found_on_a_pool_no_longer_routed_is_read_and_closed_there_and_its_record_goes() {
    let machine = AMachine::new();
    let number = machine.a_chat_left_on_builds();
    machine.builds.shows(number, "check prod: all green\r\n");
    machine.moves_app_to(None);
    let back = machine.window();
    assert!(
        back.left_running_in(number, Some("app")),
        "precondition: found on builds"
    );

    let screen = crate::skillgrade::screen_left_of(&back, number);
    back.close_left(&[number]);
    back.close_what_was_not_reattached();

    assert_eq!(screen.as_deref(), Some("check prod: all green\r\n"));
    assert_eq!(
        machine.builds.terminal(),
        [
            format!("watched left {number}"),
            format!("unwatched left {number} 1")
        ],
        "read through a view on the pool that holds it"
    );
    assert_eq!(machine.builds.closed_left(), [number], "closed there");
    assert!(machine.here.closed_left().is_empty());
    assert!(machine.kept().is_empty(), "and its record is out");
}

/// A finished task left on this machine is read and closed here (#6504).
#[test]
fn a_finished_task_left_on_this_machine_is_read_and_closed_here() {
    let world = a_world();
    world.here.leaves_running(7, None);
    world.here.shows(7, "done\r\n");
    assert!(world.sessions.left_running_in(7, Some("app")));

    let screen = crate::skillgrade::screen_left_of(&world.sessions, 7);
    world.sessions.close_left(&[7]);

    assert_eq!(screen.as_deref(), Some("done\r\n"));
    assert_eq!(
        world.here.terminal(),
        ["watched left 7", "unwatched left 7 1"]
    );
    assert_eq!(world.here.closed_left(), [7]);
    assert!(world.builds.terminal().is_empty());
}

/// A window with `app`'s chats on `builds`, each host of `builds` a new one, kept in the order it
/// was made: what drains one runner after another.
fn a_window_making_a_host_each_time(
    machine: &AMachine,
) -> (RoutedSessions, Arc<Mutex<Vec<Pretend>>>) {
    let made: Arc<Mutex<Vec<Pretend>>> = Arc::default();
    let to_a_pool: ToAPool = {
        let made = Arc::clone(&made);
        Arc::new(move |pool| match pool {
            "builds" => {
                let host = Pretend::default();
                host.on_a_runner();
                made.lock().unwrap().push(host.clone());
                Ok(Box::new(host) as Box<dyn SessionHost>)
            }
            other => Err(format!("pool {other} is not kept")),
        })
    };
    let setting = Arc::clone(&machine.setting);
    let runs_on: RunsOn = Arc::new(move |workspace, _start| {
        Ok(workspace.and_then(|workspace| setting.lock().unwrap().get(workspace).cloned()))
    });
    let store: Arc<dyn KeptPlaces> = machine.store.clone();
    let window = RoutedSessions::new(
        Path::new("/planes/a"),
        Box::new(machine.here.clone()),
        runs_on,
        on_pools(),
        to_a_pool,
    )
    .keeping_chats(ChatsKept::in_places(store));
    window.when_one_ends(Arc::new(|_, _| {}));
    (window, made)
}

fn a_chat_of_app(window: &RoutedSessions) -> u32 {
    window
        .open_named(None, &named_in("app"), Default::default(), &|_| {})
        .expect("it starts on the pool")
        .number
}

/// The host `made[index]`, as the window made it.
fn made_host(made: &Arc<Mutex<Vec<Pretend>>>, index: usize) -> Pretend {
    made.lock().unwrap()[index].clone()
}

/// The first host's runner drains while `stayed` run there, a chat starts on the pool's runner
/// now, then the drain is over and a fetch lets go of the first host (#8472).
fn a_fetch_lets_go_of_the_first_host(
    window: &RoutedSessions,
    made: &Arc<Mutex<Vec<Pretend>>>,
) -> u32 {
    made_host(made, 0).drains();
    let moved_on = a_chat_of_app(window);
    assert_eq!(
        made.lock().unwrap().len(),
        2,
        "a host for the pool's runner now"
    );
    made_host(made, 0).its_runner_is_gone();
    let _ = fetch_back_pool(
        &window.shared,
        &window.to_a_pool,
        &window.draining_of,
        "builds",
        "app",
        false,
    );
    moved_on
}

/// **A chat whose host a fetch let go of is still read through that host after the pool's next
/// runner drains too** (#8472): the next drain's start does not put it on the host it never ran
/// on, so it still says it ended with its runner, and its close reaches the host that has it.
#[test]
fn a_chat_on_a_host_a_fetch_let_go_of_is_read_there_through_a_second_drain() {
    let machine = AMachine::new();
    let (window, made) = a_window_making_a_host_each_time(&machine);
    let stayed = a_chat_of_app(&window);
    a_fetch_lets_go_of_the_first_host(&window, &made);
    made_host(&made, 0).program_ends_with_its_runner(stayed);
    assert!(window.lost_with_its_runner(stayed));

    made_host(&made, 1).drains();
    a_chat_of_app(&window);
    assert_eq!(made.lock().unwrap().len(), 3, "a host for the runner after");

    assert!(
        window.lost_with_its_host(stayed) && window.lost_with_its_runner(stayed),
        "read through the host it ran on"
    );
    assert_eq!(window.close(stayed), Ok(()), "closed where it ran");
    assert!(lock(&window.shared.chats).get(&stayed).is_none());
    assert!(lock(&window.shared.stayed).get(&stayed).is_none());
}

/// **A host a fetch let go of is kept only while a chat of it is** (#8472): a close lets go of it
/// for one, and a number that lands on this machine for the last.
#[test]
fn a_host_a_fetch_let_go_of_goes_with_the_last_of_its_chats() {
    let machine = AMachine::new();
    let (window, made) = a_window_making_a_host_each_time(&machine);
    let (closed, landed) = (a_chat_of_app(&window), a_chat_of_app(&window));
    a_fetch_lets_go_of_the_first_host(&window, &made);
    made_host(&made, 0).program_ends_with_its_runner(closed);
    made_host(&made, 0).program_ends_with_its_runner(landed);
    let kept = Arc::downgrade(&host_of(&window.shared, closed).expect("it is kept"));

    assert_eq!(window.close(closed), Ok(()));
    assert!(kept.upgrade().is_some(), "a chat of it is still open");
    window.landed_here(landed);
    assert!(kept.upgrade().is_none(), "let go of with its last chat");
    assert!(!window.lost_with_its_runner(landed));
}

/// **A chat lost with its runner leaves its record at once** (#8472): no runner is left to ask
/// for it, as for one whose runner went after it ended.
#[test]
fn a_chat_lost_with_its_runner_leaves_its_record_at_once() {
    let machine = AMachine::new();
    let window = machine.window();
    window.when_one_ends(Arc::new(|_, _| {}));
    let number = a_chat_of_app(&window);
    machine.builds.program_ends_with_its_runner(number);
    window.chats_kept.settled();
    assert!(machine.kept().is_empty());
}

/// **A host that cannot say who is open is told at once, with its cause** (review of #8545):
/// this machine's host's link is lost while a pool's never answers. Waiting for the pool would
/// read only that nobody answered in time.
#[test]
fn a_host_that_cannot_say_who_is_open_is_told_at_once_with_its_cause() {
    let (told, heard) = std::sync::mpsc::channel();
    let one = joined(2, Box::new(move |answer| told.send(answer).expect("heard")));
    let _the_pool_never_says = one();
    one()(Err(HostUnknown::LinkLost));
    assert_eq!(heard.try_recv(), Ok(Err(HostUnknown::LinkLost)));
}

/// Every host's chats, once each has said.
#[test]
fn who_is_open_in_every_host_is_told_once_each_has_said() {
    let (told, heard) = std::sync::mpsc::channel();
    let one = joined(2, Box::new(move |answer| told.send(answer).expect("heard")));
    let (here, pool) = (one(), one());
    here(Ok(OpenChats::nobody()));
    assert!(heard.try_recv().is_err(), "the pool has not said yet");
    pool(Ok(OpenChats::nobody()));
    assert_eq!(heard.try_recv(), Ok(Ok(OpenChats::nobody())));
}

/// The end of a put back that took no browser back (#8533), once its let-go has run.
fn a_put_back_that_took_nothing_back(window: &RoutedSessions) {
    window.close_what_was_not_reattached();
    window.browsers_put_back(&[]);
    window.let_go_has_run();
}

/// **The host the put back made to settle a chat kept on a pool no workspace runs on now is let
/// go of** (#8533, #4590): nothing of the window's runs there once the chat is closed.
#[test]
fn a_host_the_put_back_made_to_settle_a_moved_off_pools_chat_is_let_go_of() {
    let machine = AMachine::new();
    let kept = machine.a_chat_left_on_builds();
    machine.moves_app_to(None);
    let window = machine.window();

    a_put_back_that_took_nothing_back(&window);

    assert!(!machine.kept().contains(&kept), "the chat is settled");
    assert_eq!(machine.builds.links_let_go(), 1);
}

/// **A host of a pool no workspace runs on now that the put back did not make to settle a chat
/// is left alone** (#8533): a move or a start made it, and what it does is its own.
#[test]
fn a_host_of_a_moved_off_pool_the_put_back_did_not_make_is_left_alone() {
    let machine = AMachine::new();
    machine.moves_app_to(None);
    let window = machine.window();
    window
        .move_in("builds", &[])
        .expect("a move is asked of the pool");

    a_put_back_that_took_nothing_back(&window);

    assert_eq!(machine.builds.links_let_go(), 0);
}

/// **A chat's fresh runner is never let go of by the put back** (#8533, #4569): no workspace runs
/// on it, and no chat may be held there now, but its own end lets it go, once its work came back.
#[test]
fn a_chats_fresh_runner_is_left_alone_by_the_put_back() {
    let (world, fresh) = a_world_with_a_fresh_runner();
    assert!(
        !world.sessions.left_running_on(7, FRESH),
        "asked, it has no chat there"
    );
    assert!(lock(&world.sessions.shared.pools).contains_key(FRESH));

    a_put_back_that_took_nothing_back(&world.sessions);

    assert_eq!(fresh.links_let_go(), 0);
}

/// **The end of a put back never waits on a fetch** (#8533): its let-go waits for the fetch on a
/// thread of its own, and runs once the fetch is over. Opening the project goes on meanwhile.
#[test]
fn the_end_of_a_put_back_never_waits_on_a_fetch() {
    let machine = AMachine::new();
    machine.a_chat_left_on_builds();
    machine.moves_app_to(None);
    let window = Arc::new(machine.window());
    let fetch = lock(&window.shared.fetching);

    let (ended, put_back_ended) = std::sync::mpsc::channel();
    std::thread::spawn({
        let window = Arc::clone(&window);
        move || {
            window.close_what_was_not_reattached();
            window.browsers_put_back(&[]);
            ended.send(()).expect("the test waits");
        }
    });
    put_back_ended
        .recv_timeout(std::time::Duration::from_secs(10))
        .expect("the put back ends while the fetch runs");
    assert_eq!(machine.builds.links_let_go(), 0, "not while the fetch runs");

    drop(fetch);
    window.let_go_has_run();
    assert_eq!(machine.builds.links_let_go(), 1);
}

/// **The one move a closed task's branch is owed is spent by a fetch that asked every runner**
/// (#9608), and by no other: a runner that did not answer may hold the commits.
#[cfg(unix)]
#[test]
fn an_owed_move_is_spent_only_by_a_fetch_that_every_runner_answered() {
    let machine = AMachine::new();
    let plane = tempfile::tempdir().expect("a directory");
    let clone = plane.path().join("workspaces/app/web");
    std::fs::create_dir_all(&clone).unwrap();
    let git = |args: &[&str]| {
        let done = purlis_core::forklock::output(
            std::process::Command::new("git")
                .current_dir(&clone)
                .args(["-c", "user.name=T", "-c", "user.email=t@example.invalid"])
                .args(["-c", "commit.gpgsign=false"])
                .args(args),
        )
        .unwrap();
        assert!(done.status.success(), "git {args:?}");
        String::from_utf8(done.stdout).unwrap().trim().to_owned()
    };
    git(&["init", "-q", "-b", "main"]);
    git(&["commit", "-q", "--allow-empty", "-m", "one"]);
    git(&[
        "update-ref",
        "refs/purlis/ran-at-runner/builds/task",
        "HEAD",
    ]);
    let marks = || git(&["for-each-ref", "--format=%(refname)", "refs/purlis"]);
    let window = machine.window_at(plane.path());

    machine.builds.fetch_fails_with(Some("the link went"));
    assert!(!window.fetches_back_from("builds", "app").is_empty());
    assert_eq!(marks(), "refs/purlis/ran-at-runner/builds/task");
    // Nor is a folder there asked for (#10328): what it holds may not all be here.
    assert_eq!(machine.builds.folders_asked(), []);

    machine.builds.fetch_fails_with(None);
    assert!(window.fetches_back_from("builds", "app").is_empty());
    assert_eq!(marks(), "");
    assert_eq!(
        machine.builds.folders_asked(),
        [("app".to_owned(), "builds".to_owned())]
    );
}

/// **A runner that takes its time over a folder holds up neither what a task reports nor another
/// pool's fetch** (#10328): what was fetched is noted first, and the folders are asked for after.
#[test]
fn a_fetch_is_noted_before_any_folder_is_asked_for() {
    let machine = AMachine::new();
    let (window, _) = a_window_with_a_draining_runner(&machine);
    lock(&window.shared.chats).insert(7, "builds".to_owned());
    let committed = Instant::now();

    let (failed, folders) = fetch_back_owed(
        &window.shared,
        &window.to_a_pool,
        &window.draining_of,
        &window.on_pools,
        &window.chats_kept,
        "builds",
        &BTreeSet::from(["app".to_owned()]),
    );

    assert_eq!(failed, Vec::<String>::new());
    assert!(window.fetched_since(7, "app", committed));
    assert_eq!(machine.builds.folders_asked(), []);
    folders.iter().for_each(MayGo::ask);
    assert_eq!(
        machine.builds.folders_asked(),
        [("app".to_owned(), "builds".to_owned())]
    );
}

/// **A chat's own runner is asked for no folder** (#10328): it goes whole once its work is home,
/// and a chat started again on it is sent no branch (#4569), so it needs the folder it left.
#[test]
fn a_chats_own_runner_is_asked_for_no_folder() {
    let (world, fresh) = a_world_with_a_fresh_runner();

    assert_eq!(world.sessions.fetches_back_from(FRESH, "app"), [""; 0]);

    assert_eq!(fresh.fetched(), [("app".to_owned(), FRESH.to_owned())]);
    assert_eq!(fresh.folders_asked(), []);

    // The pool's own runner is asked, by the same fetch.
    assert_eq!(world.sessions.fetches_back_from("builds", "app"), [""; 0]);
    assert_eq!(
        world.builds.folders_asked(),
        [("app".to_owned(), "builds".to_owned())]
    );
}

/// A chat of `app` about to start again on `builds`, having last run as chat 7 (#9798).
fn a_resuming_chat() -> crate::runnerresume::Resuming {
    crate::runnerresume::Resuming {
        number: 7,
        looked_for: Some(crate::host::Moving {
            workspace: "app".into(),
            profile: "claude".into(),
            conversation: "0d6f3c1e".into(),
        }),
        can_be_carried: true,
        folder: None,
    }
}

/// **A chat whose conversation is on its pool's runner now starts there with nothing carried**
/// (#9798), though an older runner still drains with a copy of it.
#[test]
fn a_chat_resumes_on_the_runner_that_has_its_conversation() {
    let machine = AMachine::new();
    let (window, old) = a_window_with_a_draining_runner(&machine);
    machine.builds.keeps("as it was, and on");
    old.keeps("as it was");

    window
        .ready_to_resume("builds", &a_resuming_chat())
        .unwrap();

    assert_eq!(
        machine.builds.kept_conversation().as_deref(),
        Some("as it was, and on")
    );
    assert!(old.fetched().is_empty());
}

/// **A conversation still on a runner the pool is moving off is carried to its runner now**
/// (#9798), since the older one starts no chat: its commits first, then the conversation.
#[test]
fn a_chat_whose_conversation_is_on_a_draining_runner_is_carried_to_the_pools_runner_now() {
    let machine = AMachine::new();
    let (window, old) = a_window_with_a_draining_runner(&machine);
    old.keeps("the conversation");

    window
        .ready_to_resume("builds", &a_resuming_chat())
        .unwrap();

    assert_eq!(
        machine.builds.kept_conversation().as_deref(),
        Some("the conversation")
    );
    assert_eq!(
        old.fetched(),
        vec![("app".to_owned(), "builds".to_owned())],
        "its commits came home"
    );
    assert_eq!(
        old.kept_conversation().as_deref(),
        Some("the conversation"),
        "the older runner keeps its own"
    );
}

/// **What would lose work or start a chat twice refuses, names the pool and carries nothing**
/// (#9798).
#[test]
fn a_conversation_on_a_draining_runner_is_not_carried_where_work_could_be_lost() {
    use crate::runnerresume::Uncommitted;
    type Given = fn(&Pretend);
    let cases: [(Given, &str); 4] = [
        (|old| old.leaves_running(7, None), "it still runs on pool"),
        (
            |old| old.says_uncommitted(Uncommitted::In("workspaces/app/api".into())),
            "workspaces/app/api on pool builds's older runner has changes",
        ),
        (
            |old| old.says_uncommitted(Uncommitted::NotSaid("it is busy".into())),
            "could not say",
        ),
        (
            |old| old.fetch_fails("the link is down"),
            "its commits did not come back",
        ),
    ];
    for (given, said) in cases {
        let machine = AMachine::new();
        let (window, old) = a_window_with_a_draining_runner(&machine);
        old.keeps("the conversation");
        given(&old);

        let why = window
            .ready_to_resume("builds", &a_resuming_chat())
            .expect_err(said);

        assert!(why.contains(said), "{why}");
        assert!(why.contains("builds"), "{why}");
        assert_eq!(machine.builds.kept_conversation(), None, "{said}");
    }
}

/// **A copy that failed, or came out as less than was sent, starts nothing** (#9798).
#[test]
fn a_conversation_copied_in_part_or_not_at_all_is_refused() {
    let cases: [fn(&Pretend); 2] = [
        |now| now.takes_no_copy("there is no room"),
        |now| now.spoils_a_copy("the conv"),
    ];
    for given in cases {
        let machine = AMachine::new();
        let (window, old) = a_window_with_a_draining_runner(&machine);
        old.keeps("the conversation");
        given(&machine.builds);

        let why = window
            .ready_to_resume("builds", &a_resuming_chat())
            .expect_err("refused");

        assert!(
            why.contains("was not copied to pool builds's new runner"),
            "{why}"
        );
    }
}

#[test]
fn a_chat_still_running_on_its_pools_runner_is_not_started_again() {
    let machine = AMachine::new();
    let (window, _) = a_window_with_a_draining_runner(&machine);
    machine.builds.keeps("the conversation");
    machine.builds.leaves_running(7, None);

    let why = window
        .ready_to_resume("builds", &a_resuming_chat())
        .expect_err("refused");

    assert!(why.contains("it still runs on pool builds"), "{why}");
}

#[test]
fn a_conversation_no_runner_of_its_pool_has_is_refused_by_the_pools_name() {
    let machine = AMachine::new();
    let (window, _) = a_window_with_a_draining_runner(&machine);

    let why = window
        .ready_to_resume("builds", &a_resuming_chat())
        .expect_err("refused");

    assert!(why.starts_with("no runner of pool builds has"), "{why}");
}

/// **A runner that can't be asked is never read as one that has no such conversation** (#9798):
/// the pool's runner now, and an older one, whose copy the new one's may be only a part of.
#[test]
fn a_runner_that_can_not_be_asked_refuses_the_resume() {
    let machine = AMachine::new();
    let (window, old) = a_window_with_a_draining_runner(&machine);
    let refused = |window: &RoutedSessions, resuming: &crate::runnerresume::Resuming| {
        window
            .ready_to_resume("builds", resuming)
            .expect_err("refused")
    };
    old.cannot_say_what_it_keeps("the link is down");
    for on_now in [false, true] {
        if on_now {
            machine.builds.keeps("the conversation");
        }
        let why = refused(&window, &a_resuming_chat());
        assert!(
            why.starts_with("pool builds's older runner could not be asked"),
            "{why}"
        );
    }
    machine.builds.cannot_say_what_it_keeps("the link is down");
    let why = refused(&window, &a_resuming_chat());
    assert!(
        why.starts_with("pool builds's runner could not be asked"),
        "{why}"
    );

    // One no link could even be made to, for a harness that can be looked for and one that can't.
    let machine = AMachine::new();
    machine.builds.keeps("the conversation");
    let window = machine
        .window()
        .taking_back_from(Arc::new(|_: &str| vec![Ok("builds/unreached".to_owned())]));
    let why = refused(&window, &a_resuming_chat());
    assert!(why.contains("older runner could not be asked"), "{why}");
    let codex = crate::runnerresume::Resuming {
        can_be_carried: false,
        ..a_resuming_chat()
    };
    let why = refused(&window, &codex);
    assert!(why.contains("moving to a new runner"), "{why}");
}

/// **A chat carried from a draining runner goes on from its own last commit** (#9798), read from
/// the clone here its branch folder is sent from.
#[test]
fn a_chat_is_carried_only_where_its_branch_here_holds_its_last_commit() {
    let project = tempfile::tempdir().unwrap();
    let repo = project.path().join("workspaces/app/api");
    std::fs::create_dir_all(&repo).unwrap();
    let git = |args: &[&str]| {
        let done = purlis_core::worktree::git::run_untimed(&repo, args).expect("git runs");
        assert!(done.ok(), "git {args:?}: {done:?}");
        done.out.trim().to_owned()
    };
    let commit = |words: &str| {
        git(&[
            "-c",
            "user.name=Person",
            "-c",
            "user.email=person",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            words,
        ]);
        git(&["rev-parse", "HEAD"])
    };
    git(&["init", "-q", "-b", "fix", "."]);
    let cut = commit("cut");
    let its_last = commit("the chat's");
    git(&["checkout", "-q", "--detach"]);
    // What the fetch brought, with the branch here still where it was cut.
    git(&["update-ref", "refs/remotes/builds/fix", &its_last]);
    git(&["update-ref", "refs/heads/fix", &cut]);
    let machine = AMachine::new();
    let (window, old) = a_window_with_a_draining_runner_at(&machine, project.path());
    old.keeps("the conversation");
    let in_fix = crate::runnerresume::Resuming {
        folder: Some(crate::runnerresume::InAFolder {
            repo: "api".into(),
            branch: "fix".into(),
            path: "workspaces/app/.worktrees/api/fix".into(),
        }),
        ..a_resuming_chat()
    };

    let why = window
        .ready_to_resume("builds", &in_fix)
        .expect_err("an older commit");
    assert!(why.contains("They are in builds/fix"), "{why}");
    assert_eq!(machine.builds.kept_conversation(), None);

    git(&["update-ref", "refs/heads/fix", &its_last]);
    window.ready_to_resume("builds", &in_fix).expect("carried");
    assert_eq!(
        machine.builds.kept_conversation().as_deref(),
        Some("the conversation")
    );
}

/// A harness whose conversations purlis can't look for starts where its pool runs, and not while
/// the pool has two runners: which has it can't be told.
#[test]
fn a_conversation_that_can_not_be_looked_for_is_never_guessed_at_between_two_runners() {
    let codex = crate::runnerresume::Resuming {
        can_be_carried: false,
        ..a_resuming_chat()
    };
    let machine = AMachine::new();
    machine.window().ready_to_resume("builds", &codex).unwrap();

    let (window, _) = a_window_with_a_draining_runner(&machine);
    let why = window
        .ready_to_resume("builds", &codex)
        .expect_err("refused");
    assert!(
        why.contains("pool builds is moving to a new runner"),
        "{why}"
    );
}

/// **A copy cut short by an earlier press is never started on** (#9798): the next press carries
/// the conversation again, and refuses where the two copies are not one conversation.
#[test]
fn a_second_press_does_not_start_on_the_copy_the_first_one_refused() {
    let machine = AMachine::new();
    let (window, old) = a_window_with_a_draining_runner(&machine);
    old.keeps("the conversation");
    machine.builds.spoils_a_copy("the conv");
    let press = || window.ready_to_resume("builds", &a_resuming_chat());
    press().expect_err("cut short");
    press().expect_err("cut short again, and not started on");

    machine.builds.spoils_a_copy("the conversation");
    press().expect("carried whole");

    machine.builds.keeps("another one");
    let why = press().expect_err("which is whole can't be told");
    assert!(why.contains("different conversations"), "{why}");
}
