// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The fault suite's cases that need the app** (#7816, of #7188's fifteen): Pool forgotten
//! (case 7) and the runner browsers' B1 to B5, on the remote parity job's pool, through what the
//! window runs: Forget ([`crate::dockerpools::forget_on`], the command's own body) and the
//! window's browsers ([`crate::browsers::WindowBrowsers`]). Each asserts what the window is told.
//! The rest of the suite is purlis-core's
//! (`crates/purlis-core/tests/it/a_live_remote_chat_survives_the_faults_that_define_trust.rs`).
//!
//! **The outage rules** (#7188), as that suite states them: nothing silent for more than
//! [`QUIET_LIMIT`] after a fault, and nothing waits past [`START_LIMIT`] to come back.
//!
//! **B4 asserts the person's ruling** (#7187 decision 7, #7190 decision 3, 2026-11-18): a runner's
//! browser outlives an app quit, as its chats do. #2022 ("Quit ends every browser") holds for
//! this machine alone.
//!
//! **B5 runs on two machines** (#7836): the pool's, and a second pool on the rig's second other
//! machine (`tests/remote-docker/up.sh`), each runner on a machine of its own as #7188 rules.
//!
//! The drop is the one [`super::ssh_reconnect`] puts: this pool's SSH forward killed outright, so
//! only this pool's link goes and the job's other tests run beside it. Run by the remote parity
//! job; elsewhere each runs nothing.

use super::ssh_reconnect::the_link_drops;
use super::*;
use crate::browsers::WindowBrowsers;
use crate::reconnecting::Reconnection;
use purlis_core::eventlog::browsing::{Closer, Said};

/// Nothing silent for more than this after a fault (#7188's outage rules).
const QUIET_LIMIT: Duration = Duration::from_secs(30);

/// Nothing that started waits past this to come back (#7188's outage rules).
const START_LIMIT: Duration = Duration::from_secs(180);

/// How long a browser's engine has to be gone from its runner once it is ended.
const ENDED_WITHIN: Duration = Duration::from_secs(20);

/// A chat on the pool's runner, open and drawn.
fn a_chat(target: &Target) -> u32 {
    let id = target
        .sessions
        .open(
            None,
            &a_harness(&["--sentinel", "HARNESS-READY", "--interactive"]),
            &|_| {},
        )
        .expect("it starts");
    Pane::on(target, id).shows("HARNESS-READY");
    id
}

/// **A chat on the pool's runner, sandboxed, open and drawn**: Codex as the runner's own host
/// composes it by its names, under purlis's Linux sandbox as every sandboxed runner chat is, so
/// its runner is still trusted with a browser (#3298). Its program is a stand-in that says it is
/// ready and waits. The folder its program is in is answered beside it, to outlive the chat.
fn a_sandboxed_chat(target: &Target) -> (u32, tempfile::TempDir) {
    let bin = tempfile::tempdir().expect("a folder for the harness");
    let program = stand_in::program(
        bin.path(),
        "codex",
        "#!/bin/sh\n\
         [ \"$1\" = login ] && [ \"$2\" = status ] && exit 0\n\
         for word in \"$@\"; do [ \"$word\" = --version ] && { echo 'codex-cli 0.147.0'; exit 0; }; done\n\
         printf 'HARNESS-READY\\n'\n\
         read line\n",
    );
    a_profile_of(target, "codex", "work", &program);
    let id = target
        .sessions
        .open_named(
            None,
            &named("wait beside a browser", false),
            purlis_core::sandbox::plan::Hearing::default(),
            &|_| {},
        )
        .expect("the sandboxed chat starts on the runner")
        .number;
    Pane::on(target, id).shows("HARNESS-READY");
    (id, bin)
}

