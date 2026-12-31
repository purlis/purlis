// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The window's side of a transfer of code** (1.34, #2046): a refusal is said at once, stream
//! or none, and a bundle past the link's bound is refused at the window. The git is the core's
//! (`purlis_core::codelink`) and the real transfers are `crate::runnercode`'s tests.

use std::path::Path;

use purlis_session_protocol::session::{CodeRef, Refusal};

use super::*;

const PROJECT: &str = "01J9PRJCT00000000000000000";
const REPO: &str = "workspaces/app/web";

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap()
}

#[test]
fn a_take_and_a_give_the_host_refuses_before_it_opens_a_stream_are_said_at_once() {
    // A host that keeps no projects of its own refuses every move of code before any stream.
    let hosted = hosted();
    let into = hosted.root.join("given.bundle");

    let started = Instant::now();
    let took = hosted.link.send_code(PROJECT, REPO, Vec::new(), None, None);
    let gave = hosted.link.fetch_code(PROJECT, REPO, Vec::new(), &into);

    assert!(started.elapsed() < PATIENCE, "{:?}", started.elapsed());
    let took = took.unwrap_err().to_string();
    assert!(took.contains("keeps no projects"), "{took}");
    let gave = gave.unwrap_err().to_string();
    assert!(gave.contains("keeps no projects"), "{gave}");
}

/// What a runner gives: `bytes` of bundle, whatever the window has.
#[derive(Clone)]
struct Gives(usize);

impl purlis_host::Code for Gives {
    fn take(
        &self,
        _project: &Path,
        _repo: &str,
        _bundle: Option<&Path>,
        refs: &[CodeRef],
        _checkout: Option<&str>,
    ) -> Result<Vec<CodeRef>, Refusal> {
        Ok(refs.to_vec())
    }

    fn give(
        &self,
        _project: &Path,
        _repo: &str,
        _have: &[String],
        into: &Path,
    ) -> Result<(Vec<CodeRef>, bool), Refusal> {
        std::fs::write(into, vec![b'x'; self.0]).unwrap();
        Ok((Vec::new(), true))
    }
}

#[test]
fn a_bundle_from_the_host_past_the_windows_bound_is_refused_there() {
    let runtime = runtime();
    let home = tempfile::tempdir().unwrap();
    let projects = std::fs::canonicalize(home.path()).unwrap().join("projects");
    std::fs::create_dir_all(&projects).unwrap();
    let hosting = Hosting::running_with(
        crate::sessionhost::Composes::as_the_tests_ship(),
        StandIns::default(),
    )
    .keeping_projects_in(projects)
    .moving_code_with(Gives(100));
    let link = runtime
        .block_on(a_link_to(hosting, || {}))
        .expect("the window speaks to the host")
        .holding_bundles_to(8);
    link.call(Command::HoldProject {
        project: PROJECT.into(),
        project_path: String::new(),
    })
    .expect("held where the host keeps it");
    let into = home.path().join("given.bundle");

    let started = Instant::now();
    let refused = link
        .fetch_code(PROJECT, REPO, Vec::new(), &into)
        .unwrap_err();

    assert!(started.elapsed() < PATIENCE, "{:?}", started.elapsed());
    assert!(refused.why.contains("larger than 8 bytes"), "{refused}");
    // By its code, so nothing reads the words to know it (#9793).
    assert_eq!(refused.code, session::TOO_LARGE);
}

#[test]
fn a_bundle_within_the_windows_bound_is_kept_whole() {
    let runtime = runtime();
    let home = tempfile::tempdir().unwrap();
    let projects = std::fs::canonicalize(home.path()).unwrap().join("projects");
    std::fs::create_dir_all(&projects).unwrap();
    let hosting = Hosting::running_with(
        crate::sessionhost::Composes::as_the_tests_ship(),
        StandIns::default(),
    )
    .keeping_projects_in(projects)
    .moving_code_with(Gives(8));
    let link = runtime
        .block_on(a_link_to(hosting, || {}))
        .expect("the window speaks to the host")
        .holding_bundles_to(8);
    link.call(Command::HoldProject {
        project: PROJECT.into(),
        project_path: String::new(),
    })
    .expect("held where the host keeps it");
    let into = home.path().join("given.bundle");

    let (_, wrote) = link.fetch_code(PROJECT, REPO, Vec::new(), &into).unwrap();

    assert!(wrote);
    assert_eq!(std::fs::read(&into).unwrap(), vec![b'x'; 8]);
}

#[test]
fn a_host_that_does_not_know_a_move_of_code_is_said_to_be_older_in_purliss_words() {
    let said = code_refused(session::CallError::Refused(Refusal {
        code: session::UNKNOWN_COMMAND.into(),
        why: "unknown command `take_code`".into(),
        data: None,
    }));
    assert!(said.contains("before session protocol 1.34"), "{said}");
    assert!(said.contains("Update it"), "{said}");
    let said = code_refused(session::CallError::Refused(Refusal {
        code: session::NOT_ALLOWED.into(),
        why: "not here".into(),
        data: None,
    }));
    assert!(said.contains("not here"), "{said}");
}

/// A link to a host that moves code, holding the project.
fn a_link_moving_code(runtime: &tokio::runtime::Runtime, home: &Path) -> HostLink {
    a_link_moving_code_with(runtime, home, Gives(8), None)
}

/// [`a_link_moving_code`], its code moved by `code`, over a line `lines` can cut where it is
/// given one.
fn a_link_moving_code_with(
    runtime: &tokio::runtime::Runtime,
    home: &Path,
    code: impl purlis_host::Code,
    lines: Option<purlis_host::standin::Lines>,
) -> HostLink {
    let projects = std::fs::canonicalize(home).unwrap().join("projects");
    std::fs::create_dir_all(&projects).unwrap();
    let hosting = Hosting::running_with(
        crate::sessionhost::Composes::as_the_tests_ship(),
        StandIns::default(),
    )
    .keeping_projects_in(projects)
    .moving_code_with(code);
    let link = runtime
        .block_on(async {
            match lines {
                Some(lines) => {
                    let client = super::a_cuttable_link_to(hosting, lines).await?;
                    HostLink::over(client, tokio::runtime::Handle::current(), || {}).await
                }
                None => a_link_to(hosting, || {}).await,
            }
        })
        .expect("the window speaks to the host");
    link.call(Command::HoldProject {
        project: PROJECT.into(),
        project_path: String::new(),
    })
    .expect("held where the host keeps it");
    link
}

/// **A send over the limit stops here, measured here** (spec #4275): nothing goes, and what it
/// needs is this machine's own measure of the bundle.
#[test]
fn a_bundle_over_the_limit_says_what_it_needs_and_what_to_raise_it_to() {
    let runtime = runtime();
    let home = tempfile::tempdir().unwrap();
    let link = a_link_moving_code(&runtime, home.path());
    let bundle = home.path().join("large.bundle");
    let file = std::fs::File::create(&bundle).unwrap();
    file.set_len((2048 << 20) + 1).unwrap();

    let started = Instant::now();
    let refused = link
        .send_code(PROJECT, REPO, Vec::new(), None, Some(&bundle))
        .unwrap_err()
        .to_string();

    assert!(started.elapsed() < PATIENCE, "{:?}", started.elapsed());
    assert!(refused.contains("it needs 2049 MiB"), "{refused}");
    assert!(refused.contains("Largest code sent"), "{refused}");
    assert!(refused.contains("raise it to 2576 MiB"), "{refused}");
}

