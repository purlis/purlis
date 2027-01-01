// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The window's browsers over an in-memory link to a real host whose browsers are stand-ins:
//! a browser opened in a project, a view of it drawn a whole frame at a time, and Stop all
//! ending every browser. The same over a real engine is `purlis-browser-engine`'s, on CI.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use purlis_host::standin::{StandInBrowsers, StandIns};
use purlis_host::{ComposesNothing, Hosting};

use purlis_session_protocol::session::Pushed;

use super::WindowBrowsers;
use crate::browsers::{BrowserInput, BrowserViewRole, InputOutcome, KeyAct};
use crate::hostedsessions::Reconnect;
use crate::hostedsessions::tests::Between;
use crate::reconnecting::Reconnection;

struct Window {
    browsers: WindowBrowsers,
    started: StandInBrowsers,
    root: std::path::PathBuf,
    _dirs: (tempfile::TempDir, tempfile::TempDir),
    _runtime: tokio::runtime::Runtime,
}

fn window() -> Window {
    window_with(|hosting| hosting)
}

/// [`window`], its host behind a host that says, as a relaying host would, that the window's
/// link to a runner is down and back when the test pushes those words (#2542).
fn window_on_a_runner() -> (Window, tokio::sync::broadcast::Sender<Pushed>) {
    let mut pushes = None;
    let window = window_with(|hosting| {
        let between = Between::new(hosting, false);
        pushes = Some(between.pushes.clone());
        between
    });
    (window, pushes.unwrap())
}

/// A window whose host is `host` around one that runs stand-in browsers.
fn window_with<H: purlis_session_protocol::session::Host + Clone>(
    host: impl FnOnce(Hosting) -> H,
) -> Window {
    window_of(|started| started, host)
}

/// [`window_with`], its stand-in browsers as `browsers` makes them.
fn window_of<H: purlis_session_protocol::session::Host + Clone>(
    browsers: impl FnOnce(StandInBrowsers) -> StandInBrowsers,
    host: impl FnOnce(Hosting) -> H,
) -> Window {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let store = tempfile::tempdir().unwrap();
    let started = browsers(StandInBrowsers::in_folder(store.path().join("browsers")));
    let hosting =
        Hosting::running_with(ComposesNothing, StandIns::default()).with_browsers(started.clone());
    let (connection, _window) = crate::hostedsessions::tests::in_memory(host(hosting), &runtime);
    let project = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(project.path()).unwrap();
    std::fs::write(root.join(purlis_core::plane::MANIFEST), "").unwrap();
    Window {
        browsers: WindowBrowsers::new(connection),
        started,
        root,
        _dirs: (store, project),
        _runtime: runtime,
    }
}