/// The window's browsers, on the target's link to its host, and every line they say for the
/// event log.
fn the_windows_browsers(target: &Target) -> (WindowBrowsers, Arc<Mutex<Vec<Said>>>) {
    let said: Arc<Mutex<Vec<Said>>> = Arc::default();
    let saying = Arc::clone(&said);
    let browsers = WindowBrowsers::new(Arc::clone(
        target.host.as_ref().expect("the window's link to its host"),
    ))
    .saying(Arc::new(move |_, one| {
        saying.lock().expect("what was said").push(one);
    }));
    (browsers, said)
}

/// A browser of the project, started on the pool's runner as a chat's is.
fn a_browser_on_the_runner(target: &Target, browsers: &WindowBrowsers) -> String {
    let pool = &target.runner.as_ref().expect("a pool's runner").pool;
    a_browser_on(browsers, &target.root, pool)
}

/// A browser of the project at `root`, started on `pool`'s runner as a chat's is.
fn a_browser_on(browsers: &WindowBrowsers, root: &std::path::Path, pool: &str) -> String {
    use crate::chatbrowsers::Driver as _;
    browsers
        .start(
            root,
            Some(pool),
            purlis_session_protocol::browsing::BrowserReach::default(),
            None,
        )
        .unwrap_or_else(|why| panic!("a browser starts on {pool}'s runner: {why:?}"))
}

/// How many of the engine's processes run on `runner`: what a browser ended there leaves none of.
fn engines_on(runner: &OnTheRunner) -> usize {
    runner
        .prints(
            "n=0; for s in /proc/[0-9]*/status; do \
             [ \"$(sed -n 's/^Name:[[:space:]]*//p' \"$s\" 2>/dev/null)\" = chrome ] && n=$((n+1)); \
             done; echo $n",
        )
        .trim()
        .parse()
        .expect("a count")
}

/// **Case 7: a pool forgotten during a chat ends it as Pool forgotten, and Forget lists what is
/// left on the machine** (#7187, CONTEXT.md *Pool forgotten*): the chat ends within the quiet
/// limit, as Pool forgotten and not with its runner, and Forget's answer names the runner's
/// container and home volume that stay on the pool's machine, and the machine, as the window
/// shows it.
mod a_pool_forgotten_during_a_chat_ends_it_as_pool_forgotten_and_lists_what_is_left_on_the_machine {
    use super::*;

    #[test]
    fn in_a_remote_docker_pool() {
        let Some((target, machine, pool, _again)) = super::super::a_remote_docker_pool() else {
            return;
        };
        let id = a_chat(&target);
        let made = purlis_core::runners::runner_for(&machine.config, &pool)
            .expect("its runner is kept")
            .made;
        let host = purlis_core::runners::pools(&machine.config)
            .expect("the pools read")
            .into_iter()
            .find(|one| one.name() == pool)
            .and_then(|one| one.remote_engine().map(|remote| remote.host().to_owned()))
            .expect("the pool is on another machine");

        let began = Instant::now();
        let left = crate::dockerpools::forget_on(
            &machine.config,
            &pool,
            &[],
            Err(&"no browser in this case".to_owned()),
            target.host.as_deref(),
        )
        .expect("Forget works on a pool in any state")
        .expect("the window says what stays on the machine");

        let forgot = began.elapsed();
        assert!(forgot <= QUIET_LIMIT, "Forget took {forgot:?}");
        // Told within the quiet limit of the press, Forget's own time counted in it.
        until_within(
            QUIET_LIMIT - forgot,
            "the chat ends as Pool forgotten within the quiet limit",
            || target.sessions.lost_with_its_pool_forgotten(id),
        );
        assert!(
            !target.sessions.lost_with_its_runner(id),
            "a forgotten pool's runner is not gone: its chat does not say Runner gone"
        );
        let volume = made.runner.volume();
        for named in [made.container.as_str(), volume.as_str(), host.as_str()] {
            assert!(left.contains(named), "Forget's list names {named}: {left}");
        }
        // The commands that remove what stays are whole in what the window shows (#7873).
        let commands = format!(
            "docker container rm --force {} && docker volume rm --force {volume}",
            made.container.as_str()
        );
        assert!(
            left.contains(&commands),
            "Forget's list says {commands}: {left}"
        );
    }
}