/// **On a native SSH pool, raising Largest code sent to a runner to what the refusal says lets the
/// next send go** (#10847), over the same link, as on a Docker pool.
#[test]
fn a_native_pools_raised_code_size_holds_on_the_next_send() {
    use purlis_core::poollimits::LimitId::CodeSize;
    use purlis_core::poollimits::attempt;
    let runtime = runtime();
    let home = tempfile::tempdir().unwrap();
    let config = tempfile::tempdir().unwrap();
    crate::nativehosts::kept_for_a_test(config.path());
    let link = a_link_moving_code(&runtime, home.path())
        .reaching(Some("box"))
        .with_pools_in(Some(config.path().to_owned()));
    let bundle = home.path().join("large.bundle");
    let default = CodeSize.limit().default;
    let file = std::fs::File::create(&bundle).unwrap();
    file.set_len((default << 20) + 1).unwrap();

    let (held, refused) = attempt(|| link.held_for_a_send(Some(&bundle)).map(|held| held.most));
    let said = held.unwrap_err();
    assert!(said.contains(CodeSize.limit().plain), "{said}");
    let refused = refused.expect("the limit it is over");
    assert_eq!(refused.pool, "box");
    let raised = refused.hits[0].suggested.expect("a value that holds it");

    purlis_core::runners::set_pool_limit(config.path(), "box", CodeSize, Some(raised)).unwrap();
    let held = link.held_for_a_send(Some(&bundle)).map(|held| held.most);
    assert_eq!(held, Ok(raised << 20));
}

/// **A native SSH pool's link leaves this machine** (#10847), so its Where history comes from does
/// what it says there.
#[test]
fn a_native_pools_link_leaves_this_machine() {
    let runtime = runtime();
    let home = tempfile::tempdir().unwrap();
    let config = tempfile::tempdir().unwrap();
    crate::nativehosts::kept_for_a_test(config.path());
    let link = a_link_moving_code(&runtime, home.path())
        .reaching(Some("box"))
        .with_pools_in(Some(config.path().to_owned()));
    assert!(
        link.forge_asks()
            .expect("a pool's link")
            .leaves_this_machine
    );
}

/// **A send out of time says its limit, by this machine's clock** (spec #4275).
#[test]
fn a_send_out_of_its_time_says_the_limit_and_double_it() {
    use purlis_core::poollimits::LimitId::CodeSendTime;
    let runtime = runtime();
    let home = tempfile::tempdir().unwrap();
    let link = a_link_moving_code(&runtime, home.path());
    let held = SendHeld {
        most: 1024,
        within: Duration::ZERO,
        given: Some(session::CodeHeld {
            most_bytes: 1024,
            within_secs: 0,
            bytes: None,
            send_id: None,
            sha256: None,
            from: None,
        }),
        late: Some(CodeSendTime.limit().waited(10, None)),
        ..SendHeld::fixed(1024)
    };

    let refused = link
        .write_on_a_stream(None, held, move |_client, _transfer| {
            // The host never answers, and no stream opens: the send stalls past its time and
            // its grace, about half a minute here.
            Box::pin(std::future::pending::<Result<(), session::CallError>>())
        })
        .unwrap_err()
        .to_string();

    assert!(refused.contains("Longest code send"), "{refused}");
    assert!(refused.contains("raise it to 20 minutes"), "{refused}");
}

/// **Past its time, a send isn't given up until the grace ends** (#4398): an answer inside the
/// grace counts, and a refusal inside it is said beside the limit.
#[test]
fn past_its_time_an_answer_within_the_grace_counts_and_a_refusal_is_said_beside_the_limit() {
    use purlis_core::poollimits::LimitId::CodeSendTime;
    let runtime = runtime();
    let home = tempfile::tempdir().unwrap();
    let link = a_link_moving_code(&runtime, home.path());
    let held = || SendHeld {
        most: 1024,
        within: Duration::ZERO,
        given: None,
        late: Some(CodeSendTime.limit().waited(10, None)),
        ..SendHeld::fixed(1024)
    };
    let after_its_time = Duration::from_millis(100);

    let answered = link.write_on_a_stream(None, held(), move |_client, _transfer| {
        Box::pin(async move {
            tokio::time::sleep(after_its_time).await;
            Ok::<u32, session::CallError>(7)
        })
    });
    assert_eq!(answered, Ok(7));

    let refused = link
        .write_on_a_stream(None, held(), move |_client, _transfer| {
            Box::pin(async move {
                tokio::time::sleep(after_its_time).await;
                Err::<(), _>(session::CallError::Refused(Refusal {
                    code: "not_allowed".to_owned(),
                    why: "this runner takes no more code".to_owned(),
                    data: None,
                }))
            })
        })
        .unwrap_err()
        .to_string();
    assert!(refused.contains("Longest code send"), "{refused}");
    assert!(refused.contains("takes no more code"), "{refused}");
}

/// **A send a host refused says that, even with its whole time gone** (#4398): raising the wait
/// would not help, so nothing offers to.
#[test]
fn a_definite_refusal_past_its_time_offers_no_longer_wait() {
    use purlis_core::poollimits::LimitId::CodeSendTime;
    let runtime = runtime();
    let home = tempfile::tempdir().unwrap();
    let link = a_link_moving_code(&runtime, home.path());
    let held = SendHeld {
        most: 1024,
        within: Duration::ZERO,
        given: None,
        late: Some(CodeSendTime.limit().waited(10, None)),
        ..SendHeld::fixed(1024)
    };

    let refused = link
        .write_on_a_stream(None, held, move |_client, _transfer| {
            Box::pin(async move {
                Err::<(), _>(session::CallError::Refused(Refusal {
                    code: "not_allowed".to_owned(),
                    why: "this runner takes no more code".to_owned(),
                    data: None,
                }))
            })
        })
        .unwrap_err()
        .to_string();

    assert!(refused.contains("takes no more code"), "{refused}");
    assert!(!refused.contains("Longest code send"), "{refused}");
}

/// **A send where nothing moves ends as stalled, long before its time** (#3070): its time is
/// ten minutes, but the runner never opens its stream, so after its stall bound it is given up
/// in a sentence that says so, and is known as stalled.
#[test]
fn a_send_where_nothing_moves_ends_stalled_long_before_its_time() {
    let runtime = runtime();
    let home = tempfile::tempdir().unwrap();
    let link = a_link_moving_code(&runtime, home.path());
    let bundle = home.path().join("a.bundle");
    std::fs::write(&bundle, vec![b'x'; 64 * 1024]).unwrap();
    let held = SendHeld {
        most: 1 << 20,
        within: Duration::from_secs(600),
        stalls_after: Duration::from_millis(300),
        opens_within: Some(Duration::from_millis(300)),
        ..SendHeld::fixed(1 << 20)
    };

    let started = Instant::now();
    let stalled = link
        .write_on_a_stream(Some(&bundle), held, move |_client, _transfer| {
            Box::pin(std::future::pending::<Result<(), session::CallError>>())
        })
        .unwrap_err();

    assert!(started.elapsed() < PATIENCE, "{:?}", started.elapsed());
    assert_eq!(
        stalled.cause,
        Some(purlis_session_protocol::steps::Cause::Stalled),
        "{stalled:?}"
    );
    assert!(stalled.why.contains("stalled"), "{}", stalled.why);
}

/// What a runner takes, writing down where the window's Start `start` had got to as it takes it.
#[derive(Clone)]
struct SeesTheStart {
    start: purlis_session_protocol::steps::StartId,
    seen: Arc<Mutex<Option<purlis_session_protocol::steps::Now>>>,
}

