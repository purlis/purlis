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

        let dropped = the_link_drops(&target);
        until_within(
            QUIET_LIMIT,
            "the view says the link is down within the quiet limit",
            || {
                view.told_since(dropped)
                    .contains(&Reconnection::Reconnecting)
            },
        );
        until_within(START_LIMIT, "the view is back by itself", || {
            view.told_since(dropped)
                .ends_with(&[Reconnection::Reconnected])
        });
        // Counted from when the view was told it is back: the frame that told it may be the
        // only one (#7955).
        until_within(START_LIMIT, "the same browser draws again", || {
            view.drew_again()
        });
        assert_eq!(
            browsers.pool_of(&program).as_deref(),
            Some(&*target.runner.as_ref().expect("a pool's runner").pool)
        );
        browsers.close(&program).expect("the browser ends");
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
/// a browser alone, which fetches its engine (the runner image has none), so what is timed after
/// is a start and nothing else. Then [`ROUNDS`] rounds, each a start on each runner alone and a
/// start on each at the same moment, read by their medians, so one start slowed by the rig's
/// simulated loss decides nothing. **The check**: at once, neither waits for the other, the slower
/// start well short of the twice the faster that a start queued behind it would take. **The
/// bound**: the two at once take about as long as one alone, under twice the slower runner's.
/// The rig's machines share one CI runner's processors, so two engines starting side by side are
/// each somewhat slower than one alone, queued or not; the job runs this case by itself
/// (`.config/nextest.toml`), so the other cases load neither machine. Both views of the last round
/// open and draw, each browser kept with its own pool.
mod b5_two_runners_that_start_browsers_at_once_run_them_in_parallel {
    use super::*;

    /// How many times each start is timed: its median is what is read.
    const ROUNDS: usize = 3;

    /// A browser started on `pool`'s runner, and how long its start took.
    fn timed(browsers: &WindowBrowsers, root: &std::path::Path, pool: &str) -> (String, Duration) {
        let began = Instant::now();
        let program = a_browser_on(browsers, root, pool);
        (program, began.elapsed())
    }

    /// The median of `times`.
    fn median(mut times: Vec<Duration>) -> Duration {
        times.sort();
        times[times.len() / 2]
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

        let (mut alone, mut faster, mut slower) = ([Vec::new(), Vec::new()], vec![], vec![]);
        let mut last = Vec::new();
        for round in 0..ROUNDS {
            for (times, pool) in alone.iter_mut().zip(pools) {
                let (program, took) = timed(&browsers, root, pool);
                times.push(took);
                browsers.close(&program).expect("the browser alone ends");
            }
            let started = at_once(&browsers, root, pools);
            let (a, b) = (started[0].1, started[1].1);
            faster.push(a.min(b));
            slower.push(a.max(b));
            if round + 1 < ROUNDS {
                for (program, _) in &started {
                    browsers.close(program).expect("the browser ends");
                }
            } else {
                last = started;
            }
        }
        let [alone_one, alone_two] = alone;
        println!(
            "B5: alone {alone_one:?} and {alone_two:?}; at once, faster {faster:?}, slower {slower:?}"
        );
        let alone = median(alone_one).max(median(alone_two));
        let (faster, slower) = (median(faster), median(slower));
        assert!(
            slower < faster * 3 / 2,
            "at once the starts took {faster:?} and {slower:?} (medians): one waited for the other"
        );
        assert!(
            slower < alone * 2,
            "at once the slower start took {slower:?} where one alone took {alone:?} (medians): \
             as long as two"
        );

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