/// **B1: a browser's link drops and returns: its view says why, and draws again** (#7190, #2542):
/// the view is dimmed (told Reconnecting) within the quiet limit, told Reconnected once the link
/// is back by itself within the start limit, and the same browser draws again.
mod b1_a_browsers_link_drops_and_returns_the_view_says_why_and_the_page_comes_back {
    use super::*;

    #[test]
    fn in_a_remote_docker_pool() {
        let Some(target) = super::super::in_a_remote_docker_pool() else {
            return;
        };
        let (browsers, _said) = the_windows_browsers(&target);
        let program = a_browser_on_the_runner(&target, &browsers);
        let view = a_view_of(&browsers, &program);
        until_within(START_LIMIT, "the browser draws its page", || {
            view.drew_a_frame()
        });

        // [DEBUG-8537] each drop, again and again: how long until the view is told.
        let mut took = Vec::new();
        for round in 0..25u64 {
            let at = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0);
            eprintln!("[DEBUG-8537] {at} round {round}: the link drops");
            let dropped = the_link_drops(&target);
            let deadline = Instant::now() + Duration::from_secs(60);
            while !view
                .told_since(dropped)
                .contains(&Reconnection::Reconnecting)
                && Instant::now() < deadline
            {
                std::thread::sleep(Duration::from_millis(20));
            }
            let told = view
                .told_since(dropped)
                .contains(&Reconnection::Reconnecting)
                .then(|| dropped.elapsed());
            eprintln!(
                "[DEBUG-8537] round {round}: told down after {told:?}; told since opened {:?}",
                view.told_since_opened()
            );
            took.push(told);
            until_within(START_LIMIT, "the view is back by itself", || {
                view.told_since(dropped)
                    .ends_with(&[Reconnection::Reconnected])
            });
            until_within(START_LIMIT, "the same browser draws again", || {
                view.drew_again()
            });
            // A drop at once after the redraw, and later, by turns.
            std::thread::sleep(Duration::from_millis((round % 4) * 1000));
        }
        assert_eq!(
            browsers.pool_of(&program).as_deref(),
            Some(&*target.runner.as_ref().expect("a pool's runner").pool)
        );
        browsers.close(&program).expect("the browser ends");
        panic!("[DEBUG-8537] each drop told after: {took:?}");
    }
}

/// **B2: a takeover during a drop keeps control, or the view says why** (#7190, #2014): the
/// person takes the browser over while its link is down; the window either does it or says why
/// it could not, and once the link is back a view opened again says the same of who drives.
mod b2_a_takeover_during_a_drop_keeps_control_or_the_view_says_why {
    use super::*;

    #[test]
    fn in_a_remote_docker_pool() {
        let Some(target) = super::super::in_a_remote_docker_pool() else {
            return;
        };
        let (browsers, _said) = the_windows_browsers(&target);
        let program = a_browser_on_the_runner(&target, &browsers);
        let view = a_view_of(&browsers, &program);
        assert!(!view.watching.person_drives, "the agent drives it first");

        let dropped = the_link_drops(&target);
        until_within(QUIET_LIMIT, "the view says the link is down", || {
            view.told_since(dropped)
                .contains(&Reconnection::Reconnecting)
        });
        let took = browsers.take_over(&program);
        if let Err(why) = &took {
            assert!(
                !why.trim().is_empty(),
                "control was not taken, and no reason was said"
            );
        }
        until_within(START_LIMIT, "the view is back by itself", || {
            view.told_since(dropped)
                .ends_with(&[Reconnection::Reconnected])
        });

        // Where control is now: the person, where the takeover was done, else still the agent.
        browsers
            .unwatch(&program, view.watching.view)
            .expect("the view is closed");
        let again = a_view_of(&browsers, &program);
        assert_eq!(
            again.watching.person_drives,
            took.is_ok(),
            "a view opened again says who drives as the takeover's answer did: {took:?}"
        );
        browsers.close(&program).expect("the browser ends");
    }
}