impl purlis_host::Code for SeesTheStart {
    fn take(
        &self,
        _project: &Path,
        _repo: &str,
        _bundle: Option<&Path>,
        refs: &[CodeRef],
        _checkout: Option<&str>,
    ) -> Result<Vec<CodeRef>, Refusal> {
        *self.seen.lock().unwrap() = purlis_session_protocol::steps::now_for(&self.start);
        Ok(refs.to_vec())
    }

    fn give(
        &self,
        _project: &Path,
        _repo: &str,
        _have: &[String],
        _into: &Path,
    ) -> Result<(Vec<CodeRef>, bool), Refusal> {
        Ok((Vec::new(), false))
    }
}

/// **How much of a start's send has gone reaches its step line** (#3070): by the time the runner
/// takes the bundle, the start's step is `code_send`, with every byte of it gone.
#[test]
fn a_starts_send_says_on_its_step_how_much_of_the_bundle_has_gone() {
    use purlis_session_protocol::steps::{self, StartId};
    let runtime = runtime();
    let home = tempfile::tempdir().unwrap();
    let start = StartId::mint();
    let seen = Arc::new(Mutex::new(None));
    let link = a_link_moving_code_with(
        &runtime,
        home.path(),
        SeesTheStart {
            start: start.clone(),
            seen: Arc::clone(&seen),
        },
        None,
    );
    let bundle = home.path().join("a.bundle");
    let bytes: u64 = 3 << 20;
    std::fs::write(&bundle, vec![b'x'; 3 << 20]).unwrap();

    let starting = steps::starting(start.clone());
    link.send_code(PROJECT, REPO, Vec::new(), None, Some(&bundle))
        .expect("sent");
    drop(starting);

    let seen = seen.lock().unwrap().take().expect("the start had a step");
    assert_eq!(seen.name, "code_send");
    assert_eq!(seen.moved, Some((bytes, bytes)));
}

/// What a runner does with a give: holds the stream it opened for a few seconds, reading none of
/// it, then gives nothing. What a client writes on that stream stops moving once the link's
/// window for it is spent: a stall mid-send.
#[derive(Clone)]
struct HoldsTheStream;

impl purlis_host::Code for HoldsTheStream {
    fn take(
        &self,
        _project: &Path,
        _repo: &str,
        _bundle: Option<&Path>,
        refs: &[CodeRef],
        _checkout: Option<&str>,
    ) -> Result<Vec<CodeRef>, Refusal> {
        Ok(refs.to_vec())
    }

    fn give(
        &self,
        _project: &Path,
        _repo: &str,
        _have: &[String],
        _into: &Path,
    ) -> Result<(Vec<CodeRef>, bool), Refusal> {
        std::thread::sleep(Duration::from_secs(3));
        Ok((Vec::new(), false))
    }
}

/// **A start's send that stalls mid-send says so on its step's line** (#3070): its stream opens
/// and takes the link's window of it, then nothing more moves; the `code_send` line ends
/// `refused` with the cause `stalled`.
#[test]
fn a_send_that_stalls_mid_send_ends_its_step_refused_as_stalled() {
    use purlis_session_protocol::steps::{self, Name};
    let logged = Logged::default();
    let (runtime, _logs_here) = logging_to(&logged);
    let home = tempfile::tempdir().unwrap();
    let link = a_link_moving_code_with(&runtime, home.path(), HoldsTheStream, None);
    let bundle = home.path().join("a.bundle");
    std::fs::write(&bundle, vec![b'x'; 2 << 20]).unwrap();
    let held = SendHeld {
        most: 4 << 20,
        within: Duration::from_secs(600),
        stalls_after: Duration::from_millis(500),
        opens_within: Some(Duration::from_secs(5)),
        bytes: 2 << 20,
        ..SendHeld::fixed(4 << 20)
    };
    let moved = held.moved.clone();

    let stalled = link
        .send_in_its_step(
            steps::begin(Name::CodeSend),
            Some(&bundle),
            held,
            move |client, transfer| {
                Box::pin(async move { client.give_code(PROJECT, REPO, transfer, Vec::new()).await })
            },
        )
        .unwrap_err();

    assert_eq!(
        stalled.cause,
        Some(purlis_session_protocol::steps::Cause::Stalled),
        "{stalled:?}"
    );
    // It got going before it stalled: mid-send, not before the first byte.
    assert!(
        moved.bytes() > 0 && moved.bytes() < 2 << 20,
        "{}",
        moved.bytes()
    );
    let lines = logged.0.lock().unwrap().clone();
    let line = lines
        .lines()
        .find(|line| line.contains("step code_send"))
        .unwrap_or_else(|| panic!("no code_send line in {lines}"));
    assert!(line.contains("refused"), "{line}");
    assert!(line.contains("cause: stalled"), "{line}");
}

/// **Only a start's send bounds the wait for its stream** (#3070): a move, and a moving chat's
/// conversation, wait their whole time for the host to open it.
#[test]
fn only_a_starts_send_bounds_the_wait_for_its_stream_to_open() {
    let runtime = runtime();
    let home = tempfile::tempdir().unwrap();
    let link = a_link_moving_code(&runtime, home.path());

    let start = link.held_for_a_start(None).unwrap();
    let send = link.held_for_a_send(None).unwrap();
    let fixed = SendHeld::fixed(1024);

    assert_eq!(
        start.opens_within,
        Some(purlis_session_protocol::code::STALLS_AFTER)
    );
    assert_eq!(send.opens_within, None);
    assert_eq!(fixed.opens_within, None);
    // Every send is held to the stall bound while its bytes move.
    assert_eq!(
        [start.stalls_after, send.stalls_after, fixed.stalls_after],
        [purlis_session_protocol::code::STALLS_AFTER; 3]
    );
}

/// The line `logged` holds for the step `code_send`.
fn code_send_line(logged: &Logged) -> String {
    let lines = logged.0.lock().unwrap().clone();
    lines
        .lines()
        .find(|line| line.contains("step code_send"))
        .unwrap_or_else(|| panic!("no code_send line in {lines}"))
        .to_owned()
}

/// **A start's send whose link drops mid-send says so on its step's line** (#8495): its stream
/// opens and takes the link's window of it, then the line under the link is cut; the
/// `code_send` line ends `refused` with the cause `ended`, long before its stall bound.
#[test]
fn a_send_whose_link_drops_mid_send_ends_its_step_refused_as_ended() {
    use purlis_session_protocol::steps::{self, Cause, Name};
    let logged = Logged::default();
    let (runtime, _logs_here) = logging_to(&logged);
    let home = tempfile::tempdir().unwrap();
    let lines = purlis_host::standin::Lines::default();
    let link = a_link_moving_code_with(&runtime, home.path(), HoldsTheStream, Some(lines.clone()));
    let bundle = home.path().join("a.bundle");
    std::fs::write(&bundle, vec![b'x'; 2 << 20]).unwrap();
    let held = SendHeld {
        most: 4 << 20,
        within: Duration::from_secs(600),
        stalls_after: Duration::from_secs(60),
        opens_within: Some(Duration::from_secs(5)),
        bytes: 2 << 20,
        ..SendHeld::fixed(4 << 20)
    };
    let moved = held.moved.clone();
    // The line is cut once the send is under way: mid-send, not before its first byte.
    let cuts = std::thread::spawn(move || {
        until("the send gets going", || moved.bytes() > 0);
        lines.cut();
    });

    let started = Instant::now();
    let ended = link
        .send_in_its_step(
            steps::begin(Name::CodeSend),
            Some(&bundle),
            held,
            move |client, transfer| {
                Box::pin(async move { client.give_code(PROJECT, REPO, transfer, Vec::new()).await })
            },
        )
        .unwrap_err();
    cuts.join().unwrap();

    assert!(started.elapsed() < PATIENCE, "{:?}", started.elapsed());
    assert_eq!(ended.cause, Some(Cause::Ended), "{ended:?}");
    // Cut short, the runner takes none of it (#8550).
    assert!(!ended.reached, "{ended:?}");
    let line = code_send_line(&logged);
    assert!(line.contains("refused"), "{line}");
    assert!(line.contains("cause: ended"), "{line}");
}