fn until(what: &str, done: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !done() {
        assert!(Instant::now() < deadline, "{what} never happened");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_browser_the_window_opens_is_drawn_a_whole_frame_at_a_time() {
    let window = window();
    let program = window.browsers.open(&window.root).unwrap();
    let screen = window.started.started()[0].clone();
    let drawn: Arc<Mutex<Vec<Vec<u8>>>> = Arc::default();
    let drawing = Arc::clone(&drawn);

    let watching = window
        .browsers
        .watch(
            &program,
            BrowserViewRole::Focused,
            Box::new(move |_aim, image| drawing.lock().unwrap().push(image.to_vec())),
            Box::new(|_| {}),
            Box::new(|_| {}),
            Arc::new(|_| {}),
        )
        .unwrap();
    assert_eq!((watching.width, watching.height), (1280, 800));
    let big = vec![7_u8; 100 * 1024];
    screen.makes(b"\xff\xd8 first");
    until("the first frame is drawn", || {
        drawn.lock().unwrap().len() == 1
    });
    screen.makes(&big);
    until("the second frame is drawn whole", || {
        drawn.lock().unwrap().len() == 2
    });
    assert_eq!(drawn.lock().unwrap()[1], big);

    window.browsers.unwatch(&program, watching.view).unwrap();
    until("frames stop with the last view", || !screen.shown().showing);
}

#[test]
fn a_first_browser_start_past_the_hosts_usual_answer_time_still_starts() {
    // The first start on a host downloads the engine inside it: it is waited for past the
    // 30 seconds any other answer gets, as long as the download may take.
    let window = window_of(StandInBrowsers::holding_starts, |hosting| hosting);
    let opened = std::thread::scope(|scope| {
        let opening = scope.spawn(|| window.browsers.open(&window.root));
        until("the start is under way", || window.started.waiting() == 1);
        std::thread::sleep(crate::hostedsessions::ANSWER_WITHIN + Duration::from_secs(2));
        window.started.let_starts_go();
        opening.join().unwrap()
    });
    assert!(opened.is_ok(), "{opened:?}");
}

#[test]
fn two_clones_of_one_project_each_open_a_browser() {
    // #2178: one project id, two folders.
    let window = window();
    let id = "[project]\nid = \"01J9PRJCT00000000000000000\"\n";
    std::fs::write(window.root.join(purlis_core::plane::MANIFEST), id).unwrap();
    let clone = tempfile::tempdir().unwrap();
    let other = std::fs::canonicalize(clone.path()).unwrap();
    std::fs::write(other.join(purlis_core::plane::MANIFEST), id).unwrap();

    window.browsers.open(&window.root).unwrap();
    window.browsers.open(&other).unwrap();

    assert_eq!(window.started.started().len(), 2);
}

#[test]
fn an_engine_that_ends_by_itself_is_told_at_once_by_its_program() {
    // #2385: nobody calls the browser; the host's word of its end is what tells.
    let told: Arc<Mutex<Vec<String>>> = Arc::default();
    let telling = Arc::clone(&told);
    let window = window();
    let browsers = WindowBrowsers::new(Arc::clone(&window.browsers.connection)).telling_ended(
        Arc::new(move |program| telling.lock().unwrap().push(program)),
    );
    let program = browsers.open(&window.root).unwrap();
    let other = browsers.open(&window.root).unwrap();

    window.started.started()[0].ends(purlis_session_protocol::session::Exit::Signal(
        "SIGSEGV".into(),
    ));

    until("the window hears the engine ended", || {
        !told.lock().unwrap().is_empty()
    });
    assert_eq!(*told.lock().unwrap(), vec![program]);
    assert_ne!(other, told.lock().unwrap()[0], "the other runs on");
}

#[test]
fn stop_all_stops_every_browser_the_host_runs() {
    let window = window();
    window.browsers.open(&window.root).unwrap();
    window.browsers.open(&window.root).unwrap();

    let stopped = window.browsers.stop_every_browser();

    assert_eq!(stopped, 2);
    assert!(
        window
            .started
            .started()
            .iter()
            .all(|screen| screen.shown().stopped)
    );
}

#[test]
fn letting_go_of_a_project_ends_the_browsers_the_window_started_in_it_and_its_hold() {
    let window = window();
    let one = window.browsers.open(&window.root).unwrap();
    window.browsers.open(&window.root).unwrap();
    window.browsers.close(&one).unwrap();

    let ended = window.browsers.let_go(&window.root);

    assert_eq!(ended, 1, "the one still running");
    // A close answers once the host has forgotten the browser, and ends it after.
    until("every browser the window started has stopped", || {
        window
            .started
            .started()
            .iter()
            .all(|screen| screen.shown().stopped)
    });
    let link = window.browsers.link().unwrap();
    assert!(
        matches!(
            link.call(purlis_session_protocol::session::Command::List),
            Ok(purlis_session_protocol::session::Answer::Chats(listed)) if listed.is_empty()
        ),
        "nothing is left in the host"
    );
    let held_again = window.browsers.open(&window.root);
    assert!(
        held_again.is_ok(),
        "the project is held again when asked: {held_again:?}"
    );
}

#[test]
fn past_the_devices_budget_the_next_browser_is_refused_in_words_and_one_closed_makes_room() {
    // #2023: the budget is the device's, whichever project or window started the others.
    let window = window();
    let browsers = WindowBrowsers::new(Arc::clone(&window.browsers.connection)).budgeted(2);
    let one = browsers.open(&window.root).unwrap();
    window.browsers.open(&window.root).unwrap();

    let refused = browsers.open(&window.root).unwrap_err();

    assert!(refused.contains("on this device"), "{refused}");
    assert!(refused.contains("2 browsers"), "{refused}");
    assert_eq!(window.started.started().len(), 2, "nothing more started");
    browsers.close(&one).unwrap();
    until("the closed one has left the host", || {
        browsers.open(&window.root).is_ok()
    });
}

#[test]
fn a_start_the_host_refuses_for_its_devices_budget_is_the_device_full_refusal_naming_the_setting() {
    // #2611: the host holds every client to the budget; the window's own count lets this
    // one through, and the host's refusal is still the person's device-full sentence.
    let window = window_of(|browsers| browsers.budgeted(1), |hosting| hosting);
    let browsers = WindowBrowsers::new(Arc::clone(&window.browsers.connection)).budgeted(1);
    let generous = WindowBrowsers::new(Arc::clone(&window.browsers.connection)).budgeted(8);
    browsers.open(&window.root).unwrap();

    let refused = generous.open(&window.root).unwrap_err();

    assert!(refused.contains("on this device"), "{refused}");
    assert!(
        refused.contains(purlis_core::browserlimits::SETTING),
        "{refused}"
    );
    assert_eq!(window.started.started().len(), 1, "nothing more started");
}

#[test]
fn a_start_refused_with_a_code_this_window_does_not_know_is_refused_in_the_hosts_words() {
    use crate::chatbrowsers::NotStarted;
    use purlis_session_protocol::session::{self, Refusal};

    let full = Refusal {
        code: session::DEVICE_FULL.into(),
        why: "the host's sentence".into(),
        data: None,
    };
    assert!(matches!(
        super::not_started(full, 3),
        NotStarted::Full { most: 3 }
    ));
    // A later minor's code, as `device_full` is to a window before 1.32: its `why` is shown.
    let later = Refusal {
        code: "a_later_minors_code".into(),
        why: "this device runs at most 3 browsers at once".into(),
        data: None,
    };
    match super::not_started(later, 3) {
        NotStarted::Failed(why) => assert_eq!(why, "this device runs at most 3 browsers at once"),
        other => panic!("a code it does not know is said in the host's words: {other:?}"),
    }
}

#[test]
fn a_start_the_host_refused_no_engine_sandbox_is_not_started_for_it_whatever_its_words() {
    // 1.36 (#2899): the code says it, not the words.
    use crate::chatbrowsers::NotStarted;
    use purlis_session_protocol::session;
    let refused = session::Refusal {
        code: session::NO_ENGINE_SANDBOX.into(),
        why: "worded in a way this window has never seen".into(),
        data: None,
    };
    assert_eq!(super::not_started(refused, 3), NotStarted::NoSandbox);
}

#[test]
fn a_start_the_host_refused_for_the_engines_sandbox_is_not_started_for_it() {
    // #2835: the host's words for it, whatever its code, are told apart from any failure.
    use crate::chatbrowsers::NotStarted;
    use purlis_session_protocol::session::Refusal;
    let refused = Refusal {
        code: "browser_failed".into(),
        why: format!(
            "the browser did not start: {}",
            purlis_core::browsers::sandboxing::NO_ENGINE_SANDBOX
        ),
        data: None,
    };
    assert_eq!(super::not_started(refused, 3), NotStarted::NoSandbox);
}

#[test]
fn a_start_whose_engine_download_the_person_cancelled_is_not_a_failure() {
    // #2207: the host's words for a cancel, in the core's sentence, are told apart from any
    // failure, so neither the chat nor the person is told to try again as if it broke.
    use crate::chatbrowsers::NotStarted;
    use purlis_session_protocol::session::Refusal;
    let refused = Refusal {
        code: "browser_failed".into(),
        why: purlis_core::browsers::download_cancelled_said(),
        data: None,
    };
    assert_eq!(super::not_started(refused, 3), NotStarted::Cancelled);
}

/// A key the person pressed, aimed at what a frame said it showed.
fn a_key(aim: &str) -> BrowserInput {
    BrowserInput::Key {
        aim: aim.to_owned(),
        action: KeyAct::Down,
        key: "a".into(),
        physical: "KeyA".into(),
        key_code: 65,
        modifiers: 0,
    }
}

#[test]
fn while_the_person_drives_a_chats_act_is_refused_in_words_and_their_keys_reach_the_page() {
    use crate::chatbrowsers::{Driver, Refused};
    use purlis_session_protocol::browsing::{Act, BrowserReach};

    let window = window();
    let program = window.browsers.open(&window.root).unwrap();
    let screen = window.started.started()[0].clone();
    let aims: Arc<Mutex<Vec<String>>> = Arc::default();
    let seen = Arc::clone(&aims);
    window
        .browsers
        .watch(
            &program,
            BrowserViewRole::Focused,
            Box::new(move |aim, _image| seen.lock().unwrap().push(aim.unwrap_or_default())),
            Box::new(|_| {}),
            Box::new(|_| {}),
            Arc::new(|_| {}),
        )
        .unwrap();
    screen.shown().document = 5;
    screen.makes(b"\xff\xd8 a page");
    until("the frame says what it shows", || {
        !aims.lock().unwrap().is_empty()
    });
    let aim = aims.lock().unwrap()[0].clone();
    assert_eq!(aim, "p1:5");

    let early = window.browsers.input(&program, a_key(&aim)).unwrap();
    assert_eq!(
        early,
        InputOutcome::Refused {
            why: purlis_host::NOT_DRIVING.into()
        }
    );

    window.browsers.take_over(&program).unwrap();
    let refused = Driver::act(
        &window.browsers,
        &program,
        "c-1",
        Act::Pages,
        BrowserReach::default(),
    );
    assert!(
        matches!(&refused, Err(Refused::Said(why)) if why.contains("the person has taken this browser over")),
        "{refused:?}"
    );
    assert_eq!(
        window.browsers.input(&program, a_key(&aim)).unwrap(),
        InputOutcome::Taken
    );
    assert_eq!(screen.shown().inputs.len(), 1);
    assert_eq!(
        window.browsers.input(&program, a_key("p1:4")).unwrap(),
        InputOutcome::Missed,
        "input aimed at a document the page has left is dropped"
    );

    window.browsers.hand_back(&program).unwrap();
    assert!(
        Driver::act(
            &window.browsers,
            &program,
            "c-2",
            Act::Pages,
            BrowserReach::default()
        )
        .is_ok()
    );
}

#[test]
fn a_view_opened_again_says_the_person_still_drives_the_browser() {
    let window = window();
    let program = window.browsers.open(&window.root).unwrap();
    let watching = window
        .browsers
        .watch(
            &program,
            BrowserViewRole::Focused,
            Box::new(|_, _| {}),
            Box::new(|_| {}),
            Box::new(|_| {}),
            Arc::new(|_| {}),
        )
        .unwrap();
    assert!(!watching.person_drives);
    window.browsers.take_over(&program).unwrap();
    window.browsers.unwatch(&program, watching.view).unwrap();

    let again = window
        .browsers
        .watch(
            &program,
            BrowserViewRole::Focused,
            Box::new(|_, _| {}),
            Box::new(|_| {}),
            Box::new(|_| {}),
            Arc::new(|_| {}),
        )
        .unwrap();

    assert!(again.person_drives);
}

#[test]
fn a_captcha_page_raises_an_ask_and_the_chat_is_told_only_that_the_person_finished() {
    // #2015, over a real host whose browser is a stand-in: the chat's browser opens the fixture
    // site's CAPTCHA page, the chat asks the person through `ask_operator` pointed at it, the
    // person takes it over, types, and hands it back with Done.
    use crate::browserneedsyou::{self, NeedsYou};
    use crate::chatbrowsers::{AsPersona, ChatBrowsers, Driver};
    use purlis_core::hookwire::{Answer, BrowseAsk, Browsing};
    use purlis_core::state::State;
    use purlis_session_protocol::browsing::{Act, BrowserReach};

    let window = window();
    let driver: Arc<dyn Driver> =
        Arc::new(WindowBrowsers::new(Arc::clone(&window.browsers.connection)));
    let chats = ChatBrowsers::default();
    let needs = NeedsYou::default();
    let calls = std::sync::atomic::AtomicU32::new(0);
    let call = |asked: Browsing| {
        let browse = BrowseAsk {
            chat: 4,
            browser: if matches!(asked, Browsing::Act(Act::Open { .. })) {
                None
            } else {
                Some("b1".into())
            },
            call_id: format!(
                "c-{}",
                calls.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            ),
            waited: false,
            asked,
        };
        if let Some(answer) = browserneedsyou::answered_first(&chats, &needs, &browse, 1000) {
            return answer;
        }
        chats
            .answer(
                Some(&driver),
                &window.root,
                None,
                &browse,
                &BrowserReach::default,
                false,
                &AsPersona::default,
                &|_| Err("no login here".to_owned()),
                &|_| Err("no secret is filled in this test".to_owned()),
                &|| Err("no folder here".to_owned()),
                1000,
            )
            .0
    };
    let captcha = || {
        Browsing::Act(Act::Open {
            address: "http://fixture.test/captcha.html".into(),
        })
    };
    call(captcha());
    assert!(chats.allow(4, false));
    assert!(matches!(call(captcha()), Answer::Browsed { .. }));
    let (_, program) = chats.which(4, None).expect("the chat's browser");

    let asked = call(Browsing::NeedsYou {
        question: "The page asks for the letters in the picture".into(),
    });
    assert!(
        matches!(&asked, Answer::Browsed { browsed, .. } if browsed.note.as_deref().is_some_and(|note| note.contains("Needs you"))),
        "{asked:?}"
    );
    assert_eq!(
        needs.waiting().len(),
        1,
        "one Ask, whose source is the browser"
    );

    // The person takes it over from the Ask and types the code.
    window.browsers.take_over(&program).unwrap();
    let screen = window.started.started()[0].clone();
    window
        .browsers
        .watch(
            &program,
            BrowserViewRole::Focused,
            Box::new(|_, _| {}),
            Box::new(|_| {}),
            Box::new(|_| {}),
            Arc::new(|_| {}),
        )
        .unwrap();
    screen.shown().document = 1;
    let typed = BrowserInput::Key {
        aim: "p1:1".to_owned(),
        action: KeyAct::Down,
        key: "Q".into(),
        physical: "KeyQ".into(),
        key_code: 81,
        modifiers: 0,
    };
    window.browsers.input(&program, typed).unwrap();
    window.browsers.hand_back(&program).unwrap();

    let back = needs.handed_back(&program).expect("the Ask waited");
    let sent: Mutex<Vec<String>> = Mutex::default();
    browserneedsyou::tell(
        &crate::vaultroute::Refusals::default(),
        &back,
        || (State::Waiting, false),
        |_, text| {
            sent.lock().unwrap().push(text.to_owned());
            Ok(())
        },
        |_| panic!("a waiting chat is told now"),
    );
    // Purlis's fixed words and the browser's name: nothing the person typed or saw.
    assert_eq!(
        *sent.lock().unwrap(),
        [
            "⬢ purlis: your ask that the person take over browser `b1` — They finished and handed \
          it back — take a fresh snapshot before you act: references from before are void."
        ]
    );
    assert!(!sent.lock().unwrap()[0].contains('Q'), "the key they typed");
    assert!(needs.waiting().is_empty());
    assert!(
        matches!(call(Browsing::Act(Act::Pages)), Answer::Browsed { .. }),
        "the browser is the chat's again"
    );
}

/// Where a browser view was said to stand, in the order it was said (#2542).
type Said = Arc<Mutex<Vec<Reconnection>>>;

/// A browser opened and watched, its first frame drawn: what its view was said, its view, and
/// its program.
fn a_watched_browser(window: &Window) -> (Said, u32, String) {
    let program = window.browsers.open(&window.root).unwrap();
    let screen = window.started.started()[0].clone();
    let drawn: Arc<Mutex<usize>> = Arc::default();
    let said: Said = Arc::default();
    let watching = window
        .browsers
        .watch(
            &program,
            BrowserViewRole::Focused,
            Box::new({
                let drawn = Arc::clone(&drawn);
                move |_, _| *drawn.lock().unwrap() += 1
            }),
            Box::new(|_| {}),
            Box::new(|_| {}),
            Arc::new({
                let said = Arc::clone(&said);
                move |now| said.lock().unwrap().push(now)
            }),
        )
        .unwrap();
    screen.makes(b"\xff\xd8 a page");
    until("the first frame is drawn", || *drawn.lock().unwrap() == 1);
    (said, watching.view, program)
}

#[test]
fn a_browser_view_on_a_runner_is_reconnecting_while_its_link_is_down_and_reconnected_after() {
    let (window, pushes) = window_on_a_runner();
    let (said, _, _) = a_watched_browser(&window);
    assert!(
        said.lock().unwrap().is_empty(),
        "nothing said while it is up"
    );

    pushes
        .send(Pushed::LinkDown {
            why: "the link to it ended".into(),
            key_changed: false,
            gone: false,
            refused: false,
            host_key_changed: false,
        })
        .unwrap();
    until("the view is said to be reconnecting", || {
        *said.lock().unwrap() == [Reconnection::Reconnecting]
    });
    pushes.send(Pushed::LinkBack {}).unwrap();

    until("the view is said to be reconnected", || {
        *said.lock().unwrap() == [Reconnection::Reconnecting, Reconnection::Reconnected]
    });
}

#[test]
fn a_browser_view_that_draws_again_from_a_snapshot_is_reconnected() {
    let (window, pushes) = window_on_a_runner();
    let (said, view, _) = a_watched_browser(&window);
    pushes
        .send(Pushed::LinkDown {
            why: "the link to it ended".into(),
            key_changed: false,
            gone: false,
            refused: false,
            host_key_changed: false,
        })
        .unwrap();
    until("the view is said to be reconnecting", || {
        *said.lock().unwrap() == [Reconnection::Reconnecting]
    });

    // Its link_back went missing; its stream drawn again, from a snapshot, says it is back.
    let link = window.browsers.link().unwrap();
    window.browsers.heard(link.id(), Reconnect::Drawn(view));

    assert_eq!(
        *said.lock().unwrap(),
        [Reconnection::Reconnecting, Reconnection::Reconnected]
    );
}

#[test]
fn a_browser_views_first_frame_says_it_drew_from_a_snapshot() {
    let window = window();
    let heard: Arc<Mutex<Vec<Reconnect>>> = Arc::default();
    window.browsers.link().unwrap().when_reconnecting({
        let heard = Arc::clone(&heard);
        Arc::new(move |one| heard.lock().unwrap().push(one))
    });

    let (_, view, _) = a_watched_browser(&window);

    until("its first frame is heard", || {
        *heard.lock().unwrap() == [Reconnect::Drawn(view)]
    });
}

#[test]
fn a_browser_view_closed_while_its_link_is_down_is_told_nothing_more() {
    let (window, pushes) = window_on_a_runner();
    let (said, view, program) = a_watched_browser(&window);
    pushes
        .send(Pushed::LinkDown {
            why: "the link to it ended".into(),
            key_changed: false,
            gone: false,
            refused: false,
            host_key_changed: false,
        })
        .unwrap();
    until("the view is said to be reconnecting", || {
        *said.lock().unwrap() == [Reconnection::Reconnecting]
    });

    window.browsers.unwatch(&program, view).unwrap();
    let link = window.browsers.link().unwrap();
    window.browsers.heard(link.id(), Reconnect::Over);

    assert_eq!(*said.lock().unwrap(), [Reconnection::Reconnecting]);
}

#[test]
fn the_views_of_a_window_link_that_was_replaced_are_followed_no_more() {
    let window = window();
    let (_said, view, _) = a_watched_browser(&window);
    let old = window.browsers.link().unwrap().id();
    let (_connection, replaced) = crate::hostedsessions::tests::in_memory(
        Hosting::running_with(ComposesNothing, StandIns::default()),
        &window._runtime,
    );

    window.browsers.follow(&replaced, view, Arc::new(|_| {}));

    let followed: Vec<(u64, u32)> = super::lock(&window.browsers.dimming)
        .views
        .keys()
        .copied()
        .collect();
    assert_eq!(followed, [(replaced.id(), view)]);
    assert_ne!(old, replaced.id());
}

// ---- the person sends their browser to an address (#2176) -----------------------------------

fn reaching(host: &str) -> purlis_session_protocol::browsing::BrowserReach {
    purlis_session_protocol::browsing::BrowserReach {
        listed: vec![purlis_session_protocol::session::Listed {
            host: host.into(),
            layer: purlis_session_protocol::session::Layer::Project,
        }],
        ..Default::default()
    }
}

fn a_page(page: &str, address: &str) -> purlis_session_protocol::browsing::PageSaid {
    purlis_session_protocol::browsing::PageSaid {
        page: page.into(),
        address: address.into(),
        title: String::new(),
        current: true,
    }
}

#[test]
fn a_browser_the_person_opened_goes_to_their_address_on_its_current_page_reaching_what_it_is_given()
{
    use purlis_session_protocol::browsing::{Act, Browsed};

    let window = window();
    let program = window
        .browsers
        .open_reaching(&window.root, Some(reaching("api.example")), None)
        .unwrap();
    let screen = window.started.started()[0].clone();
    assert_eq!(screen.shown().reach, Some(reaching("api.example")));
    screen.answers(Ok(Browsed {
        settled: true,
        pages: vec![a_page("p1", "about:blank")],
        ..Default::default()
    }));
    screen.answers(Ok(Browsed {
        settled: true,
        page: Some(a_page("p1", "https://api.example/")),
        ..Default::default()
    }));

    let went = window
        .browsers
        .go(&program, "https://api.example/", &reaching("api.example"))
        .unwrap();

    assert_eq!(
        went,
        crate::browsers::Went::Went {
            address: Some("https://api.example/".into())
        }
    );
    let acts: Vec<Act> = screen
        .shown()
        .acts
        .iter()
        .map(|(_, act)| act.clone())
        .collect();
    assert_eq!(
        acts,
        [
            Act::Pages,
            Act::Navigate {
                page: Some("p1".into()),
                address: "https://api.example/".into()
            }
        ]
    );
}

#[test]
fn a_browser_with_no_page_opens_one_at_the_address() {
    use purlis_session_protocol::browsing::Act;

    let window = window();
    let program = window
        .browsers
        .open_reaching(&window.root, Some(reaching("api.example")), None)
        .unwrap();
    let screen = window.started.started()[0].clone();

    window
        .browsers
        .go(&program, "https://api.example/", &reaching("api.example"))
        .unwrap();

    assert_eq!(
        screen.shown().acts.last().map(|(_, act)| act.clone()),
        Some(Act::Open {
            address: "https://api.example/".into()
        })
    );
}

#[test]
fn a_site_new_to_the_project_held_back_is_named_to_ask_about() {
    use purlis_session_protocol::browsing::Browsed;

    let window = window();
    let program = window
        .browsers
        .open_reaching(&window.root, Some(reaching("api.example")), None)
        .unwrap();
    let screen = window.started.started()[0].clone();
    screen.answers(Ok(Browsed::default()));
    screen.answers(Ok(Browsed {
        settled: true,
        asked: vec!["example.com:443".into()],
        ..Default::default()
    }));

    let went = window
        .browsers
        .go(&program, "https://example.com/", &reaching("api.example"))
        .unwrap();

    assert_eq!(
        went,
        crate::browsers::Went::Asks {
            sites: vec!["example.com:443".into()],
            answers: Vec::new(),
        }
    );
}

#[test]
fn a_browser_the_person_drives_is_handed_back_and_goes_and_each_act_has_an_id_of_its_own() {
    let window = window();
    let program = window
        .browsers
        .open_reaching(&window.root, Some(reaching("api.example")), None)
        .unwrap();
    let screen = window.started.started()[0].clone();
    window.browsers.take_over(&program).unwrap();

    window
        .browsers
        .go(&program, "https://api.example/a", &reaching("api.example"))
        .unwrap();
    window
        .browsers
        .go(&program, "https://api.example/b", &reaching("api.example"))
        .unwrap();

    assert!(!screen.shown().taken_over, "handed back to go");
    let ids: Vec<String> = screen
        .shown()
        .acts
        .iter()
        .map(|(id, _)| id.clone())
        .collect();
    assert_eq!(ids.len(), 4);
    let unique: std::collections::HashSet<&String> = ids.iter().collect();
    assert_eq!(unique.len(), 4, "{ids:?}");
}

#[test]
fn a_browser_that_has_ended_says_so() {
    let window = window();
    let program = window
        .browsers
        .open_reaching(&window.root, Some(reaching("api.example")), None)
        .unwrap();
    window.browsers.close(&program).unwrap();

    let gone = window
        .browsers
        .go(&program, "https://api.example/", &reaching("api.example"))
        .unwrap_err();

    assert!(gone.contains("has ended"), "{gone}");
}

#[test]
fn a_browsers_end_is_logged_with_how_the_host_said_it_ended() {
    use crate::hostedsessions::Ending;
    use purlis_session_protocol::session::Exit;
    assert_eq!(
        super::ended_said("01K2", &Ending::Exited(Exit::Signal("SIGKILL".into()))),
        "purlis: browser 01K2 ended, its engine's signal SIGKILL"
    );
    assert_eq!(
        super::ended_said("01K2", &Ending::Exited(Exit::Code(0))),
        "purlis: browser 01K2 ended, its engine's exit code 0"
    );
    assert!(super::ended_said("01K2", &Ending::WithTheHost).contains("session host"));
}

#[test]
fn the_event_log_says_who_drives_a_browser_and_that_someone_typed_never_what() {
    // #2293: a take-over, the person's keys, the hand-back, and a login purlis performs.
    use crate::chatbrowsers::Driver;
    use purlis_core::eventlog::browsing::{Driver as Drives, Said, Typist};
    use purlis_core::eventlog::{ArgsKey, Entry, Log, Recorder};
    use purlis_session_protocol::browsing::{LogIn, Secret};

    let Window {
        browsers,
        started,
        root,
        _dirs,
        _runtime,
    } = window();
    type SaidAt = (Option<std::path::PathBuf>, Said);
    let said: Arc<Mutex<Vec<SaidAt>>> = Arc::default();
    let saying = Arc::clone(&said);
    let browsers = browsers.saying(Arc::new(move |root, one| {
        saying
            .lock()
            .unwrap()
            .push((root.map(std::path::Path::to_path_buf), one));
    }));
    let program = browsers.open(&root).unwrap();
    let screen = started.started()[0].clone();
    browsers
        .watch(
            &program,
            BrowserViewRole::Focused,
            Box::new(|_, _| {}),
            Box::new(|_| {}),
            Box::new(|_| {}),
            Arc::new(|_| {}),
        )
        .unwrap();
    screen.shown().document = 5;
    let key = |key: &str, physical: &str, action: KeyAct| BrowserInput::Key {
        aim: "p1:5".to_owned(),
        action,
        key: key.into(),
        physical: physical.into(),
        key_code: 81,
        modifiers: 0,
    };

    browsers.take_over(&program).unwrap();
    browsers.take_over(&program).unwrap();
    for typed in [
        key("Q", "KeyQ", KeyAct::Down),
        key("Q", "KeyQ", KeyAct::Up),
        key("Ж", "KeyZ", KeyAct::Down),
    ] {
        assert_eq!(
            browsers.input(&program, typed).unwrap(),
            InputOutcome::Taken
        );
    }
    browsers.hand_back(&program).unwrap();
    let login = LogIn {
        address: "https://shop.example.test/login?next=%2Fbasket".into(),
        user: Some(Secret::new("ada@shop.example.test".into())),
        password: Secret::new("correct horse battery staple".into()),
        keep: None,
        identity: None,
        suggested: false,
        form: None,
        start: None,
    };
    Driver::log_in(&browsers, &program, login).unwrap();

    let said = said.lock().unwrap().clone();
    assert!(
        said.iter()
            .all(|(at, _)| at.as_deref() == Some(root.as_path()))
    );
    let drives = |driver| Said::DriverChanged {
        browser: program.clone(),
        driver,
    };
    let typed = |by| Said::Typed {
        browser: program.clone(),
        by,
        origin: None,
    };
    assert_eq!(
        said.iter().map(|(_, one)| one.clone()).collect::<Vec<_>>(),
        [
            Said::Opened {
                browser: program.clone()
            },
            drives(Drives::Person),
            typed(Typist::Person),
            drives(Drives::Agent),
            drives(Drives::Purlis),
            typed(Typist::Purlis),
            drives(Drives::Agent),
        ],
        "each change once, and the first key of each stretch"
    );

    // Written and read back: nothing typed, filled or visited is in the log.
    let log = tempfile::tempdir().unwrap();
    let mut recorder = Recorder::new(
        Log::open(log.path(), "01J9ZZDEVICE0000000000000").unwrap(),
        ArgsKey::open(log.path()).unwrap(),
    );
    for (_, said) in said {
        recorder
            .apply(Entry::Browser {
                plane: root.clone(),
                number: None,
                said,
            })
            .unwrap();
    }
    let written = std::fs::read_to_string(log.path().join(purlis_core::eventlog::FILE)).unwrap();
    assert_eq!(written.lines().count(), 7);
    for never in [
        "KeyQ",
        "\"Q\"",
        "Ж",
        "KeyZ",
        "p1:5",
        "ada@",
        "correct horse",
        "shop.example.test",
        "basket",
    ] {
        assert!(
            !written.contains(never),
            "{never:?} is in the log: {written}"
        );
    }
}

#[test]
fn a_person_sending_their_browser_to_an_address_hands_it_back_in_the_log() {
    // #2293: an address the person types hands the browser back first, and says so.
    use purlis_core::eventlog::browsing::{Driver as Drives, Said};
    use purlis_session_protocol::browsing::BrowserReach;

    let Window {
        browsers,
        started: _started,
        root,
        _dirs,
        _runtime,
    } = window();
    let said: Arc<Mutex<Vec<Said>>> = Arc::default();
    let saying = Arc::clone(&said);
    let browsers = browsers.saying(Arc::new(move |_, one| saying.lock().unwrap().push(one)));
    let program = browsers.open(&root).unwrap();

    browsers.take_over(&program).unwrap();
    let _ = browsers.go(&program, "http://localhost:5173/", &BrowserReach::default());

    let driver = |driver| Said::DriverChanged {
        browser: program.clone(),
        driver,
    };
    assert_eq!(
        *said.lock().unwrap(),
        [
            Said::Opened {
                browser: program.clone()
            },
            driver(Drives::Person),
            driver(Drives::Agent)
        ]
    );
}

#[test]
fn a_window_started_again_says_nothing_of_a_login_the_host_refuses_as_the_person_drives() {
    // #2293: the person took it over under the window before; this one has watched nothing.
    use crate::chatbrowsers::{Driver, Refused};
    use purlis_core::eventlog::browsing::Said;
    use purlis_session_protocol::browsing::{LogIn, Secret};

    let window = window();
    let program = window.browsers.open(&window.root).unwrap();
    window.browsers.take_over(&program).unwrap();

    let said: Arc<Mutex<Vec<Said>>> = Arc::default();
    let saying = Arc::clone(&said);
    let again = WindowBrowsers::new(Arc::clone(&window.browsers.connection))
        .saying(Arc::new(move |_, one| saying.lock().unwrap().push(one)));
    let login = LogIn {
        address: "https://shop.example.test/login".into(),
        user: None,
        password: Secret::new("correct horse battery staple".into()),
        keep: None,
        identity: None,
        suggested: false,
        form: None,
        start: None,
    };
    let refused = Driver::log_in(&again, &program, login);

    assert!(
        matches!(&refused, Err(Refused::LoginNotRun(why)) if why.contains("the person has taken this browser over")),
        "{refused:?}"
    );
    assert!(
        said.lock().unwrap().is_empty(),
        "the person drives it: no driver of purlis's or the agent's is said"
    );
}

#[test]
fn a_browser_view_is_told_its_pages_origin_alone_as_the_page_moves() {
    // #2300: what the view's chip names, its origin and nothing else of its address.
    let window = window();
    let program = window.browsers.open(&window.root).unwrap();
    let screen = window.started.started()[0].clone();
    let origins: Arc<Mutex<Vec<Option<String>>>> = Arc::default();
    let heard = Arc::clone(&origins);
    let drawn: Arc<Mutex<usize>> = Arc::default();
    let drawing = Arc::clone(&drawn);
    window
        .browsers
        .watch(
            &program,
            BrowserViewRole::Focused,
            Box::new(move |_, _| *drawing.lock().unwrap() += 1),
            Box::new(move |origin| heard.lock().unwrap().push(origin)),
            Box::new(|_| {}),
            Arc::new(|_| {}),
        )
        .unwrap();

    screen.shown().address = "http://localhost:5173/login?next=%2Fadmin".into();
    screen.makes(b"\xff\xd8 one");
    until("the first frame", || *drawn.lock().unwrap() == 1);
    screen.shown().address = "https://docs.example.test/a?token=s3cret".into();
    screen.makes(b"\xff\xd8 two");
    until("the second frame", || *drawn.lock().unwrap() == 2);

    assert_eq!(
        *origins.lock().unwrap(),
        [
            Some("http://localhost:5173".to_owned()),
            Some("https://docs.example.test".to_owned())
        ]
    );
}

#[test]
fn a_browser_view_is_told_what_its_page_is_with_no_user_in_its_address() {
    // #6938: the title after the site, the whole address in its tooltip, and the load state,
    // from the engine's record; what a host sends is held to what a view may draw.
    use purlis_session_protocol::browsing::{PageLoad, PageShown};
    let window = window();
    let program = window.browsers.open(&window.root).unwrap();
    let screen = window.started.started()[0].clone();
    let pages: Arc<Mutex<Vec<PageShown>>> = Arc::default();
    let heard = Arc::clone(&pages);
    window
        .browsers
        .watch(
            &program,
            BrowserViewRole::Focused,
            Box::new(|_, _| {}),
            Box::new(|_| {}),
            Box::new(move |page| heard.lock().unwrap().push(page)),
            Arc::new(|_| {}),
        )
        .unwrap();

    {
        let mut shown = screen.shown();
        shown.address = "https://ada:pw@docs.example.test/a?q=1".into();
        shown.title = "Docs\u{202e} home".into();
    }
    screen.makes(b"\xff\xd8 one");
    until("what the page is", || !pages.lock().unwrap().is_empty());
    screen.shown().load = PageLoad::Loading;
    screen.tells();
    until("its load", || pages.lock().unwrap().len() == 2);

    let pages = pages.lock().unwrap();
    assert_eq!(pages[0].address, "https://docs.example.test/a?q=1");
    assert_eq!(pages[0].title, "Docs home");
    assert_eq!(pages[0].load, PageLoad::Loaded);
    assert_eq!(pages[1].load, PageLoad::Loading);
    assert_eq!(
        crate::browsers::ShownPage::of(pages[1].clone()),
        crate::browsers::ShownPage {
            address: Some("https://docs.example.test/a?q=1".into()),
            title: Some("Docs home".into()),
            load: crate::browsers::PageLoadSaid::Loading,
            pages: Vec::new(),
            downloads: Vec::new(),
        }
    );
}

#[test]
fn a_browser_view_is_told_the_browsers_pages_and_which_is_current() {
    // #6989: as `browser_pages` lists them, each held to what a view may draw.
    use purlis_session_protocol::browsing::{ListedPage, PageShown};
    let window = window();
    let program = window.browsers.open(&window.root).unwrap();
    let screen = window.started.started()[0].clone();
    let pages: Arc<Mutex<Vec<PageShown>>> = Arc::default();
    let heard = Arc::clone(&pages);
    window
        .browsers
        .watch(
            &program,
            BrowserViewRole::Focused,
            Box::new(|_, _| {}),
            Box::new(|_| {}),
            Box::new(move |page| heard.lock().unwrap().push(page)),
            Arc::new(|_| {}),
        )
        .unwrap();

    screen.shown().pages = vec![
        ListedPage {
            id: "p1".into(),
            title: "Docs".into(),
            origin: "https://docs.example.test".into(),
            current: false,
        },
        ListedPage {
            id: "p2".into(),
            title: "Sign in\u{202e}".into(),
            origin: "https://id.example.test".into(),
            current: true,
        },
    ];
    screen.makes(b"\xff\xd8 one");
    until("its pages", || !pages.lock().unwrap().is_empty());

    let told = crate::browsers::ShownPage::of(pages.lock().unwrap()[0].clone());
    assert_eq!(
        told.pages,
        [
            crate::browsers::PageListed {
                id: "p1".into(),
                title: Some("Docs".into()),
                origin: Some("https://docs.example.test".into()),
                current: false,
            },
            crate::browsers::PageListed {
                id: "p2".into(),
                title: Some("Sign in".into()),
                origin: Some("https://id.example.test".into()),
                current: true,
            },
        ]
    );
}

#[test]
fn a_browser_view_is_told_the_browsers_downloads_and_how_far_each_came() {
    // #6990: as `browser_downloads` names them, never their file.
    use purlis_session_protocol::browsing::{DownloadShown, DownloadState, PageShown};
    let window = window();
    let program = window.browsers.open(&window.root).unwrap();
    let screen = window.started.started()[0].clone();
    let pages: Arc<Mutex<Vec<PageShown>>> = Arc::default();
    let heard = Arc::clone(&pages);
    window
        .browsers
        .watch(
            &program,
            BrowserViewRole::Focused,
            Box::new(|_, _| {}),
            Box::new(|_| {}),
            Box::new(move |page| heard.lock().unwrap().push(page)),
            Arc::new(|_| {}),
        )
        .unwrap();

    screen.shown().downloads = vec![DownloadShown {
        id: "d1".into(),
        name: "report.pdf".into(),
        state: DownloadState::TooLarge,
        received: 300,
        total: None,
    }];
    screen.makes(b"\xff\xd8 one");
    until("its downloads", || !pages.lock().unwrap().is_empty());

    let told = crate::browsers::ShownPage::of(pages.lock().unwrap()[0].clone());
    assert_eq!(
        told.downloads,
        [crate::browsers::DownloadListed {
            id: "d1".into(),
            name: "report.pdf".into(),
            state: crate::browsers::DownloadStateSaid::TooLarge,
            received: 300.0,
            total: None,
        }]
    );
}

/// A window whose host runs stand-in browsers, and whose links to pool `builds`'s runner reach a
/// runner whose browsers are stand-ins of their own (#2050).
struct WithARunner {
    window: Window,
    on_the_runner: StandInBrowsers,
    _store: tempfile::TempDir,
}

fn a_window_with_a_runner() -> WithARunner {
    let store = tempfile::tempdir().unwrap();
    let on_the_runner = StandInBrowsers::in_folder(store.path().join("runner-browsers"));
    // A runner keeps its projects where it keeps them (#2046).
    let runner = Hosting::running_with(ComposesNothing, StandIns::default())
        .with_browsers(on_the_runner.clone())
        .keeping_projects_in(store.path().join("projects"));
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let here_store = tempfile::tempdir().unwrap();
    let started = StandInBrowsers::in_folder(here_store.path().join("browsers"));
    let hosting =
        Hosting::running_with(ComposesNothing, StandIns::default()).with_browsers(started.clone());
    let connection =
        crate::hostedsessions::tests::in_memory_with_a_runner(hosting, runner, &runtime);
    let project = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(project.path()).unwrap();
    std::fs::write(root.join(purlis_core::plane::MANIFEST), "").unwrap();
    WithARunner {
        window: Window {
            browsers: WindowBrowsers::new(connection),
            started,
            root,
            _dirs: (here_store, project),
            _runtime: runtime,
        },
        on_the_runner,
        _store: store,
    }
}

#[test]
fn a_runner_chats_browser_starts_on_its_pools_runner_and_is_driven_there() {
    use crate::chatbrowsers::Driver;
    let with = a_window_with_a_runner();
    let window = &with.window;

    let program = window
        .browsers
        .start(
            &window.root,
            Some("builds"),
            purlis_session_protocol::browsing::BrowserReach::default(),
            None,
        )
        .expect("it starts on the runner");
    let browsed = window
        .browsers
        .act(
            &program,
            "c-1",
            purlis_session_protocol::browsing::Act::Pages,
            purlis_session_protocol::browsing::BrowserReach::default(),
        )
        .expect("its act reaches it there");

    assert!(browsed.settled);
    assert_eq!(with.on_the_runner.started().len(), 1, "on the runner");
    assert!(
        window.started.started().is_empty(),
        "and not on this machine"
    );
    assert_eq!(with.on_the_runner.started()[0].shown().acts.len(), 1);
    assert_eq!(window.browsers.pool_of(&program).as_deref(), Some("builds"));
}

#[test]
fn a_runner_browsers_view_says_its_pool_and_the_persons_input_reaches_it_there() {
    use crate::chatbrowsers::Driver;
    let with = a_window_with_a_runner();
    let window = &with.window;
    let program = window
        .browsers
        .start(
            &window.root,
            Some("builds"),
            purlis_session_protocol::browsing::BrowserReach::default(),
            None,
        )
        .unwrap();
    let screen = with.on_the_runner.started()[0].clone();

    let watching = window
        .browsers
        .watch(
            &program,
            BrowserViewRole::Focused,
            Box::new(|_, _| {}),
            Box::new(|_| {}),
            Box::new(|_| {}),
            Arc::new(|_| {}),
        )
        .expect("its view attaches on the runner");
    window.browsers.take_over(&program).unwrap();
    let typed = window
        .browsers
        .input(
            &program,
            BrowserInput::Key {
                aim: "p1:0".into(),
                action: KeyAct::Down,
                key: "a".into(),
                physical: "KeyA".into(),
                key_code: 65,
                modifiers: 0,
            },
        )
        .unwrap();

    assert_eq!(
        watching.pool.as_deref(),
        Some("builds"),
        "its chip names its pool"
    );
    assert_eq!(typed, InputOutcome::Taken);
    assert_eq!(screen.shown().inputs.len(), 1);
}

#[test]
fn a_runner_chats_browser_is_never_opened_from_a_kept_login() {
    use crate::chatbrowsers::Driver;
    let with = a_window_with_a_runner();
    let window = &with.window;

    window
        .browsers
        .start(
            &window.root,
            Some("builds"),
            purlis_session_protocol::browsing::BrowserReach::default(),
            Some(purlis_session_protocol::browsing::KeptLogin {
                form: None,
                profile: "claude".into(),
                persona: "steward".into(),
                login: "shop-login".into(),
                identity: "0123456789abcdef0123456789abcdef".into(),
                address: "https://shop.example.test/login".into(),
            }),
        )
        .expect("it starts, from no kept login");

    assert_eq!(with.on_the_runner.started()[0].shown().kept, None);
}

#[test]
fn typing_is_said_on_the_origin_of_the_page_and_the_log_holds_no_path_query_or_value() {
    // #2842: the person types on a page whose view was told where it is, and purlis logs in on
    // a page it answers with; the log names each page by its origin alone.
    use crate::chatbrowsers::Driver;
    use purlis_core::eventlog::browsing::{Said, Typist};
    use purlis_core::eventlog::{ArgsKey, Entry, Log, Recorder};
    use purlis_session_protocol::browsing::{Browsed, LogIn, PageSaid, Secret};

    let Window {
        browsers,
        started,
        root,
        _dirs,
        _runtime,
    } = window();
    let said: Arc<Mutex<Vec<Said>>> = Arc::default();
    let saying = Arc::clone(&said);
    let browsers = browsers.saying(Arc::new(move |_, one| saying.lock().unwrap().push(one)));
    let program = browsers.open(&root).unwrap();
    let screen = started.started()[0].clone();
    screen.shown().address = "https://shop.example.test/basket?item=42#pay".into();
    let origins: Arc<Mutex<Vec<Option<String>>>> = Arc::default();
    let heard = Arc::clone(&origins);
    browsers
        .watch(
            &program,
            BrowserViewRole::Focused,
            Box::new(|_, _| {}),
            Box::new(move |origin| heard.lock().unwrap().push(origin)),
            Box::new(|_| {}),
            Arc::new(|_| {}),
        )
        .unwrap();
    until("the view hears where its page is", || {
        screen.makes(b"frame");
        !origins.lock().unwrap().is_empty()
    });
    let aim = format!("p1:{}", screen.shown().document);
    browsers.take_over(&program).unwrap();
    let typed = browsers
        .input(
            &program,
            BrowserInput::Key {
                aim,
                action: KeyAct::Down,
                key: "h".into(),
                physical: "KeyH".into(),
                key_code: 72,
                modifiers: 0,
            },
        )
        .unwrap();
    assert_eq!(typed, InputOutcome::Taken);
    browsers.hand_back(&program).unwrap();
    screen.answers(Ok(Browsed {
        settled: true,
        page: Some(PageSaid {
            page: "p1".into(),
            address: "https://accounts.example.test:8443/welcome?session=s3cret".into(),
            title: "Welcome, Ada".into(),
            current: true,
        }),
        ..Browsed::default()
    }));
    let login = LogIn {
        address: "https://accounts.example.test:8443/login?next=%2Fbasket".into(),
        user: Some(Secret::new("ada@shop.example.test".into())),
        password: Secret::new("correct horse battery staple".into()),
        keep: None,
        identity: None,
        suggested: false,
        form: None,
        start: None,
    };
    Driver::log_in(&browsers, &program, login).unwrap();

    let said = said.lock().unwrap().clone();
    let typing: Vec<&Said> = said
        .iter()
        .filter(|one| matches!(one, Said::Typed { .. }))
        .collect();
    assert_eq!(
        typing,
        [
            &Said::Typed {
                browser: program.clone(),
                by: Typist::Person,
                origin: Some("https://shop.example.test".into()),
            },
            &Said::Typed {
                browser: program.clone(),
                by: Typist::Purlis,
                origin: Some("https://accounts.example.test:8443".into()),
            },
        ]
    );

    // Written and read back: no path, query, fragment, title or value is in the log.
    let log = tempfile::tempdir().unwrap();
    let mut recorder = Recorder::new(
        Log::open(log.path(), "01J9ZZDEVICE0000000000000").unwrap(),
        ArgsKey::open(log.path()).unwrap(),
    );
    for said in said {
        recorder
            .apply(Entry::Browser {
                plane: root.clone(),
                number: None,
                said,
            })
            .unwrap();
    }
    let written = std::fs::read_to_string(log.path().join(purlis_core::eventlog::FILE)).unwrap();
    assert!(
        written.contains("\"origin\":\"https://shop.example.test\""),
        "{written}"
    );
    for never in [
        "/basket",
        "item=42",
        "#pay",
        "/welcome",
        "session=s3cret",
        "/login",
        "next=",
        "Welcome, Ada",
        "ada@",
        "correct horse",
        "KeyH",
        "\"h\"",
    ] {
        assert!(
            !written.contains(never),
            "{never:?} is in the log: {written}"
        );
    }
}

#[test]
fn a_browsers_end_the_window_did_not_ask_for_is_said_crashed_and_one_it_asked_for_is_not() {
    // #2842: a chat's close and the kill switch are ends the window asked for; an engine that
    // ends by itself crashed.
    use crate::chatbrowsers::Driver;
    use purlis_core::eventlog::browsing::{Closer, Said};
    use purlis_session_protocol::session::Exit;

    let Window {
        browsers,
        started,
        root,
        _dirs,
        _runtime,
    } = window();
    let said: Arc<Mutex<Vec<Said>>> = Arc::default();
    let saying = Arc::clone(&said);
    let browsers = browsers.saying(Arc::new(move |_, one| saying.lock().unwrap().push(one)));
    let closed = browsers.open(&root).unwrap();
    let crashing = browsers.open(&root).unwrap();
    let stopped = browsers.open(&root).unwrap();
    let screens = started.started();

    Driver::close(&browsers, &closed).unwrap();
    screens[1].ends(Exit::Signal("SIGSEGV".into()));
    until("the crash is said", || {
        said.lock()
            .unwrap()
            .iter()
            .any(|one| matches!(one, Said::Crashed { .. }))
    });
    browsers.stop_every_browser();
    // Long enough for an end the host tells of to be said, were it said.
    std::thread::sleep(std::time::Duration::from_millis(300));

    let ends: Vec<Said> = said
        .lock()
        .unwrap()
        .iter()
        .filter(|one| !matches!(one, Said::Opened { .. }))
        .cloned()
        .collect();
    assert_eq!(
        ends,
        [
            Said::Crashed { browser: crashing },
            Said::Closed {
                browser: stopped,
                by: Closer::KillSwitch
            },
        ],
        "a close the window asked for is said by whoever asked it, never as a crash"
    );
}

/// **A chat that ran, or may have run, on a pool's runner without the sandbox ends the browsers
/// the window started there, and no browser starts there after** (D-2050-27, D-2050-28, #3702):
/// held untrusted by the window even where this machine keeps no record of its runners.
#[test]
fn a_chat_with_no_sandbox_on_a_pools_runner_ends_its_browsers_there_and_starts_none_after() {
    use crate::chatbrowsers::Driver;
    let with = a_window_with_a_runner();
    let window = &with.window;
    let program = window
        .browsers
        .start(
            &window.root,
            Some("builds"),
            purlis_session_protocol::browsing::BrowserReach::default(),
            None,
        )
        .expect("it starts on the runner");
    let told = Arc::new(Mutex::new(Vec::<String>::new()));
    window.browsers.connection.ending_browsers_with({
        let told = Arc::clone(&told);
        Arc::new(move |pool: &str| told.lock().unwrap().push(pool.to_owned()))
    });

    window
        .browsers
        .connection
        .to_a_pool("builds")
        .ran_unsandboxed(&purlis_core::runnertaint::Marked::now(
            purlis_core::runnertaint::Cause::Ran,
            None,
        ))
        .expect("nothing to keep on a machine that keeps no runners");

    assert_eq!(*told.lock().unwrap(), ["builds"], "its browsers are ended");
    assert_eq!(window.browsers.end_on("builds"), 1);
    assert_eq!(
        window.browsers.pool_of(&program),
        None,
        "ended and forgotten"
    );
    let refused = window
        .browsers
        .start(
            &window.root,
            Some("builds"),
            purlis_session_protocol::browsing::BrowserReach::default(),
            None,
        )
        .unwrap_err();
    assert!(
        format!("{refused:?}").contains("without the sandbox"),
        "{refused:?}"
    );
    // This machine's own browsers are not the runner's.
    assert!(
        window
            .browsers
            .start(
                &window.root,
                None,
                purlis_session_protocol::browsing::BrowserReach::default(),
                None,
            )
            .is_ok()
    );
}

/// #3297: the window holds a runner browser to the more of its pool's limits and the defaults,
/// so it draws what a runner before 1.49 sends (the defaults) and what one since sends (the
/// pool's), and nothing past both.
#[test]
fn the_window_holds_a_runner_browser_to_the_more_of_its_pools_limits_and_the_defaults() {
    use purlis_session_protocol::browsing::LinkFrames;
    let held = |frames, width| super::window_holds(LinkFrames { frames, width });
    assert_eq!(
        held(30, 1920),
        LinkFrames {
            frames: 30,
            width: 1920
        }
    );
    assert_eq!(held(5, 800), LinkFrames::DEFAULT);
    assert_eq!(
        held(10, 2560),
        LinkFrames {
            frames: 15,
            width: 2560
        }
    );
}

#[test]
fn a_host_before_fills_are_kept_out_is_sent_no_field_read_and_no_fill() {
    use purlis_session_protocol::session::{KNOWS_FILLS_KEPT_OUT, KNOWS_SECRET_FILL};
    use purlis_session_protocol::version::Version;
    let before = Version {
        major: 1,
        minor: KNOWS_FILLS_KEPT_OUT.minor - 1,
    };
    for version in [before, KNOWS_SECRET_FILL] {
        let refused = super::fills_secrets(version).expect_err("refused");
        assert!(refused.contains("too old to fill a secret"), "{refused}");
        assert!(refused.contains("nothing was filled"), "{refused}");
    }
    assert_eq!(super::fills_secrets(KNOWS_FILLS_KEPT_OUT), Ok(()));
}

/// #5272: no login goes to a host before 1.75, which would leave a declared login's site as it is.
#[test]
fn a_host_before_1_75_is_sent_no_login() {
    use purlis_session_protocol::session::KNOWS_CLEAN_LOGINS;
    use purlis_session_protocol::version::Version;
    let before = Version {
        minor: KNOWS_CLEAN_LOGINS.minor - 1,
        ..KNOWS_CLEAN_LOGINS
    };
    assert!(!super::starts_logins_clean(before));
    assert!(super::starts_logins_clean(KNOWS_CLEAN_LOGINS));
}

/// #5121: a host before 1.73 isn't asked whether a page asks to sign in.
#[test]
fn a_host_before_1_73_is_not_asked_whether_a_page_asks_to_sign_in() {
    use purlis_session_protocol::session::KNOWS_ASKS_TO_SIGN_IN;
    use purlis_session_protocol::version::Version;
    let before = Version {
        minor: KNOWS_ASKS_TO_SIGN_IN.minor - 1,
        ..KNOWS_ASKS_TO_SIGN_IN
    };
    assert!(!super::says_asks_to_sign_in(before));
    assert!(super::says_asks_to_sign_in(KNOWS_ASKS_TO_SIGN_IN));
}

/// **Browsers on a pool the person forgot end as the person's, stopped on the machine where it
/// answers** (#7187 item 6): `Forget it here` ends the window's links to the pool, and without
/// this its browsers were left to be recorded as crashes.
#[test]
fn a_forgotten_pools_browsers_are_stopped_there_and_said_closed_by_the_person_never_crashed() {
    use crate::chatbrowsers::Driver;
    use purlis_core::eventlog::browsing::{Closer, Said};

    let WithARunner {
        window:
            Window {
                browsers,
                root,
                _dirs,
                _runtime,
                ..
            },
        on_the_runner,
        _store,
    } = a_window_with_a_runner();
    let said: Arc<Mutex<Vec<Said>>> = Arc::default();
    let saying = Arc::clone(&said);
    let browsers = browsers.saying(Arc::new(move |_, one| saying.lock().unwrap().push(one)));
    let program = browsers
        .start(
            &root,
            Some("builds"),
            purlis_session_protocol::browsing::BrowserReach::default(),
            None,
        )
        .expect("it starts on the runner");
    let here = browsers.open(&root).unwrap();
    assert_eq!(on_the_runner.started().len(), 1);

    let ended = browsers.end_on_forgotten("builds");

    assert_eq!((ended.stopped, ended.left), (1, 0));
    assert_eq!(browsers.pool_of(&program), None, "forgotten with its pool");
    assert!(
        browsers.pool_of(&here).is_none() && browsers.started_in(&root, &here),
        "this machine's own browser is not the pool's"
    );
    std::thread::sleep(std::time::Duration::from_millis(300));
    let ends: Vec<Said> = said
        .lock()
        .unwrap()
        .iter()
        .filter(|one| !matches!(one, Said::Opened { .. }))
        .cloned()
        .collect();
    assert_eq!(
        ends,
        [Said::Closed {
            browser: program,
            by: Closer::Person
        }]
    );
}

/// **The person's close is logged only once the close has happened** (#7187 item 6): a browser
/// the machine did not answer for is said closed by no one, and is not marked as ending here.
#[test]
fn a_close_is_said_only_after_it_succeeds() {
    use purlis_core::eventlog::browsing::{Closer, Said};

    let Window {
        browsers,
        root,
        _dirs,
        _runtime,
        ..
    } = window();
    let said: Arc<Mutex<Vec<Said>>> = Arc::default();
    let saying = Arc::clone(&said);
    let browsers = browsers.saying(Arc::new(move |_, one| saying.lock().unwrap().push(one)));
    let program = browsers.open(&root).expect("it starts");
    let closed = |said: &Arc<Mutex<Vec<Said>>>| {
        said.lock()
            .unwrap()
            .iter()
            .filter(|one| matches!(one, Said::Closed { .. }))
            .count()
    };

    let failed = browsers.closing_then_saying(&program, Some(Closer::Person), |_| {
        Err("the machine did not answer".to_owned())
    });

    assert!(failed.is_err());
    assert_eq!(closed(&said), 0, "a close that failed is not said");
    assert!(
        !browsers.closing.lock().unwrap().contains(&program),
        "and the browser is not marked as ending here"
    );
    browsers
        .closing_then_saying(&program, Some(Closer::Person), |window| {
            window.close(&program)
        })
        .expect("closed");
    assert_eq!(closed(&said), 1, "said once, after it succeeded");
}

/// **Quitting purlis ends this machine's browsers and leaves a runner's running** (#7187 item 7,
/// ADR 0068 as amended 2026-11-19): a runner is its own device, so its browsers outlive a quit as
/// its chats do, and the window reattaches to them when it opens. The quit is what
/// `SessionHost::end` sends this machine's host, which ends every program it runs and stops;
/// the runner's host is told nothing.
#[test]
fn a_quit_ends_this_machines_browsers_and_leaves_a_runners_browser_running() {
    use purlis_session_protocol::session::{Answer, Command};

    let WithARunner {
        window:
            Window {
                browsers,
                root,
                _dirs,
                _runtime,
                ..
            },
        on_the_runner,
        _store,
    } = a_window_with_a_runner();
    let on_a_runner = crate::chatbrowsers::Driver::start(
        &browsers,
        &root,
        Some("builds"),
        purlis_session_protocol::browsing::BrowserReach::default(),
        None,
    )
    .expect("it starts on the runner");
    let here = browsers.open(&root).expect("and one on this machine");
    let running = |program: &str| {
        browsers
            .link_for(program)
            .ok()
            .and_then(|link| match link.call(Command::List) {
                Ok(Answer::Chats(listed)) => Some(
                    listed
                        .iter()
                        .any(|one| one.chat == program && one.state != "ended"),
                ),
                _ => None,
            })
    };
    assert_eq!(running(&on_a_runner), Some(true));
    assert_eq!(running(&here), Some(true));

    // What the app does at its quit to this machine's host.
    browsers
        .link()
        .expect("this machine's link")
        .quit_within(std::time::Duration::from_secs(5))
        .expect("the host answers the quit");

    assert_eq!(
        running(&on_a_runner),
        Some(true),
        "the runner's browser runs on past the quit"
    );
    assert_eq!(on_the_runner.started().len(), 1);
    assert_ne!(
        running(&here),
        Some(true),
        "this machine's browser ended with the quit"
    );
}

/// What the person is told of browsers a forgotten pool's machine did not answer for: they are
/// listed as left there, and said safely.
#[test]
fn browsers_left_on_a_forgotten_pools_machine_are_listed_as_left() {
    assert_eq!(crate::browsers::left_on_the_machine(0), None);
    let one = crate::browsers::left_on_the_machine(1).unwrap();
    assert!(
        one.contains("1 browser ") && one.contains("keeps running"),
        "{one}"
    );
    let two = crate::browsers::left_on_the_machine(2).unwrap();
    assert!(
        two.contains("2 browsers ") && two.contains("keep running"),
        "{two}"
    );
}

/// **Starts on different engines are not one queue** (#7187 item 8): the window-wide mutex is
/// gone, and an engine's own gate holds only that engine's starts one at a time.
#[test]
fn a_start_on_one_engine_waits_for_that_engines_count_alone() {
    let gates = super::StartGates::default();
    let (builds, same, other, this_machine) = (
        gates.of(Some("builds"), || "engine-a".into()),
        gates.of(Some("builds"), || "engine-a".into()),
        gates.of(Some("tests"), || "engine-b".into()),
        gates.of(None, || unreachable!("this machine's host names no engine")),
    );
    let mut waited = false;
    let counting = builds.turn(|| waited = true);
    assert!(!waited, "a free turn waits for nothing");
    assert!(
        same.turn.try_lock().is_err(),
        "the same engine's next start waits"
    );
    assert!(
        other.turn.try_lock().is_ok(),
        "another engine's start does not"
    );
    assert!(
        this_machine.turn.try_lock().is_ok(),
        "nor this machine's own host's"
    );
    drop(counting);
}

/// Two pools on one engine are one budget: the second pool's start waits for the first's count.
#[test]
fn two_pools_on_one_engine_share_one_gate() {
    let gates = super::StartGates::default();
    let first = gates.of(Some("builds"), || "engine-a".into());
    let second = gates.of(Some("tests"), || "engine-a".into());
    let slot = first.room_for_one_more(0, 1).expect("room");

    assert!(Arc::ptr_eq(&first, &second));
    assert!(
        second.room_for_one_more(0, 1).is_none(),
        "a start on the other pool counts the first's"
    );
    drop(slot);
}

/// The engine a pool is on is named from its records: a pool on another machine by the machine
/// and engine as pinned, a local pool by this machine's Docker, none by the pool itself.
#[test]
fn an_engine_is_named_from_the_pools_records() {
    assert_eq!(super::engine_of(None, "builds"), "pool builds");
    let nowhere = tempfile::tempdir().unwrap();
    assert_eq!(
        super::engine_of(Some(nowhere.path()), "builds"),
        "pool builds"
    );
}

/// A replaced link is the same runner: the gate is keyed by the engine, so its starts are still
/// counted against the one budget, and the last pool on an engine removed takes its gate with it.
#[test]
fn a_gate_outlives_its_link_and_goes_with_its_last_pool() {
    let gates = super::StartGates::default();
    let before = gates.of(Some("builds"), || "engine-a".into());
    let slot = before.room_for_one_more(0, 1).expect("room");

    // The link was replaced as it reconnected; the next start finds the same gate.
    let after = gates.of(Some("builds"), || "engine-a".into());
    assert!(
        after.room_for_one_more(0, 1).is_none(),
        "past the budget the first start is still counting"
    );
    drop(slot);
    assert!(after.room_for_one_more(0, 1).is_some());

    let gone = Arc::downgrade(&before);
    drop((before, after));
    gates.forget("builds");
    assert!(
        gone.upgrade().is_none(),
        "a removed pool's gate is not kept"
    );
}

/// A pool still on its engine keeps the gate when another pool on it goes.
#[test]
fn a_gate_stays_while_another_pool_is_on_its_engine() {
    let gates = super::StartGates::default();
    let first = gates.of(Some("builds"), || "engine-a".into());
    drop(gates.of(Some("tests"), || "engine-a".into()));
    let gate = Arc::downgrade(&first);
    drop(first);

    gates.forget("builds");

    assert!(gate.upgrade().is_some(), "tests is still on that engine");
}

/// A pool added again under its old name, on its old engine, while a start still holds the old
/// gate, finds that gate: the browsers it counts are not counted twice.
#[test]
fn a_pool_added_again_does_not_count_against_a_gate_a_start_still_holds() {
    let gates = super::StartGates::default();
    let old = gates.of(Some("builds"), || "engine-a".into());
    let slot = old.room_for_one_more(0, 1).expect("room");
    gates.forget("builds");

    let new = gates.of(Some("builds"), || "engine-a".into());

    assert!(Arc::ptr_eq(&old, &new), "the start is still on its way");
    assert!(
        new.room_for_one_more(0, 1).is_none(),
        "so the budget it holds is still counted"
    );
    drop(slot);
}

/// A start still holding the gate of a removed pool keeps it until the start has answered, and
/// then it is gone with the next look.
#[test]
fn a_removed_pools_gate_goes_once_its_last_start_has_answered() {
    let gates = super::StartGates::default();
    let old = gates.of(Some("builds"), || "engine-a".into());
    let slot = old.room_for_one_more(0, 1).expect("room");
    let weak = Arc::downgrade(&old);
    drop(old);
    gates.forget("builds");
    assert!(weak.upgrade().is_some());

    drop(slot);
    drop(gates.of(Some("tests"), || "engine-b".into()));

    assert!(weak.upgrade().is_none());
}

/// The turn is held for the count alone: a start that is on its way (a long engine download)
/// holds a slot of the budget, never the turn, so the next start counts at once and is refused
/// only where the budget is spent.
#[test]
fn a_start_on_its_way_holds_a_slot_and_not_the_turn() {
    let gates = super::StartGates::default();
    let gate = gates.of(Some("builds"), || "engine-a".into());
    let on_its_way = {
        let _counting = gate.turn(|| ());
        gate.room_for_one_more(1, 3).expect("room for the first")
    };

    let mut waited = false;
    let _counting = gate.turn(|| waited = true);
    assert!(
        !waited,
        "the next start did not wait for the first's download"
    );
    let second = gate.room_for_one_more(1, 3).expect("room for the second");
    assert!(
        gate.room_for_one_more(1, 3).is_none(),
        "one running and two on their way is the budget of 3"
    );
    drop((on_its_way, second));
    assert!(gate.room_for_one_more(1, 3).is_some());
}

/// A start that has to wait for another's turn says so (nothing silent), and its wait ends
/// as the turn is free.
#[test]
fn a_start_waiting_for_the_turn_says_so() {
    let gates = super::StartGates::default();
    let gate = gates.of(Some("builds"), || "engine-a".into());
    let counting = gate.turn(|| ());
    let waiting = {
        let gate = Arc::clone(&gate);
        std::thread::spawn(move || {
            let said = Mutex::new(false);
            let _turn = gate.turn(|| *said.lock().unwrap() = true);
            *said.lock().unwrap()
        })
    };
    std::thread::sleep(Duration::from_millis(100));
    drop(counting);

    assert!(waiting.join().unwrap(), "it said it was waiting");
}

/// **B1's view counts the redraw that says it is back** (#7955): a stream drawn again after a
/// drop says Reconnected with its first frame, before that frame is handed over, and a page
/// that does not change draws nothing after it. The fault suite's view, as B1 waits on it,
/// counts that frame.
#[test]
fn a_browser_views_redraw_counts_the_frame_that_said_it_is_back() {
    use crate::behaviour::a_view_of;

    let (window, pushes) = window_on_a_runner();
    let program = window.browsers.open(&window.root).unwrap();
    let screen = window.started.started()[0].clone();
    let view = a_view_of(&window.browsers, &program);
    pushes
        .send(Pushed::LinkDown {
            why: "the link to it ended".into(),
            key_changed: false,
            gone: false,
            refused: false,
            host_key_changed: false,
        })
        .unwrap();
    until("the view is said to be reconnecting", || {
        view.told_since_opened() == [Reconnection::Reconnecting]
    });

    // Its stream's first frame, the host's snapshot, and the page stays as it is.
    screen.makes(b"\xff\xd8 a page");
    // As B1 waits: every 20 ms, until the view is back.
    crate::behaviour::until_within(Duration::from_secs(10), "the view is back", || {
        view.told_since_opened()
            .ends_with(&[Reconnection::Reconnected])
    });

    until("the same browser draws again", || view.drew_again());
}

/// **B1's view does not count a frame from before the drop as the redraw** (#7979): a browser
/// that drew, lost its link and was told it is back, with no frame since, has not drawn again.
/// Without this, B1 would pass for a browser that never draws again.
#[test]
fn a_browser_view_told_it_is_back_with_no_frame_since_has_not_drawn_again() {
    use crate::behaviour::a_view_of;

    let (window, pushes) = window_on_a_runner();
    let program = window.browsers.open(&window.root).unwrap();
    let screen = window.started.started()[0].clone();
    let view = a_view_of(&window.browsers, &program);
    screen.makes(b"\xff\xd8 a page");
    until("the browser draws its page", || view.drew_a_frame());
    pushes
        .send(Pushed::LinkDown {
            why: "the link to it ended".into(),
            key_changed: false,
            gone: false,
            refused: false,
            host_key_changed: false,
        })
        .unwrap();
    until("the view is said to be reconnecting", || {
        view.told_since_opened() == [Reconnection::Reconnecting]
    });

    pushes.send(Pushed::LinkBack {}).unwrap();
    until("the view is back", || {
        view.told_since_opened() == [Reconnection::Reconnecting, Reconnection::Reconnected]
    });

    assert!(
        !view.drew_again(),
        "no frame came since it was told it is back"
    );
}

/// **A desktop host that routes every window link as its socket does** (`Routed`), relaying one
/// that asks `relay_to` to pool `builds`'s runner, whose browsers are stand-ins (#3380): each
/// window link gets a relay of its own, as in the app. Each [`Self::window`] is a window of its
/// own, named as the window keeps its name across restarts.
struct RelayedRunner {
    desktop: Hosting,
    on_the_runner: StandInBrowsers,
    config: tempfile::TempDir,
    root: std::path::PathBuf,
    _dirs: (tempfile::TempDir, tempfile::TempDir),
    runtime: tokio::runtime::Runtime,
}

/// A window on [`RelayedRunner`]'s desktop: its browsers, and what cuts each of its links.
struct RelayedWindow {
    browsers: WindowBrowsers,
    cuts: Arc<Mutex<Vec<tokio::task::AbortHandle>>>,
}

impl RelayedWindow {
    /// The window crashes: every link of its is cut, and nothing of it says goodbye.
    fn crashes(self) {
        for cut in self.cuts.lock().unwrap().iter() {
            cut.abort();
        }
        std::mem::forget(self.browsers);
    }
}

fn a_relayed_runner() -> RelayedRunner {
    let store = tempfile::tempdir().unwrap();
    let on_the_runner = StandInBrowsers::in_folder(store.path().join("runner-browsers"));
    let runner = Hosting::running_with(ComposesNothing, StandIns::default())
        .with_browsers(on_the_runner.clone())
        .keeping_projects_in(store.path().join("projects"));
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let desktop = runtime
        .block_on(async move { crate::hostedsessions::tests::a_desktop_relaying_to(runner) });
    let project = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(project.path()).unwrap();
    std::fs::write(root.join(purlis_core::plane::MANIFEST), "").unwrap();
    RelayedRunner {
        desktop,
        on_the_runner,
        config: tempfile::tempdir().unwrap(),
        root,
        _dirs: (store, project),
        runtime,
    }
}

/// A link to `desktop` routed as its socket routes it, over a line `cuts` can cut.
async fn a_cuttable_routed_link(
    desktop: Hosting,
    cuts: Arc<Mutex<Vec<tokio::task::AbortHandle>>>,
) -> Result<purlis_session_protocol::link::Link, String> {
    let (windows_end, near) = tokio::io::duplex(1 << 20);
    let (far, hosts_end) = tokio::io::duplex(1 << 20);
    let cut = tokio::spawn(async move {
        let (mut near, mut far) = (near, far);
        let _ = tokio::io::copy_bidirectional(&mut near, &mut far).await;
    })
    .abort_handle();
    cuts.lock().unwrap().push(cut);
    crate::hostedsessions::tests::a_bare_link_over(
        windows_end,
        hosts_end,
        purlis_host::Routed::new(desktop),
    )
    .await
}

impl RelayedRunner {
    /// A window of its own on the desktop, named as every window of this config is named.
    fn window(&self) -> RelayedWindow {
        use crate::hostedsessions::{Connection, HostLink};
        let cuts: Arc<Mutex<Vec<tokio::task::AbortHandle>>> = Arc::default();
        let handle = self.runtime.handle().clone();
        let link = {
            let (desktop, cuts) = (self.desktop.clone(), Arc::clone(&cuts));
            self.runtime
                .block_on(async move {
                    let link = a_cuttable_routed_link(desktop, cuts).await?;
                    HostLink::over(link, tokio::runtime::Handle::current(), || {}).await
                })
                .unwrap()
        };
        let dial: crate::hostedsessions::Dial = {
            let (desktop, cuts, handle) = (self.desktop.clone(), Arc::clone(&cuts), handle.clone());
            Arc::new(move |within, naming| {
                let (desktop, cuts) = (desktop.clone(), Arc::clone(&cuts));
                crate::hostedsessions::open_within(&handle, within, async move {
                    let link = a_cuttable_routed_link(desktop, cuts).await?;
                    HostLink::over_named(link, tokio::runtime::Handle::current(), || {}, naming)
                        .await
                })
            })
        };
        let relayed: crate::hostedsessions::RelayedDial = {
            let (desktop, cuts) = (self.desktop.clone(), Arc::clone(&cuts));
            Arc::new(move |within, naming, pool: &str| {
                let (desktop, cuts, pool) = (desktop.clone(), Arc::clone(&cuts), pool.to_owned());
                crate::hostedsessions::open_within(&handle, within, async move {
                    let link = a_cuttable_routed_link(desktop, cuts).await?;
                    HostLink::over_relayed(
                        link,
                        tokio::runtime::Handle::current(),
                        || {},
                        naming,
                        Some(&pool),
                    )
                    .await
                })
            })
        };
        let connection = Arc::new(Connection::default());
        connection.naming_in(self.config.path().to_path_buf());
        connection.ready_relaying(Arc::new(link), dial, relayed);
        RelayedWindow {
            browsers: WindowBrowsers::new(connection),
            cuts,
        }
    }

    /// A browser of the project's on pool `builds`'s runner, started by `window`.
    fn a_runner_browser(&self, window: &RelayedWindow) -> String {
        use crate::chatbrowsers::Driver;
        window
            .browsers
            .start(
                &self.root,
                Some("builds"),
                purlis_session_protocol::browsing::BrowserReach::default(),
                None,
            )
            .expect("it starts on the runner")
    }

    /// The browsers the runner answers `window`'s link of the project there, as its host
    /// relays them.
    fn on_the_runner_now(
        &self,
        window: &RelayedWindow,
    ) -> Vec<purlis_session_protocol::session::HeldProgram> {
        use purlis_session_protocol::session::{Answer, Command, ProgramKind};
        let project = purlis_core::scaffold::planefile::id_to_hold_by(&self.root).unwrap();
        let link = window
            .browsers
            .connection
            .to_a_pool("builds")
            .of_project(&self.root, Duration::from_secs(5))
            .unwrap();
        let _ = link.call(Command::HoldProject {
            project: project.clone(),
            project_path: String::new(),
        });
        match link.call(Command::ProgramsOf { project }).unwrap() {
            Answer::Programs(programs) => programs
                .into_iter()
                .filter(|program| program.kind == ProgramKind::Browser)
                .collect(),
            other => panic!("{other:?}"),
        }
    }
}

/// #3380: a runner browser's note goes to the desktop's host, which relays it, and the window
/// that comes back after a crash reads it there, on a link a new relay carries.
#[test]
fn a_runner_browsers_note_is_read_back_by_the_window_that_comes_back_after_a_crash() {
    use crate::chatbrowsers::{Note, Owner};
    let hosts = a_relayed_runner();
    let first = hosts.window();
    let program = hosts.a_runner_browser(&first);
    let note = Note::of(Owner::Theirs);
    first.browsers.note(&hosts.root, &program, &note);
    until("the first window's link reads the note back", || {
        hosts
            .on_the_runner_now(&first)
            .iter()
            .any(|left| Note::read(left.note.as_ref()) == Some(note.clone()))
    });

    first.crashes();
    let back = hosts.window();

    let left = hosts.on_the_runner_now(&back);
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].program, program);
    assert_eq!(Note::read(left[0].note.as_ref()), Some(note));
}