/// **B3: a pool forgotten with a browser open ends it on its machine** (#7187 item 6, CONTEXT.md
/// *Pool forgotten*): Forget stops the browser where its machine answers, so nothing of it is
/// listed as left there; it is said closed by the person, never crashed; and its engine no longer
/// runs on the runner. The chat beside it, started sandboxed as a chat must be on a runner
/// trusted with a browser (#3298), ends as Pool forgotten.
mod b3_a_pool_forgotten_with_a_browser_open_ends_it_as_pool_forgotten {
    use super::*;

    #[test]
    fn in_a_remote_docker_pool() {
        let Some((target, machine, pool, _again)) = super::super::a_remote_docker_pool() else {
            return;
        };
        let (id, _program) = a_sandboxed_chat(&target);
        let (browsers, said) = the_windows_browsers(&target);
        let program = a_browser_on_the_runner(&target, &browsers);
        let runner = target.runner.as_ref().expect("a pool's runner");
        assert!(engines_on(runner) > 0, "its engine runs on the runner");
        let view = a_view_of(&browsers, &program);

        let left = crate::dockerpools::forget_on(
            &machine.config,
            &pool,
            &[],
            Ok(&browsers),
            target.host.as_deref(),
        )
        .expect("Forget works on a pool in any state");

        let one_left = crate::browsers::left_on_the_machine(1).expect("said of one");
        assert!(
            left.as_deref().is_none_or(|left| !left.contains(&one_left)),
            "the browser was stopped on its machine, so none is listed as left: {left:?}"
        );
        // Its view is told it ended, and is not left dimmed as though the link might come back.
        until_within(QUIET_LIMIT, "the browser's view is told it ended", || {
            view.ended()
        });
        assert_ne!(
            view.told_since_opened().last(),
            Some(&Reconnection::Reconnecting),
            "a forgotten pool's browser is ended, not reconnecting"
        );
        assert_eq!(browsers.pool_of(&program), None, "forgotten with its pool");
        until_within(ENDED_WITHIN, "its engine ends on the runner", || {
            engines_on(runner) == 0
        });
        until_within(QUIET_LIMIT, "the chat ends as Pool forgotten", || {
            target.sessions.lost_with_its_pool_forgotten(id)
        });
        let ends: Vec<Said> = said
            .lock()
            .expect("what was said")
            .iter()
            .filter(|one| !matches!(one, Said::Opened { .. }))
            .cloned()
            .collect();
        assert_eq!(
            ends,
            [Said::Closed {
                browser: program,
                by: Closer::Person
            }],
            "said closed by the person, never crashed"
        );
    }
}

/// **B4: an app quit leaves a runner's browser running on its runner** (#7187 decision 7, #7190
/// decision 3, ruled 2026-11-18; ADR 0068 as amended 2026-11-19): a runner is its own device, so
/// its browsers outlive a quit as its chats do, and the window takes them back by their notes
/// when it opens. The quit is what the app sends this machine's host at its quit
/// ([`crate::sessionhost`]'s end), and the runner's host is told nothing: the runner's engine runs
/// on past it, and the browser is never said closed. #2022 ("Quit ends every browser") holds for
/// this machine alone (`browsers/hosted/tests.rs`). Of the app's exit it runs the host's end
/// alone: the SSH forwards' end after it (`sshroute::forward::let_go_of_all`) would take the
/// rig's own way to the runner with it, so it is not run here.
mod b4_an_app_quit_with_a_runner_browser_open_leaves_it_running_on_its_runner {
    use super::*;