/// What a runner takes, counted: a send cut short must leave it at none.
#[derive(Clone, Default)]
struct CountsTakes(Arc<std::sync::atomic::AtomicUsize>);

impl purlis_host::Code for CountsTakes {
    fn take(
        &self,
        _project: &Path,
        _repo: &str,
        _bundle: Option<&Path>,
        refs: &[CodeRef],
        _checkout: Option<&str>,
    ) -> Result<Vec<CodeRef>, Refusal> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Ok(refs.to_vec())
    }

    fn give(
        &self,
        _project: &Path,
        _repo: &str,
        _have: &[String],
        _into: &Path,
    ) -> Result<(Vec<CodeRef>, bool), Refusal> {
        Ok((Vec::new(), false))
    }
}

/// **The person's Cancel during a start's send ends the send at once** (#8496): its stream is
/// let go of, the runner takes nothing of what came short (1.103's `held.bytes`), and the
/// `code_send` line ends `cancelled`.
#[test]
fn a_cancel_during_a_starts_send_ends_it_at_once_and_the_runner_takes_nothing() {
    use purlis_session_protocol::steps::{self, StartId};
    let logged = Logged::default();
    let (runtime, _logs_here) = logging_to(&logged);
    let home = tempfile::tempdir().unwrap();
    let takes = CountsTakes::default();
    let link = a_link_moving_code_with(&runtime, home.path(), takes.clone(), None);
    let bundle = home.path().join("large.bundle");
    // Large enough that it is still going when the Cancel comes, whatever the build: 256 MiB
    // went whole in 0.6 s, debug, in-process. Within the 1 GiB a send may carry.
    let bytes: u64 = 1000 << 20;
    std::fs::File::create(&bundle)
        .unwrap()
        .set_len(bytes)
        .unwrap();
    let start = StartId::mint();
    let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
    // The person presses Cancel once the send is under way.
    let pressed = Arc::new(Mutex::new(None));
    let presses = std::thread::spawn({
        let (start, cancel, pressed) = (start.clone(), Arc::clone(&cancel), Arc::clone(&pressed));
        move || {
            until("the send gets going", || {
                steps::now_for(&start)
                    .and_then(|now| now.moved)
                    .is_some_and(|(moved, _)| moved > 1 << 20)
            });
            *pressed.lock().unwrap() = Some(Instant::now());
            cancel.store(true, Ordering::SeqCst);
        }
    });

    let starting = steps::starting(start.clone());
    let cancelled = cancelled_by(cancel, || {
        link.send_code(PROJECT, REPO, Vec::new(), None, Some(&bundle))
    });
    let ended = Instant::now();
    drop(starting);
    presses.join().unwrap();

    let pressed = pressed.lock().unwrap().expect("Cancel was pressed");
    let cancelled = cancelled.unwrap_err();
    assert!(cancelled.cancelled, "{cancelled:?}");
    assert!(
        ended.duration_since(pressed) < Duration::from_secs(2),
        "the send ran on {:?} after Cancel",
        ended.duration_since(pressed)
    );
    let line = code_send_line(&logged);
    assert!(line.contains("cancelled"), "{line}");
    // The host reads the stream let go of as its end, short of the length it was told, and is
    // done with the send once the scratch it read it into is gone.
    let projects = std::fs::canonicalize(home.path()).unwrap().join("projects");
    until("the runner is done with the send", || {
        std::fs::read_dir(&projects)
            .unwrap()
            .flatten()
            .all(|one| !one.file_name().to_string_lossy().starts_with(".code-"))
    });
    assert_eq!(
        takes.0.load(Ordering::SeqCst),
        0,
        "the runner took a short bundle"
    );
}

/// **A fetch whose runner never opens its stream ends as stalled, named a fetch** (#8497): the
/// runner opens a fetch's stream before it bundles, so a stream not open within the stall bound
/// is a link gone quiet, never a large repository.
#[test]
fn a_fetch_whose_stream_never_opens_ends_stalled_long_before_its_time() {
    let runtime = runtime();
    let home = tempfile::tempdir().unwrap();
    let link = a_link_moving_code(&runtime, home.path());
    let into = home.path().join("given.bundle");

    let started = Instant::now();
    let stalled = link
        .read_from_a_stream(
            &into,
            Duration::from_millis(300),
            move |_client, _transfer| {
                Box::pin(std::future::pending::<Result<(), session::CallError>>())
            },
        )
        .unwrap_err();

    assert!(started.elapsed() < PATIENCE, "{:?}", started.elapsed());
    assert!(
        stalled.why.contains("fetch from the runner stalled"),
        "{stalled}"
    );
    assert!(stalled.why.contains("did not open"), "{stalled}");
    assert!(!stalled.why.contains("send"), "{stalled}");
}

/// What a runner gives: 4 KiB of a bundle it is still writing, then nothing for two seconds, its
/// stream held open: a fetch that stalls after its first byte.
#[cfg(unix)]
#[derive(Clone)]
struct GivesThenStalls;

#[cfg(unix)]
impl purlis_host::Code for GivesThenStalls {
    fn take(
        &self,
        _project: &Path,
        _repo: &str,
        _bundle: Option<&Path>,
        refs: &[CodeRef],
        _checkout: Option<&str>,
    ) -> Result<Vec<CodeRef>, Refusal> {
        Ok(refs.to_vec())
    }

    fn give(
        &self,
        _project: &Path,
        _repo: &str,
        _have: &[String],
        into: &Path,
    ) -> Result<(Vec<CodeRef>, bool), Refusal> {
        // A pipe in place of the bundle: the host reads what is written into it, then waits.
        let made =
            purlis_core::forklock::status(std::process::Command::new("mkfifo").arg(into)).unwrap();
        assert!(made.success());
        let into = into.to_path_buf();
        std::thread::spawn(move || {
            use std::io::Write;
            let mut pipe = std::fs::OpenOptions::new().write(true).open(into).unwrap();
            pipe.write_all(&[b'x'; 4096]).unwrap();
            pipe.flush().unwrap();
            std::thread::sleep(Duration::from_secs(2));
        });
        Ok((Vec::new(), true))
    }
}

/// **A fetch that stalls after its first byte ends as stalled, named a fetch** (#8497): long
/// before its ten minutes, half a minute (here, its test's bound) after the last byte came.
#[cfg(unix)]
#[test]
fn a_fetch_that_stalls_after_its_first_byte_ends_stalled_long_before_its_time() {
    let runtime = runtime();
    let home = tempfile::tempdir().unwrap();
    let link = a_link_moving_code_with(&runtime, home.path(), GivesThenStalls, None);
    let into = home.path().join("given.bundle");

    let started = Instant::now();
    let stalled = link
        .read_from_a_stream(
            &into,
            Duration::from_millis(300),
            move |client, transfer| {
                Box::pin(async move { client.give_code(PROJECT, REPO, transfer, Vec::new()).await })
            },
        )
        .unwrap_err();

    assert!(
        started.elapsed() < Duration::from_secs(2),
        "{:?}",
        started.elapsed()
    );
    assert!(
        stalled.why.contains("fetch from the runner stalled"),
        "{stalled}"
    );
    assert!(stalled.why.contains("after 4 KiB"), "{stalled}");
}