/// #3380: a browser on a runner, left by the window before a crash, is taken back on its pool
/// and driven there.
#[test]
fn a_runner_browser_left_from_before_a_crash_is_taken_back_on_its_pool() {
    use crate::chatbrowsers::Driver;
    let hosts = a_relayed_runner();
    let first = hosts.window();
    let program = hosts.a_runner_browser(&first);
    first.crashes();
    let back = hosts.window();
    let _ = hosts.on_the_runner_now(&back);

    back.browsers
        .taken_back(&hosts.root, Some("builds"), None, &program);
    let browsed = back.browsers.act(
        &program,
        "c-2",
        purlis_session_protocol::browsing::Act::Pages,
        purlis_session_protocol::browsing::BrowserReach::default(),
    );

    assert_eq!(back.browsers.pool_of(&program).as_deref(), Some("builds"));
    assert!(browsed.expect("its act reaches it on the runner").settled);
    assert_eq!(hosts.on_the_runner.started()[0].shown().acts.len(), 1);
}

/// #4434: after a crash, a browser on a runner that nothing takes back is ended there: none
/// runs on with no row or tab.
#[test]
fn a_runner_browser_nothing_takes_back_after_a_crash_is_ended_on_its_runner() {
    use crate::chatbrowsers::{AsPersona, Back, ChatBrowsers, Driver};
    let hosts = a_relayed_runner();
    let first = hosts.window();
    hosts.a_runner_browser(&first);
    first.crashes();
    let back = hosts.window();
    let left = hosts.on_the_runner_now(&back);
    assert_eq!(left.len(), 1);
    let browsers = Arc::new(back.browsers);
    let driver: Arc<dyn Driver> = browsers.clone();

    crate::chatbrowsers::take_back_from(
        left.into_iter()
            .map(|browser| crate::host::LeftBrowser {
                pool: Some("builds".into()),
                runner: None,
                listed_on: None,
                browser,
            })
            .collect(),
        &Back {
            open: &|_| None,
            as_persona: &|_| AsPersona::default(),
            may_log_in: &|_, _| Ok(()),
        },
        &ChatBrowsers::default(),
        Some(&driver),
        &hosts.root,
    );

    let again = RelayedWindow {
        browsers: WindowBrowsers::new(Arc::clone(&browsers.connection)),
        cuts: Arc::default(),
    };
    assert!(
        hosts.on_the_runner_now(&again).is_empty(),
        "it no longer runs on the runner"
    );
}