    #[test]
    fn in_a_remote_docker_pool() {
        let Some(target) = super::super::in_a_remote_docker_pool() else {
            return;
        };
        let (browsers, said) = the_windows_browsers(&target);
        let program = a_browser_on_the_runner(&target, &browsers);
        let runner = target.runner.as_ref().expect("a pool's runner");
        assert!(engines_on(runner) > 0, "its engine runs on the runner");

        // What the app does at its quit to this machine's host.
        browsers
            .link()
            .expect("this machine's link")
            .quit_within(START_LIMIT)
            .expect("the host answers the quit");

        // For as long as an ended browser has to be gone (`ENDED_WITHIN`), it still runs.
        let quit = Instant::now();
        while quit.elapsed() < ENDED_WITHIN {
            assert!(
                engines_on(runner) > 0,
                "the runner's browser runs on past the quit"
            );
            std::thread::sleep(Duration::from_secs(1));
        }
        assert!(
            !said
                .lock()
                .expect("what was said")
                .iter()
                .any(|one| matches!(
                    one,
                    Said::Closed { browser, .. } if *browser == program
                )),
            "the runner's browser is not said closed by the quit"
        );
    }
}

/// **B5: two runners that start browsers at once run them in parallel** (#7188, #7187 item 8):
/// one window, two pools, each runner on a machine of its own. Each runner first starts and ends
/// a browser alone, which fetches its engine (the runner image has none), so what is watched after
/// is a start and nothing else. Then [`ROUNDS`] rounds, each a start on each runner at the same
/// moment. **The check**: in every round the window had both starts on their way to their runners
/// at once, the second sent before the first was answered. A window that queues one start behind
/// the other never does, however fast the runners are.
///
/// **Not a ratio of times** (#8396). It was: the slower of the two at once under twice one start
/// alone. The rig's machines share one CI runner's processors, so two engines starting side by
/// side are each slower than one alone, queued or not, and a start of half a second is mostly
/// fixed cost: on 2026-11-30 one round took 0.52 s and 1.04 s, which a queue and a busy runner
/// both draw, and the medians came to 2.06 against 2.0. Where the starts are on their way is the
/// window's own word (`enginedownload`, which marks each as it is sent and as it is answered), and
/// a busy runner only keeps both on their way longer. The times are still printed. Both views of
/// the last round open and draw, each browser kept with its own pool.
mod b5_two_runners_that_start_browsers_at_once_run_them_in_parallel {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    /// How many rounds of two starts at once are watched; every one has to overlap.
    const ROUNDS: usize = 3;

    /// A browser started on `pool`'s runner, and how long its start took.
    fn timed(browsers: &WindowBrowsers, root: &std::path::Path, pool: &str) -> (String, Duration) {
        let began = Instant::now();
        let program = a_browser_on(browsers, root, pool);
        (program, began.elapsed())
    }

    /// One browser started on each of `pools` at the same moment, each with how long it took.
    fn at_once(
        browsers: &WindowBrowsers,
        root: &std::path::Path,
        pools: [&str; 2],
    ) -> Vec<(String, Duration)> {
        let together = std::sync::Barrier::new(2);
        std::thread::scope(|scope| {
            let starts: Vec<_> = pools
                .into_iter()
                .map(|pool| {
                    let together = &together;
                    scope.spawn(move || {
                        together.wait();
                        timed(browsers, root, pool)
                    })
                })
                .collect();
            starts
                .into_iter()
                .map(|start| start.join().expect("a start answers"))
                .collect()
        })
    }