/// A code stream that takes every byte written on it, and whose shut finishes only after
/// `shuts_after`: the link holds its end a while, as one whose frames are queued up does.
struct ShutsSlowly {
    took: Vec<u8>,
    shuts_after: std::pin::Pin<Box<tokio::time::Sleep>>,
    shut: bool,
}

impl ShutsSlowly {
    fn after(shuts_after: Duration) -> ShutsSlowly {
        ShutsSlowly {
            took: Vec::new(),
            shuts_after: Box::pin(tokio::time::sleep(shuts_after)),
            shut: false,
        }
    }
}

impl tokio::io::AsyncWrite for ShutsSlowly {
    fn poll_write(
        mut self: std::pin::Pin<&mut Self>,
        _: &mut std::task::Context<'_>,
        bytes: &[u8],
    ) -> std::task::Poll<std::io::Result<usize>> {
        self.took.extend_from_slice(bytes);
        std::task::Poll::Ready(Ok(bytes.len()))
    }

    fn poll_flush(
        self: std::pin::Pin<&mut Self>,
        _: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::task::Poll::Ready(Ok(()))
    }

    fn poll_shutdown(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::task::ready!(std::future::Future::poll(self.shuts_after.as_mut(), cx));
        self.shut = true;
        std::task::Poll::Ready(Ok(()))
    }
}

/// **A send whose every byte went but whose stream is slow to shut is shut, never said stalled**
/// (#8501): the host reads a send to its end, so a shut given up on would leave it waiting for
/// ever. The shut is waited for, bounded by the send's whole time, not by the stall bound.
#[tokio::test(start_paused = true)]
async fn a_send_whose_last_bytes_went_but_whose_shut_is_slow_is_shut_and_not_said_stalled() {
    let home = tempfile::tempdir().unwrap();
    let bundle = home.path().join("a.bundle");
    std::fs::write(&bundle, vec![b'x'; 64 * 1024]).unwrap();
    let stalls_after = purlis_session_protocol::code::STALLS_AFTER;
    let mut stream = ShutsSlowly::after(stalls_after * 3);
    let all_gone = std::sync::atomic::AtomicBool::new(false);

    let written = write_the_bundle(
        &mut stream,
        Some(bundle),
        0,
        1 << 20,
        stalls_after,
        &purlis_session_protocol::code::Moved::default(),
        &all_gone,
    )
    .await;
    // Every byte went before the shut: a Cancel now waits for the host's answer (#8527).
    assert!(all_gone.load(Ordering::SeqCst));

    assert!(written.is_ok(), "{written:?}");
    assert_eq!(stream.took.len(), 64 * 1024);
    assert!(
        stream.shut,
        "the stream was never shut, so the host never reads its end"
    );
}

/// A code stream that takes nothing.
struct TakesNothing;

impl tokio::io::AsyncWrite for TakesNothing {
    fn poll_write(
        self: std::pin::Pin<&mut Self>,
        _: &mut std::task::Context<'_>,
        _: &[u8],
    ) -> std::task::Poll<std::io::Result<usize>> {
        std::task::Poll::Pending
    }

    fn poll_flush(
        self: std::pin::Pin<&mut Self>,
        _: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::task::Poll::Pending
    }

    fn poll_shutdown(
        self: std::pin::Pin<&mut Self>,
        _: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::task::Poll::Pending
    }
}

/// **A send whose bytes stop going is still said stalled** (#3070, #8501).
#[tokio::test(start_paused = true)]
async fn a_send_whose_bytes_stop_going_is_still_said_stalled() {
    let home = tempfile::tempdir().unwrap();
    let bundle = home.path().join("a.bundle");
    std::fs::write(&bundle, vec![b'x'; 64 * 1024]).unwrap();

    let all_gone = std::sync::atomic::AtomicBool::new(false);
    let stalled = write_the_bundle(
        &mut TakesNothing,
        Some(bundle),
        0,
        1 << 20,
        purlis_session_protocol::code::STALLS_AFTER,
        &purlis_session_protocol::code::Moved::default(),
        &all_gone,
    )
    .await
    .unwrap_err();

    assert_eq!(
        stalled.cause,
        Some(purlis_session_protocol::steps::Cause::Stalled),
        "{stalled:?}"
    );
    // Its bytes never all went: a Cancel still ends it at once.
    assert!(!all_gone.load(Ordering::SeqCst));
}

/// **A send that finishes as Cancel comes keeps its outcome** (#8512): the runner took it whole,
/// so it is never said cancelled. Its transfer is mid-way through its last step, which no abort
/// stops, when the Cancel is seen; its outcome lands just after.
#[test]
fn a_transfer_that_finishes_as_cancel_comes_keeps_its_outcome() {
    let runtime = runtime();
    let home = tempfile::tempdir().unwrap();
    let link = a_link_moving_code(&runtime, home.path());
    let cancel = Arc::new(std::sync::atomic::AtomicBool::new(true));

    let kept = cancelled_by(cancel, || {
        link.transfer::<_, String>(link.next_transfer(), Duration::from_secs(600), async {
            // One poll that ends past the first look for a Cancel: an abort waits it out.
            std::thread::sleep(LOOKS_FOR_A_CANCEL_EVERY * 3);
            Ok("taken whole")
        })
    });

    assert_eq!(kept, Ok("taken whole"));
}

/// **A fetch obeys the person's Cancel of the start it is for** (#8512): it goes through the
/// same transfer as a send, so it ends at once, said cancelled, while its runner still bundles.
#[test]
fn a_cancel_during_a_fetch_ends_it_at_once() {
    let runtime = runtime();
    let home = tempfile::tempdir().unwrap();
    let link = a_link_moving_code_with(&runtime, home.path(), HoldsTheStream, None);
    let into = home.path().join("given.bundle");
    let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let pressed = Arc::new(Mutex::new(None));
    let presses = std::thread::spawn({
        let (cancel, pressed) = (Arc::clone(&cancel), Arc::clone(&pressed));
        move || {
            std::thread::sleep(Duration::from_millis(300));
            *pressed.lock().unwrap() = Some(Instant::now());
            cancel.store(true, Ordering::SeqCst);
        }
    });

    let cancelled = cancelled_by(cancel, || link.fetch_code(PROJECT, REPO, Vec::new(), &into));
    let ended = Instant::now();
    presses.join().unwrap();

    assert_eq!(
        cancelled.unwrap_err().to_string(),
        String::from(Cancelled::Midway)
    );
    let pressed = pressed.lock().unwrap().expect("Cancel was pressed");
    // The runner bundles for 3 s: the fetch ended long before it would have.
    assert!(
        ended.duration_since(pressed) < Duration::from_secs(1),
        "the fetch ran on {:?} after Cancel",
        ended.duration_since(pressed)
    );
}

/// Set once what holds it is let go of.
struct LetGo(Arc<std::sync::atomic::AtomicBool>);