/// A project open in a window that keeps every fact Usage data is told, but for the milestones:
/// the window's browsers are rooted in `window`'s folder.
fn a_project_telling(
    window: &Window,
) -> (
    crate::planes::Planes,
    Arc<crate::planes::Held>,
    Arc<Mutex<Vec<purlis_core::usagedata::Fact>>>,
) {
    use purlis_core::usagedata::Fact;
    let told: Arc<Mutex<Vec<Fact>>> = Arc::default();
    let telling = Arc::clone(&told);
    let planes = crate::planes::Planes::telling(Arc::new(|_| {}), crate::Shipped::default(), None)
        .telling_usage_data(Arc::new(move |fact| {
            if !matches!(fact, Fact::Milestone { .. }) {
                telling.lock().unwrap().push(fact);
            }
        }));
    let held = planes.held(&planes.open(&window.root)).expect("held");
    (planes, held, told)
}

/// #11042: opening a browser and sending it to an address each tell Usage data of it.
#[test]
fn a_browser_the_person_opens_or_sends_somewhere_is_their_use_of_it() {
    use purlis_core::usagedata::{Fact, Feature, used};
    use purlis_session_protocol::browsing::Browsed;

    let window = window();
    let (_planes, held, told) = a_project_telling(&window);
    let take = || std::mem::take(&mut *told.lock().unwrap());

    let program = crate::browsers::opened_for_the_person(&held, &window.browsers).unwrap();
    let theirs = [Fact::PersonActed, used(Feature::Browser, &program)];
    assert_eq!(take(), theirs);

    let send = |address: &str| {
        crate::browsers::sent_for_the_person(
            &held,
            &window.browsers,
            program.clone(),
            address,
            None,
            &[],
        )
    };
    // An address purlis does not send a browser to, and a site held back to ask about: the
    // browser went nowhere.
    assert!(send("file:///etc/hosts").is_err());
    let screen = window.started.started()[0].clone();
    screen.answers(Ok(Browsed::default()));
    screen.answers(Ok(Browsed {
        settled: true,
        asked: vec!["example.com:443".into()],
        ..Default::default()
    }));
    let held_back = send("https://example.com/").unwrap();
    assert!(
        matches!(held_back, crate::browsers::Went::Asks { .. }),
        "{held_back:?}"
    );
    assert_eq!(take(), []);

    let went = send("https://example.com/").unwrap();
    assert!(
        matches!(went, crate::browsers::Went::Went { .. }),
        "{went:?}"
    );
    assert_eq!(take(), theirs);
}