    /// Sets its flag as it goes, so the watch ends even where what it watched panicked.
    struct Ends<'a>(&'a AtomicBool);

    impl Drop for Ends<'_> {
        fn drop(&mut self) {
            self.0.store(true, Ordering::Release);
        }
    }

    /// What `starts` answers, and each set of starts the window had on their way, looked at
    /// every millisecond while it ran.
    fn watching_the_starts_in_flight<T>(starts: impl FnOnce() -> T) -> (T, Vec<Vec<String>>) {
        let done = AtomicBool::new(false);
        std::thread::scope(|scope| {
            let watching = scope.spawn(|| {
                let mut seen = Vec::new();
                while !done.load(Ordering::Acquire) {
                    let now = crate::enginedownload::here().under_way();
                    if !now.is_empty() {
                        seen.push(now);
                    }
                    std::thread::sleep(Duration::from_millis(1));
                }
                seen
            });
            let answered = {
                let _ends = Ends(&done);
                starts()
            };
            (answered, watching.join().expect("the watch ends"))
        })
    }

    /// Whether `one` and `other` were seen on their way at the same moment.
    fn in_flight_at_once(seen: &[Vec<String>], one: &str, other: &str) -> bool {
        seen.iter()
            .any(|now| now.iter().any(|p| p == one) && now.iter().any(|p| p == other))
    }

    /// Two stand-in starts, each sent and answered as the window marks a real one
    /// (`enginedownload`), released together, and serialised by `queue` where there is one.
    fn two_stand_in_starts(queue: Option<&Mutex<()>>) -> [String; 2] {
        let ids = [
            purlis_core::browsers::a_browsers_id(),
            purlis_core::browsers::a_browsers_id(),
        ];
        let together = std::sync::Barrier::new(2);
        std::thread::scope(|scope| {
            for id in &ids {
                let together = &together;
                scope.spawn(move || {
                    together.wait();
                    let _turn = queue.map(|queue| queue.lock().expect("the queue"));
                    crate::enginedownload::here().started(id);
                    std::thread::sleep(Duration::from_millis(100));
                    crate::enginedownload::here().finished(id);
                });
            }
        });
        ids
    }

    #[test]
    fn two_starts_on_their_way_together_are_seen_in_flight_at_once() {
        let (ids, seen) = watching_the_starts_in_flight(|| two_stand_in_starts(None));
        assert!(in_flight_at_once(&seen, &ids[0], &ids[1]));
    }

    /// The red case B5 keeps (#8396): a window that queues one start behind the other fails it.
    #[test]
    fn two_starts_one_queued_behind_the_other_are_never_seen_in_flight_at_once() {
        let queue = Mutex::new(());
        let (ids, seen) = watching_the_starts_in_flight(|| two_stand_in_starts(Some(&queue)));
        assert!(!in_flight_at_once(&seen, &ids[0], &ids[1]));
    }

    #[test]
    fn in_a_remote_docker_pool() {
        let Some((target, machine, one, _again)) = super::super::a_remote_docker_pool() else {
            return;
        };
        let Some((two, _removes_two)) = super::super::a_pool_on_the_second_machine(&machine) else {
            return;
        };
        let (browsers, _said) = the_windows_browsers(&target);
        let (root, pools) = (target.root.as_path(), [one.as_str(), two.as_str()]);
        for pool in pools {
            let (program, _) = timed(&browsers, root, pool);
            browsers.close(&program).expect("the first browser ends");
        }

        let mut took = Vec::new();
        let mut last = Vec::new();
        for round in 0..ROUNDS {
            let (started, seen) = watching_the_starts_in_flight(|| at_once(&browsers, root, pools));
            took.push((started[0].1, started[1].1));
            assert!(
                in_flight_at_once(&seen, &started[0].0, &started[1].0),
                "round {round}: the window never had both starts on their way at once, so one \
                 waited for the other (they took {:?} and {:?})",
                started[0].1,
                started[1].1,
            );
            if round + 1 < ROUNDS {
                for (program, _) in &started {
                    browsers.close(program).expect("the browser ends");
                }
            } else {
                last = started;
            }
        }
        println!("B5: at once, on {one} and {two}, each round took {took:?}");

        for ((program, _), pool) in last.iter().zip(pools) {
            assert_eq!(
                browsers.pool_of(program).as_deref(),
                Some(pool),
                "each browser is kept with the pool it started on"
            );
            let view = a_view_of(&browsers, program);
            until_within(START_LIMIT, "each browser's view draws its page", || {
                view.drew_a_frame()
            });
        }
        for (program, _) in &last {
            browsers.close(program).expect("the browser ends");
        }
    }
}