impl Drop for LetGo {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

/// **A transfer out of its time is stopped, never left waiting** (#8512's review): a fetch whose
/// runner never sends its first byte would otherwise sit at that read for ever, holding its stream.
#[test]
fn a_transfer_out_of_its_time_is_stopped() {
    let runtime = runtime();
    let home = tempfile::tempdir().unwrap();
    let link = a_link_moving_code(&runtime, home.path());
    let let_go = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let held = LetGo(Arc::clone(&let_go));

    let late = link.transfer_until::<(), String>(
        link.next_transfer(),
        Instant::now() + Duration::from_millis(200),
        None,
        async move {
            let _held = held;
            std::future::pending::<()>().await;
            Ok(())
        },
    );

    assert!(late.unwrap_err().contains("in time"));
    until("the transfer is stopped", || let_go.load(Ordering::SeqCst));
}

/// A runner that is taking a send when the person presses Cancel (#8527): `taking` is set once
/// it has the whole send and its end, as only then does a host take one; it answers `after` the
/// Cancel is `pressed`, or, where `after` is `None`, not before the test lets it go (`released`).
#[derive(Clone)]
struct TakesAsCancelComes {
    taking: Arc<std::sync::atomic::AtomicBool>,
    pressed: Arc<std::sync::atomic::AtomicBool>,
    after: Option<Duration>,
    released: Arc<std::sync::atomic::AtomicBool>,
    takes: Arc<std::sync::atomic::AtomicUsize>,
}

impl TakesAsCancelComes {
    fn answering(after: Option<Duration>) -> Self {
        TakesAsCancelComes {
            taking: Arc::default(),
            pressed: Arc::default(),
            after,
            released: Arc::default(),
            takes: Arc::default(),
        }
    }

    /// The person presses Cancel once the runner is taking the send.
    fn presses_cancel_as_it_takes(
        &self,
        cancel: &Arc<std::sync::atomic::AtomicBool>,
    ) -> std::thread::JoinHandle<Instant> {
        let (taking, pressed, cancel) = (
            Arc::clone(&self.taking),
            Arc::clone(&self.pressed),
            Arc::clone(cancel),
        );
        std::thread::spawn(move || {
            until("the runner takes the send", || {
                taking.load(Ordering::SeqCst)
            });
            cancel.store(true, Ordering::SeqCst);
            pressed.store(true, Ordering::SeqCst);
            Instant::now()
        })
    }
}

impl purlis_host::Code for TakesAsCancelComes {
    fn take(
        &self,
        _project: &Path,
        _repo: &str,
        _bundle: Option<&Path>,
        refs: &[CodeRef],
        _checkout: Option<&str>,
    ) -> Result<Vec<CodeRef>, Refusal> {
        self.taking.store(true, Ordering::SeqCst);
        until("the person presses Cancel", || {
            self.pressed.load(Ordering::SeqCst)
        });
        match self.after {
            Some(after) => std::thread::sleep(after),
            // Held until the test is done with it, never past its patience.
            None => {
                let deadline = Instant::now() + PATIENCE;
                while !self.released.load(Ordering::SeqCst) && Instant::now() < deadline {
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
        }
        self.takes.fetch_add(1, Ordering::SeqCst);
        Ok(refs.to_vec())
    }

    fn take_work(
        &self,
        project: &Path,
        repo: &str,
        bundle: Option<&Path>,
        refs: &[CodeRef],
        checkout: &str,
    ) -> Result<Vec<CodeRef>, Refusal> {
        self.take(project, repo, bundle, refs, Some(checkout))
    }

    fn give(
        &self,
        _project: &Path,
        _repo: &str,
        _have: &[String],
        _into: &Path,
    ) -> Result<(Vec<CodeRef>, bool), Refusal> {
        Ok((Vec::new(), false))
    }
}

/// **A Cancel once every byte and the end of a start's send have gone waits for the runner's
/// answer, and keeps it** (#8527): the runner has the whole send and takes it whatever the window
/// does, so the send is never said cancelled when it was taken. Its `code_send` line ends `done`.
#[test]
fn a_cancel_after_a_send_has_all_gone_keeps_the_runners_answer() {
    use purlis_session_protocol::steps::{self, StartId};
    let logged = Logged::default();
    let (runtime, _logs_here) = logging_to(&logged);
    let home = tempfile::tempdir().unwrap();
    // It answers well after the first look for a Cancel, and well within the answer wait.
    let host = TakesAsCancelComes::answering(Some(LOOKS_FOR_A_CANCEL_EVERY * 5));
    let link = a_link_moving_code_with(&runtime, home.path(), host.clone(), None);
    let bundle = home.path().join("a.bundle");
    std::fs::write(&bundle, vec![b'x'; 64 << 10]).unwrap();
    let refs = vec![CodeRef {
        name: "refs/heads/main".into(),
        oid: "0123456789abcdef0123456789abcdef01234567".into(),
    }];
    let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let presses = host.presses_cancel_as_it_takes(&cancel);

    let starting = steps::starting(StartId::mint());
    let sent = cancelled_by(cancel, || {
        link.send_code(PROJECT, REPO, refs.clone(), None, Some(&bundle))
    });
    drop(starting);
    presses.join().unwrap();

    assert_eq!(sent, Ok(refs));
    assert_eq!(host.takes.load(Ordering::SeqCst), 1);
    let line = code_send_line(&logged);
    assert!(line.contains("done"), "{line}");
}

/// **A Cancel once a start's send has all gone, whose runner does not answer within the wait
/// for an answer, is said as a send the runner may have taken** (#8527): never as one that did not
/// happen. Its `code_send` line ends `gave_up`, as a wait that ran out on work that may finish.
#[test]
fn a_cancel_after_a_send_has_all_gone_whose_runner_does_not_answer_says_it_may_have_taken_it() {
    use purlis_session_protocol::steps::{self, Name, StartId};
    let logged = Logged::default();
    let (runtime, _logs_here) = logging_to(&logged);
    let home = tempfile::tempdir().unwrap();
    let host = TakesAsCancelComes::answering(None);
    let link = a_link_moving_code_with(&runtime, home.path(), host.clone(), None);
    let bundle = home.path().join("a.bundle");
    std::fs::write(&bundle, vec![b'x'; 64 << 10]).unwrap();
    let held = SendHeld {
        answered_after_a_cancel: Duration::from_millis(500),
        ..link.held_for_a_start(Some(&bundle)).unwrap()
    };
    let given = held.given;
    let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let presses = host.presses_cancel_as_it_takes(&cancel);

    let starting = steps::starting(StartId::mint());
    let sent = cancelled_by(cancel, || {
        link.send_in_its_step(
            steps::begin(Name::CodeSend),
            Some(&bundle),
            held,
            move |client, transfer| {
                Box::pin(async move {
                    client
                        .take_code_held(PROJECT, REPO, transfer, Vec::new(), None, given)
                        .await
                })
            },
        )
    });
    let ended = Instant::now();
    host.released.store(true, Ordering::SeqCst);
    drop(starting);
    let pressed = presses.join().unwrap();

    let not_sent = sent.unwrap_err();
    assert!(not_sent.cancelled, "{not_sent:?}");
    assert!(not_sent.reached, "{not_sent:?}");
    says_it_once(&not_sent.said_of("the code", "did not reach the runner"));
    // Its wait is the one it was given after the Cancel: the runner is still taking it.
    assert!(
        ended.duration_since(pressed) < Duration::from_secs(5),
        "the send ran on {:?} after Cancel",
        ended.duration_since(pressed)
    );
    let line = code_send_line(&logged);
    assert!(line.contains("gave_up"), "{line}");
}

/// **A send whose last byte goes as the Cancel is seen is never said cancelled** (#8527): its
/// transfer is mid-way through writing its last byte when the Cancel is looked at, so it is
/// stopped, and only then is every byte gone. The runner may take it, so it is said so.
#[test]
fn a_send_whose_last_byte_goes_as_the_cancel_is_seen_says_the_runner_may_have_taken_it() {
    let runtime = runtime();
    let home = tempfile::tempdir().unwrap();
    let link = a_link_moving_code(&runtime, home.path());
    let cancel = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let all_gone = AllGone {
        gone: Arc::default(),
        answered_within: Duration::from_secs(5),
    };
    let gone = Arc::clone(&all_gone.gone);

    let cancelled = cancelled_by(cancel, || {
        link.transfer_until::<(), NotSent>(
            link.next_transfer(),
            Instant::now() + Duration::from_secs(600),
            Some(all_gone),
            async move {
                // One poll that ends past the first look for a Cancel: an abort waits it out.
                std::thread::sleep(LOOKS_FOR_A_CANCEL_EVERY * 3);
                gone.store(true, Ordering::SeqCst);
                std::future::pending::<()>().await;
                Ok(())
            },
        )
    });

    let not_sent = cancelled.unwrap_err();
    assert!(not_sent.reached, "{not_sent:?}");
    says_it_once(&not_sent.said_of("the code", "did not reach the runner"));
}

/// A start's send of `bundle`, held as a start's is, on its `code_send` step.
fn a_starts_send(link: &HostLink, bundle: &Path, held: SendHeld) -> Result<Vec<CodeRef>, NotSent> {
    use purlis_session_protocol::steps::{self, Name};
    let given = held.given;
    link.send_in_its_step(
        steps::begin(Name::CodeSend),
        Some(bundle),
        held,
        move |client, transfer| {
            Box::pin(async move {
                client
                    .take_code_held(PROJECT, REPO, transfer, Vec::new(), None, given)
                    .await
            })
        },
    )
}

/// **A send whose link ends once every byte of it has gone is said as one the runner may have
/// taken** (#8550): the runner has the whole send and its end, and is taking it, when the line
/// under the link is cut. Never "did not reach the runner": its `code_send` line ends `gave_up`,
/// with the cause `ended`.
#[test]
fn a_send_whose_link_ends_after_every_byte_has_gone_says_the_runner_may_have_taken_it() {
    use purlis_session_protocol::steps::{self, Cause, StartId};
    let logged = Logged::default();
    let (runtime, _logs_here) = logging_to(&logged);
    let home = tempfile::tempdir().unwrap();
    let host = TakesAsCancelComes::answering(None);
    let lines = purlis_host::standin::Lines::default();
    let link = a_link_moving_code_with(&runtime, home.path(), host.clone(), Some(lines.clone()));
    let bundle = home.path().join("a.bundle");
    std::fs::write(&bundle, vec![b'x'; 64 << 10]).unwrap();
    let held = link.held_for_a_start(Some(&bundle)).unwrap();
    let taking = Arc::clone(&host.taking);
    let cuts = std::thread::spawn(move || {
        until("the runner takes the send", || {
            taking.load(Ordering::SeqCst)
        });
        lines.cut();
    });

    let starting = steps::starting(StartId::mint());
    let sent = a_starts_send(&link, &bundle, held);
    host.released.store(true, Ordering::SeqCst);
    host.pressed.store(true, Ordering::SeqCst);
    drop(starting);
    cuts.join().unwrap();

    let not_sent = sent.unwrap_err();
    assert!(not_sent.reached, "{not_sent:?}");
    assert!(!not_sent.cancelled, "{not_sent:?}");
    assert_eq!(not_sent.cause, Some(Cause::Ended), "{not_sent:?}");
    says_it_once(&not_sent.said_of("the code", "did not reach the runner"));
    let line = code_send_line(&logged);
    assert!(line.contains("gave_up"), "{line}");
    assert!(line.contains("cause: ended"), "{line}");
}

/// **A Cancel once a start's send has all gone, with its link ending, says the runner may have
/// taken it** (#8550): the Cancel waits for the runner's answer (#8527), and the link ending,
/// before that wait or within it, is no answer that the runner did not take it.
#[test]
fn a_cancel_after_a_send_has_all_gone_whose_link_then_ends_says_the_runner_may_have_taken_it() {
    use purlis_session_protocol::steps::{self, Cause, StartId};
    let logged = Logged::default();
    let (runtime, _logs_here) = logging_to(&logged);
    let home = tempfile::tempdir().unwrap();
    let host = TakesAsCancelComes::answering(None);
    let lines = purlis_host::standin::Lines::default();
    let link = a_link_moving_code_with(&runtime, home.path(), host.clone(), Some(lines.clone()));
    let bundle = home.path().join("a.bundle");
    std::fs::write(&bundle, vec![b'x'; 64 << 10]).unwrap();
    let held = SendHeld {
        answered_after_a_cancel: PATIENCE,
        ..link.held_for_a_start(Some(&bundle)).unwrap()
    };
    let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let presses = host.presses_cancel_as_it_takes(&cancel);
    // The line is cut once Cancel is pressed. Whether the transfer looks at the Cancel before
    // the link's end reaches it or after, the end comes once every byte has gone, and is read
    // the same: the wait after the Cancel takes it as its outcome, as it takes any (#8527).
    let cuts = std::thread::spawn(move || {
        let pressed = presses.join().unwrap();
        lines.cut();
        pressed
    });

    let starting = steps::starting(StartId::mint());
    let sent = cancelled_by(cancel, || a_starts_send(&link, &bundle, held));
    host.released.store(true, Ordering::SeqCst);
    drop(starting);
    cuts.join().unwrap();

    let not_sent = sent.unwrap_err();
    assert!(not_sent.reached, "{not_sent:?}");
    assert_eq!(not_sent.cause, Some(Cause::Ended), "{not_sent:?}");
    says_it_once(&not_sent.said_of("the code", "did not reach the runner"));
    let line = code_send_line(&logged);
    assert!(line.contains("gave_up"), "{line}");
    assert!(line.contains("cause: ended"), "{line}");
}

/// **A link that ends as the runner's answer, once every byte has gone but before the write is
/// done, says the runner may have taken it** (#8550): the answer wins the race with the shut
/// after the last byte, and is read as any other way the send ends.
#[test]
fn a_link_that_ends_as_the_answer_after_every_byte_has_gone_says_the_runner_may_have_taken_it() {
    use purlis_session_protocol::steps::Cause;
    let runtime = runtime();
    let went = std::sync::atomic::AtomicBool::new(true);

    let ended = runtime
        .block_on(a_send_ends::<(), ()>(
            async { Err(session::CallError::Closed("the link is closed".into())) },
            std::future::pending(),
            Duration::from_secs(600),
            tokio::time::Instant::now() + Duration::from_secs(600),
            &went,
        ))
        .unwrap_err();

    assert!(ended.reached, "{ended:?}");
    assert_eq!(ended.cause, Some(Cause::Ended), "{ended:?}");
    says_it_once(&ended.said_of("the code", "did not reach the runner"));
}

/// **A link that ends as the runner's answer before every byte has gone says the send did not
/// reach the runner** (#8495, #8550): the runner takes nothing of a send that came short.
#[test]
fn a_link_that_ends_as_the_answer_before_every_byte_has_gone_says_it_did_not_reach_the_runner() {
    use purlis_session_protocol::steps::Cause;
    let runtime = runtime();
    let went = std::sync::atomic::AtomicBool::new(false);

    let ended = runtime
        .block_on(a_send_ends::<(), ()>(
            async { Err(session::CallError::Closed("the link is closed".into())) },
            std::future::pending(),
            Duration::from_secs(600),
            tokio::time::Instant::now() + Duration::from_secs(600),
            &went,
        ))
        .unwrap_err();

    assert!(!ended.reached, "{ended:?}");
    assert_eq!(ended.cause, Some(Cause::Ended), "{ended:?}");
}

/// **A move's work tree whose link ends once every byte of it has gone is said as one the runner
/// may have taken** (#8550): the same as a start's send, for the move of a chat's work (#2048).
#[test]
fn a_moves_work_whose_link_ends_after_every_byte_has_gone_says_the_runner_may_have_taken_it() {
    use purlis_session_protocol::steps::Cause;
    let runtime = runtime();
    let home = tempfile::tempdir().unwrap();
    let host = TakesAsCancelComes::answering(None);
    let lines = purlis_host::standin::Lines::default();
    let link = a_link_moving_code_with(&runtime, home.path(), host.clone(), Some(lines.clone()));
    let bundle = home.path().join("work.bundle");
    std::fs::write(&bundle, vec![b'x'; 64 << 10]).unwrap();
    let taking = Arc::clone(&host.taking);
    let cuts = std::thread::spawn(move || {
        until("the runner takes the work", || {
            taking.load(Ordering::SeqCst)
        });
        lines.cut();
    });

    let moved = link.send_work(
        PROJECT,
        REPO,
        Vec::new(),
        "refs/heads/main".into(),
        Some(&bundle),
        ThisTry {
            named: None,
            left: Duration::MAX,
            progress: None,
        },
    );
    host.released.store(true, Ordering::SeqCst);
    host.pressed.store(true, Ordering::SeqCst);
    cuts.join().unwrap();

    let not_moved = moved.unwrap_err();
    assert!(not_moved.reached, "{not_moved:?}");
    assert_eq!(not_moved.cause, Some(Cause::Ended), "{not_moved:?}");
    says_it_once(&not_moved.said_of("the code", "did not reach the runner"));
}

/// **A moving chat's conversation the runner may have taken is never said as one that did not
/// move** (#8550): its link ended once every byte had gone, so the runner has the whole of it.
/// One that came short still says it did not move.
#[test]
fn a_conversation_the_runner_may_have_taken_never_says_it_did_not_move() {
    let reached = NotSent {
        reached: true,
        ..NotSent::from("the link is closed".to_owned())
    };
    let short = NotSent::from("the link is closed".to_owned());

    let taken = conversation_not_moved(&reached);
    let not_moved = conversation_not_moved(&short);

    assert!(!taken.contains("did not move"), "{taken}");
    assert!(taken.contains("went to the runner whole"), "{taken}");
    assert!(
        not_moved.contains("did not move to the runner"),
        "{not_moved}"
    );
}

/// A repository of one commit on `main` at `dir`, for a send of real code.
fn a_repository(dir: &Path) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("a.txt"), "a").unwrap();
    for args in [
        &["init", "-q", "-b", "main"][..],
        &["add", "a.txt"],
        &["commit", "-q", "-m", "a"],
    ] {
        let mut command = std::process::Command::new("git");
        command
            .arg("-C")
            .arg(dir)
            .args([
                "-c",
                "init.templateDir=",
                "-c",
                "commit.gpgsign=false",
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@example.invalid",
            ])
            .args(args)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1");
        let out = purlis_core::forklock::output(&mut command).expect("git runs");
        assert!(out.status.success(), "git {args:?}: {out:?}");
    }
}

/// **A start's code whose link ends once every byte has gone never says it did not reach the
/// runner** (#8550, #8679): [`crate::runnercode::send`] keeps what the host's send said, that
/// the runner has the whole of it and may have taken it, so nothing between the link and the
/// start's words loses it.
#[test]
fn a_starts_code_whose_link_ends_after_every_byte_has_gone_never_says_it_did_not_reach_it() {
    let runtime = runtime();
    let home = tempfile::tempdir().unwrap();
    let host = TakesAsCancelComes::answering(None);
    let lines = purlis_host::standin::Lines::default();
    let link = a_link_moving_code_with(&runtime, home.path(), host.clone(), Some(lines.clone()));
    let root = home.path().join("project");
    a_repository(&root);
    let taking = Arc::clone(&host.taking);
    let cuts = std::thread::spawn(move || {
        until("the runner takes the send", || {
            taking.load(Ordering::SeqCst)
        });
        lines.cut();
    });

    let sent = crate::runnercode::Sent::default();
    let said = crate::runnercode::send(&link, PROJECT, &root, "", &sent);
    host.released.store(true, Ordering::SeqCst);
    host.pressed.store(true, Ordering::SeqCst);
    cuts.join().unwrap();

    let said = said.unwrap_err();
    assert!(!said.contains("did not reach"), "{said}");
    assert!(said.contains("went to the runner whole"), "{said}");
    says_it_once(&said);
}

/// That `said`, of a send the runner may have taken, says so once (#8679): that all of it went,
/// and that the runner may have taken it, once, as docs/ui-copy.md asks; and the reason after it
/// says neither again. Only purlis's own words are counted, so a reason the host words with
/// "went" or "gone" counts for nothing.
fn says_it_once(said: &str) {
    const ONCE: &str = "went to the runner whole, which may have taken it: ";
    assert_eq!(said.matches(ONCE).count(), 1, "{said}");
    let (_, why) = said.split_once(ONCE).unwrap();
    for again in [
        "may have taken it",
        "to the runner whole",
        "all of it had gone",
        "after it all went",
    ] {
        assert!(!why.contains(again), "{again:?} said again: {said}");
    }
    assert!(why.matches("did not answer").count() <= 1, "{said}");
}

/// **What a send, a move or a conversation the runner may have taken says, it says once**
/// (#8679): whether its link ended once all of it had gone or the person cancelled then, the
/// words say it went to the runner whole and may have been taken, and then why, never twice.
#[test]
fn a_send_the_runner_may_have_taken_says_so_once() {
    let ended = ended_after_it_all_went(
        ended_said("the link is closed".to_owned()),
        &std::sync::atomic::AtomicBool::new(true),
    );
    let cancelled = NotSent::from(Cancelled::AfterItAllWent { waited: None });
    let waited_out = NotSent::from(Cancelled::AfterItAllWent {
        waited: Some(
            "it took longer than this pool's limit of 30 seconds (answer wait): raise it to \
             60 seconds"
                .to_owned(),
        ),
    });
    let host_said_gone = ended_after_it_all_went(
        ended_said("the runner has gone away and its link went with it".to_owned()),
        &std::sync::atomic::AtomicBool::new(true),
    );

    // The pool's wait is told as the reason the runner did not answer, not chained on after
    // another colon: one colon brings in why, and the wait's own brings in its remedy.
    let said = crate::runnercode::not_sent(REPO, &waited_out);
    assert_eq!(said.matches(": ").count(), 2, "{said}");

    for why in [ended, cancelled, waited_out, host_said_gone] {
        assert!(why.reached, "{why:?}");
        says_it_once(&crate::runnercode::not_sent(REPO, &why));
        says_it_once(&crate::runnercode::not_moved(REPO, &why));
        says_it_once(&conversation_not_moved(&why));
    }
}
