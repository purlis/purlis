// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A login purlis performs (#2016), against the stand-in engine: its frames page plays the
//! login form, its "Secret word" field the password field, and its line "You typed open sesame
//! just now" a page that echoes what was typed, as a show-password toggle does. In the page's
//! own world its scripts hide the form: only a script run in purlis's own world finds it (#2613).

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::json;

use super::super::fill::GUARD_FIELD;
use super::super::login::{
    CLEAR_FIELD, FIELD_HAS_FOCUS, FIELD_LENGTH, FOCUS_FIELD, NAME_FIELD, PASSWORD_FIELD,
    SAYS_IT_IS_A_NAME, origin_of,
};
use super::{Engine, browser_with, id, limits, snapshot};
use crate::WebAddress;
use crate::drive::{Call, Content, Driver, Hold, Limits, Login, Refusal};

/// What the stand-in's frames page holds once purlis filled the password: the field's own tree
/// reads bullets, as Chrome's does for a password field, and the page echoes the value.
const FILLED: &str = "open sesame";
const BULLETS: &str = "•••••••••••";

/// The frames page's address, and its origin.
const ADDRESS: &str = "http://fixture.test/frames.html";
const ORIGIN: &str = "http://fixture.test";

/// Where a site that signs in on another host sends the browser back to (#4995).
const BACK: &str = "http://app.fixture.test/home";

fn quick() -> Limits {
    Limits {
        login_within: Duration::from_millis(600),
        ..limits()
    }
}

/// A holder that binds, and is told nothing.
fn holds() -> Arc<dyn Hold> {
    Arc::new(|| -> Result<(), String> { Ok(()) })
}

fn login_at(origin: &str) -> Login {
    Login {
        address: WebAddress::parse(ADDRESS).unwrap(),
        origin: origin.to_owned(),
        user: None,
        password: FILLED.to_owned().into(),
        only_if_asked: false,
        suggested: false,
        clean_already: true,
        back_to: None,
    }
}

/// The frames page as a login form: the "Secret word" field (backend 21) is the password
/// field, and reads bullets. `submitted` is set by an Enter, and with `goes`, the field goes.
/// The page purlis opens for the login (`PAGE-2`) shows it once it is sent to its address.
fn as_a_login_form(engine: &Arc<Engine>, goes: bool) -> Arc<AtomicBool> {
    as_a_login_form_that(engine, goes, Twist::None)
}

/// What a login form does to purlis's fill, in a test that says so.
#[derive(Clone, Copy, PartialEq)]
enum Twist {
    None,
    /// The page loads another document as purlis types.
    Moves,
    /// The field keeps less than was typed into it.
    Shortens,
    /// The field cannot be asked whether it has the focus.
    Unread,
    /// The field's own document is on another origin, while the engine's record of the page
    /// is unchanged.
    OtherOrigin,
    /// The page asks for no password at all: signed in already.
    AsksNothing,
    /// The page shows a plain text field and no password: a search box, say.
    PlainField,
    /// The engine makes no world of purlis's own in the page.
    NoWorld,
    /// purlis's world in the page ends once the field is found, before it is filled.
    WorldGone,
    /// As purlis clears what it filled, its world's number comes to name the page's own world,
    /// with no word of it yet: as when the page moves to another process.
    WorldReused,
    /// Submitted, the form sends the browser back to the site's own page on another origin, as
    /// a site that signs in on another host does (#4995).
    GoesBack,
    /// The field can't be given the stops that keep its value from a copy or a drag (#5121).
    Unguarded,
    /// Another page opens a page of its own as purlis's opens (#5121).
    PopupAsItOpens,
    /// The login's page lands on another origin, asking for nothing there (#5121).
    LandsElsewhere,
    /// Its sites' cookies are in the browser, with those of others (#5121).
    HoldsCookies,
    /// Those cookies don't go when they're deleted (#5121).
    CookiesStay,
    /// Its service workers can't be cleared (#5121).
    WorkersStay,
    /// Another page shows the login's site once it's cleared (#5272).
    PageComesBack,
    /// A page won't hold still (#5272).
    WontHoldStill,
    /// A page opens as the clean load begins (#5272).
    PopupOnCleanLoad,
    /// The login's page opens a window it can reach, on the login's site, as it loads.
    OpensOnItsSite,
    /// The login's page opens a window it can reach, on another site, as it loads, and loads
    /// another document once its form is sent.
    OpensElsewhere,
}

/// [`as_a_login_form`], with `twist`.
fn as_a_login_form_that(engine: &Arc<Engine>, goes: bool, twist: Twist) -> Arc<AtomicBool> {
    {
        let mut model = super::super::lock(&engine.model);
        let nodes = model.ax.get_mut("PAGE-1").unwrap().as_array_mut().unwrap();
        for node in nodes.iter_mut() {
            match node["nodeId"].as_str() {
                Some("12") => node["value"] = json!({ "type": "string", "value": BULLETS }),
                Some("13") => node["name"] = json!({ "type": "computedString", "value": BULLETS }),
                _ => {}
            }
        }
        let login = model.ax["PAGE-1"].clone();
        model.ax.insert("PAGE-2".into(), login.clone());
        // The tab a clean load opens.
        model.ax.insert("PAGE-3".into(), login);
    }
    let submitted = Arc::new(AtomicBool::new(false));
    let seen = Arc::clone(&submitted);
    let typed = Arc::new(AtomicUsize::new(0));
    let reused = AtomicBool::new(false);
    let loads = AtomicUsize::new(0);
    let navigated = |engine: &Engine, session: &str, loader: &str, url: &str| {
        let frame = session.trim_start_matches("S-");
        engine.emit(
            "Page.frameNavigated",
            json!({ "frame": { "id": frame, "loaderId": loader, "url": url, "name": "" } }),
            Some(session),
        );
    };
    engine.on(move |sent, engine| {
        let p = &sent.params;
        let on = sent.session.as_deref().unwrap_or_default();
        match sent.method.as_str() {
            "Page.navigate" => {
                if twist == Twist::PopupAsItOpens {
                    engine.emit(
                        "Target.targetCreated",
                        json!({"targetInfo":{"targetId":"PAGE-7","type":"page","title":"A popup","url":ADDRESS,"attached":false,"openerId":"PAGE-1"}}),
                        None,
                    );
                    std::thread::sleep(Duration::from_millis(100));
                }
                let opens = match twist {
                    Twist::OpensOnItsSite => Some("http://fixture.test/more.html"),
                    Twist::OpensElsewhere => Some("http://other.test/more.html"),
                    _ => None,
                };
                if let Some(url) = opens
                    && on == "S-PAGE-2"
                {
                    engine.emit(
                        "Target.targetCreated",
                        json!({"targetInfo":{"targetId":"PAGE-8","type":"page","title":"A window","url":url,"attached":false,"openerId":"PAGE-2","canAccessOpener":true}}),
                        None,
                    );
                    std::thread::sleep(Duration::from_millis(100));
                }
                let lands = if twist == Twist::LandsElsewhere {
                    "http://elsewhere.test/"
                } else {
                    p["url"].as_str().unwrap_or_default()
                };
                let loader = format!("LOADER-LOGIN-{}", loads.fetch_add(1, Ordering::SeqCst));
                navigated(engine, on, &loader, lands);
                Some(Ok(json!({ "frameId": on.trim_start_matches("S-"), "loaderId": loader })))
            }
            "Network.setCacheDisabled"
                if twist == Twist::PageComesBack && p["cacheDisabled"] == true =>
            {
                navigated(engine, "S-PAGE-1", "LOADER-COMES-BACK", ADDRESS);
                std::thread::sleep(Duration::from_millis(50));
                Some(Ok(json!({})))
            }
            "Network.setCacheDisabled"
                if twist == Twist::PopupOnCleanLoad && p["cacheDisabled"] == true =>
            {
                engine.emit(
                    "Target.targetCreated",
                    json!({"targetInfo":{"targetId":"PAGE-7","type":"page","title":"A popup","url":"http://elsewhere.test/","attached":false,"openerId":"PAGE-1"}}),
                    None,
                );
                std::thread::sleep(Duration::from_millis(100));
                Some(Ok(json!({})))
            }
            "Page.setWebLifecycleState" if twist == Twist::WontHoldStill => {
                Some(Err(crate::cdp::CallError::Engine {
                    code: -32000,
                    message: "not now".into(),
                }))
            }
            "Storage.getCookies" if matches!(twist, Twist::HoldsCookies | Twist::CookiesStay) => {
                let deleted = engine.sent("Network.deleteCookies").len();
                Some(Ok(if deleted > 0 && twist == Twist::HoldsCookies {
                    json!({ "cookies": [{ "name": "other", "domain": "other.test", "path": "/" }] })
                } else {
                    json!({ "cookies": [
                        { "name": "own", "domain": "fixture.test", "path": "/deep" },
                        { "name": "parent", "domain": ".fixture.test", "path": "/" },
                        { "name": "under", "domain": "under.fixture.test", "path": "/" },
                        { "name": "other", "domain": "other.test", "path": "/" }
                    ] })
                }))
            }
            "Storage.clearDataForOrigin" if twist == Twist::WorkersStay => {
                Some(Err(crate::cdp::CallError::Engine {
                    code: -32000,
                    message: "not now".into(),
                }))
            }
            "Input.insertText" => {
                let text = p["text"].as_str().unwrap_or_default();
                typed.store(text.encode_utf16().count(), Ordering::SeqCst);
                if twist == Twist::Moves {
                    navigated(engine, on, "LOADER-ELSEWHERE", ADDRESS);
                    std::thread::sleep(Duration::from_millis(50));
                }
                Some(Ok(json!({})))
            }
            "Runtime.callFunctionOn"
                if p["functionDeclaration"] == GUARD_FIELD && twist == Twist::Unguarded =>
            {
                Some(Err(crate::cdp::CallError::Engine {
                    code: -32000,
                    message: "Cannot find context with specified id".into(),
                }))
            }
            "Runtime.callFunctionOn" if p["functionDeclaration"] == FIELD_HAS_FOCUS => {
                Some(if twist == Twist::Unread {
                    Err(crate::cdp::CallError::Engine {
                        code: -32000,
                        message: "Cannot find context with specified id".into(),
                    })
                } else {
                    // The field's document is on the origin it is asked about; a function that
                    // asks about none checks none.
                    let own = if twist == Twist::OtherOrigin { "http://other.test" } else { ORIGIN };
                    let asked = p["arguments"][0]["value"].as_str();
                    let holds = asked.is_none_or(|asked| asked == own);
                    Ok(json!({ "result": { "type": "boolean", "value": holds } }))
                })
            }
            "Runtime.callFunctionOn" if p["functionDeclaration"] == FIELD_LENGTH => {
                let held = typed.load(Ordering::SeqCst);
                let held = if twist == Twist::Shortens { held - 1 } else { held };
                Some(Ok(json!({ "result": { "type": "number", "value": held } })))
            }
            "DOM.resolveNode"
                if twist == Twist::WorldReused && !reused.swap(true, Ordering::SeqCst) =>
            {
                engine.worlds_reused_by_the_page();
                None
            }
            "Page.createIsolatedWorld" if twist == Twist::NoWorld => {
                Some(Err(crate::cdp::CallError::Engine {
                    code: -32000,
                    message: "No frame for given id found".into(),
                }))
            }
            "Runtime.callFunctionOn"
                if p["functionDeclaration"] == FOCUS_FIELD && twist == Twist::WorldGone =>
            {
                Some(Err(crate::cdp::CallError::Engine {
                    code: -32000,
                    message: "Cannot find context with specified id".into(),
                }))
            }
            // The page's own world finds no field: the page redefined what finding one uses.
            "Runtime.evaluate"
                if (p["expression"] == PASSWORD_FIELD || p["expression"] == NAME_FIELD)
                    && !matches!(engine.by_unique(&p["uniqueContextId"], sent.session.as_deref()), Ok(Some(_))) =>
            {
                Some(engine.by_unique(&p["uniqueContextId"], sent.session.as_deref()).map(|_| {
                    json!({ "result": { "type": "object", "subtype": "null", "value": null } })
                }))
            }
            "Runtime.evaluate" if p["expression"] == SAYS_IT_IS_A_NAME => Some(Ok(
                json!({ "result": { "type": "object", "subtype": "null", "value": null } }),
            )),
            "Runtime.evaluate"
                if twist == Twist::PlainField && p["expression"] == NAME_FIELD =>
            {
                Some(Ok(
                    json!({ "result": { "type": "object", "subtype": "node", "objectId": "NAME-1" } }),
                ))
            }
            "Runtime.evaluate" if p["expression"] == PASSWORD_FIELD => {
                Some(Ok(if matches!(twist, Twist::AsksNothing | Twist::PlainField | Twist::LandsElsewhere)
                    || (goes && seen.load(Ordering::SeqCst))
                {
                    json!({ "result": { "type": "object", "subtype": "null", "value": null } })
                } else {
                    json!({ "result": { "type": "object", "subtype": "node", "objectId": "PASSWORD-1" } })
                }))
            }
            "Runtime.evaluate" if p["expression"] == NAME_FIELD => Some(Ok(
                json!({ "result": { "type": "object", "subtype": "null", "value": null } }),
            )),
            "DOM.describeNode" if p["objectId"] == "PASSWORD-1" => {
                Some(Ok(json!({ "node": { "backendNodeId": 21 } })))
            }
            "DOM.describeNode" if p["objectId"] == "NAME-1" => {
                Some(Ok(json!({ "node": { "backendNodeId": 22 } })))
            }
            "Input.dispatchKeyEvent" if p["key"] == "Enter" && p["type"] == "keyDown" => {
                seen.store(true, Ordering::SeqCst);
                if twist == Twist::GoesBack {
                    navigated(engine, on, "LOADER-BACK", BACK);
                }
                if twist == Twist::OpensElsewhere {
                    navigated(engine, on, "LOADER-SENT", "http://fixture.test/account.html");
                }
                Some(Ok(json!({})))
            }
            _ => None,
        }
    });
    submitted
}

/// How a login ended, in words fixed in this file: what a login answers may carry what its page
/// showed, so a failing test names only the kind of answer, never its words.
fn ended_as<T>(outcome: &Result<T, Refusal>) -> &'static str {
    match outcome {
        Ok(_) => "it answered",
        Err(Refusal::NotLoggedIn(_)) => "not logged in",
        Err(Refusal::NoFormOnCleanLoad(_)) => "no form on the clean load",
        Err(Refusal::Interrupted) => "cut",
        Err(Refusal::PersonDriving) => "the person drives",
        Err(Refusal::PurlisDriving) => "another login runs",
        Err(Refusal::Ended) => "the browser ended",
        Err(_) => "another refusal",
    }
}

fn inserted(engine: &Engine) -> Vec<String> {
    engine
        .sent("Input.insertText")
        .iter()
        .map(|sent| sent.params["text"].as_str().unwrap_or_default().to_owned())
        .collect()
}

#[test]
fn a_login_fills_the_declared_origin_and_its_value_is_in_no_later_answer() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form(&engine, true);
    let bound = Arc::new(AtomicUsize::new(0));
    let filled_before_bound = Arc::new(Mutex::new(None));
    let ended = {
        let (bound, before, engine) = (
            Arc::clone(&bound),
            Arc::clone(&filled_before_bound),
            Arc::clone(&engine),
        );
        browser
            .log_in(
                &login_at(ORIGIN),
                Arc::new(move || -> Result<(), String> {
                    bound.fetch_add(1, Ordering::SeqCst);
                    *before.lock().unwrap() = Some(inserted(&engine).len());
                    Ok(())
                }),
            )
            .unwrap()
    };
    let answer = ended.outcome.unwrap();
    assert_eq!(
        answer.note.as_deref(),
        Some(
            "the password field is gone from http://fixture.test since purlis submitted the login"
        )
    );
    assert_eq!(ended.driver, Driver::Agent);
    assert_eq!(browser.driver(), Driver::Agent);
    assert_eq!(browser.epoch(), ended.epoch);
    // The declared address, then the value, once, into the field; the reach held to the origin
    // before any value went in.
    assert!(
        engine
            .sent("Page.navigate")
            .iter()
            .any(|sent| sent.params["url"] == ADDRESS)
    );
    assert_eq!(inserted(&engine), vec![FILLED.to_owned()]);
    assert_eq!(bound.load(Ordering::SeqCst), 1);
    assert_eq!(*filled_before_bound.lock().unwrap(), Some(0));
    // Neither the field nor the page's echo of the value shows it to the agent: the value
    // itself is kept out, not the bullets the field's tree reads.
    let text = snapshot(&browser, 1);
    assert!(!text.to_lowercase().contains(FILLED), "{text}");
    let found = browser
        .call(
            &id(2),
            Call::Find {
                page: None,
                text: Some("sesame".into()),
                role: None,
                within: None,
            },
        )
        .unwrap();
    match found.content {
        Content::Text(text) => assert!(!text.to_lowercase().contains(FILLED), "{text}"),
        other => panic!("a find is text: {other:?}"),
    }
}

#[test]
fn a_login_with_a_password_too_short_to_be_kept_out_is_refused_and_nothing_is_sent_to_the_page() {
    for (user, password) in [(None, "ab"), (Some("me"), "ab")] {
        let (browser, engine) = browser_with(quick());
        as_a_login_form(&engine, true);
        let login = Login {
            user: user.map(|user: &str| user.to_owned().into()),
            password: password.to_owned().into(),
            ..login_at(ORIGIN)
        };
        let methods = [
            "Target.createTarget",
            "Page.navigate",
            "Input.insertText",
            "Runtime.callFunctionOn",
        ];
        let before: Vec<usize> = methods.iter().map(|m| engine.sent(m).len()).collect();
        let epoch = browser.epoch();
        let refused = browser.log_in(&login, holds());
        match refused {
            Err(Refusal::NotLoggedIn(why)) => {
                assert!(why.contains("shorter than 3 characters"), "{why}");
                assert!(why.contains("nothing was filled"), "{why}");
            }
            other => panic!("refused otherwise: {}", ended_as(&other)),
        }
        assert_eq!(browser.epoch(), epoch, "the agent keeps the browser");
        for (method, before) in methods.iter().zip(before) {
            assert_eq!(engine.sent(method).len(), before, "{method} was sent");
        }
    }
}

/// A chat chose this page and these keys (#4595): a key it named as the user name is typed into
/// no field that's only text, where a page would show it, send it or keep it.
#[test]
fn what_a_login_goes_in_with_is_what_a_fields_origin_is_held_to() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form(&engine, true);
    let login = login_at("http://fixture.test");
    let _ = browser.log_in(&login, holds());
    let state = super::super::super::lock(&browser.inner.state);
    assert!(crate::drive::scrub::Scrub::of(&state.filled).holds(login.password.as_str()));
}

#[test]
fn a_login_a_chat_chose_fills_no_plain_field() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form_that(&engine, true, Twist::PlainField);
    let login = Login {
        user: Some("named-as-a-user".to_owned().into()),
        suggested: true,
        ..login_at(ORIGIN)
    };
    let ended = browser.log_in(&login, holds()).unwrap();
    match ended.outcome {
        Err(Refusal::NotLoggedIn(why)) => {
            assert!(why.contains("says it's for a user name"), "{why}");
        }
        other => panic!("refused otherwise: {}", ended_as(&other)),
    }
    assert!(inserted(&engine).is_empty());
}

#[test]
fn a_page_on_another_origin_has_nothing_filled_and_the_browser_is_not_bound() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form(&engine, true);
    let bound = Arc::new(AtomicUsize::new(0));
    let ended = {
        let bound = Arc::clone(&bound);
        browser
            .log_in(
                &login_at("https://shop.example.test"),
                Arc::new(move || -> Result<(), String> {
                    bound.fetch_add(1, Ordering::SeqCst);
                    Ok(())
                }),
            )
            .unwrap()
    };
    match ended.outcome {
        Err(Refusal::NotLoggedIn(why)) => assert!(
            why.contains("not on https://shop.example.test, so nothing was filled"),
            "{why}"
        ),
        other => panic!("refused otherwise: {}", ended_as(&other)),
    }
    assert!(inserted(&engine).is_empty());
    assert_eq!(bound.load(Ordering::SeqCst), 0);
    assert_eq!(browser.driver(), Driver::Agent);
}

#[test]
fn a_browser_that_cannot_be_held_to_the_origin_has_nothing_filled() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form(&engine, true);
    let ended = browser
        .log_in(
            &login_at(ORIGIN),
            Arc::new(|| -> Result<(), String> { Err("its proxy is gone".to_owned()) }),
        )
        .unwrap();
    match ended.outcome {
        Err(Refusal::NotLoggedIn(why)) => assert!(why.contains("nothing was filled"), "{why}"),
        other => panic!("refused otherwise: {}", ended_as(&other)),
    }
    assert!(inserted(&engine).is_empty());
}

#[test]
fn a_login_that_does_not_go_through_clears_what_it_filled_and_still_keeps_it_out() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form(&engine, false);
    let ended = browser.log_in(&login_at(ORIGIN), holds()).unwrap();
    match ended.outcome {
        Err(Refusal::NotLoggedIn(why)) => {
            assert!(
                why.contains("did not go through: http://fixture.test still asks"),
                "{why}"
            );
            assert!(!why.contains(FILLED), "{why}");
        }
        other => panic!("refused otherwise: {}", ended_as(&other)),
    }
    let cleared = engine
        .sent("Runtime.callFunctionOn")
        .iter()
        .filter(|sent| sent.params["functionDeclaration"] == CLEAR_FIELD)
        .count();
    assert_eq!(cleared, 1);
    assert!(
        engine
            .sent("DOM.resolveNode")
            .iter()
            .any(|sent| sent.params["backendNodeId"] == 21)
    );
    assert_eq!(browser.driver(), Driver::Agent);
    let text = snapshot(&browser, 1);
    assert!(!text.to_lowercase().contains(FILLED), "{text}");
}

#[test]
fn a_login_is_refused_while_the_person_drives_and_fills_nothing() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form(&engine, true);
    browser.take_over();
    match browser.log_in(&login_at(ORIGIN), holds()) {
        Err(Refusal::PersonDriving) => {}
        other => panic!("refused otherwise: {}", ended_as(&other)),
    }
    assert!(inserted(&engine).is_empty());
    assert_eq!(browser.driver(), Driver::Person);
}

#[test]
fn a_reference_dealt_before_a_login_is_void_after_it() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form(&engine, true);
    let remember = super::ref_of(&snapshot(&browser, 1), "- checkbox \"Remember me\"");
    let ended = browser.log_in(&login_at(ORIGIN), holds()).unwrap();
    assert!(ended.outcome.is_ok());
    let clicked = browser.call(&id(2), Call::Click { target: remember });
    assert!(
        matches!(clicked, Err(Refusal::HandedBack(_))),
        "{clicked:?}"
    );
}

#[test]
fn a_page_that_loads_another_document_as_purlis_fills_it_ends_the_browser() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form_that(&engine, true, Twist::Moves);
    let ended = browser.log_in(&login_at(ORIGIN), holds()).unwrap();
    match ended.outcome {
        Err(Refusal::NotLoggedIn(why)) => {
            assert!(why.contains("ended this browser"), "{why}");
            assert!(!why.contains(FILLED), "{why}");
        }
        other => panic!("refused otherwise: {}", ended_as(&other)),
    }
    assert_eq!(engine.sent("Browser.close").len(), 1);
    let after = browser.call(
        &id(9),
        Call::Snapshot {
            page: None,
            within: None,
            from: 1,
            lines: None,
        },
    );
    assert!(matches!(after, Err(Refusal::Ended)), "{after:?}");
}

#[test]
fn a_login_opens_a_page_of_its_own_and_leaves_the_agents_page_alone() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form(&engine, true);
    let ended = browser.log_in(&login_at(ORIGIN), holds()).unwrap();
    assert!(ended.outcome.is_ok());
    assert!(
        engine
            .sent("Page.navigate")
            .iter()
            .all(|sent| sent.session.as_deref() != Some("S-PAGE-1")),
        "the agent's page is never sent anywhere"
    );
    assert_eq!(engine.sent("Target.createTarget").len(), 1);
}

#[test]
fn a_login_the_person_cut_is_cleared_as_they_hand_the_browser_back() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form(&engine, false);
    let browser = Arc::new(browser);
    let running = {
        let browser = Arc::clone(&browser);
        std::thread::spawn(move || browser.log_in(&login_at(ORIGIN), holds()).unwrap())
    };
    // Once the password is in, the person takes the browser over.
    let start = std::time::Instant::now();
    while inserted(&engine).is_empty() {
        assert!(start.elapsed() < Duration::from_secs(5), "never filled");
        std::thread::sleep(Duration::from_millis(5));
    }
    browser.take_over();
    let ended = running.join().unwrap();
    assert_eq!(ended.driver, Driver::Person);
    assert!(matches!(ended.outcome, Err(Refusal::Interrupted)));
    let cleared = || {
        engine
            .sent("Runtime.callFunctionOn")
            .iter()
            .filter(|sent| sent.params["functionDeclaration"] == CLEAR_FIELD)
            .count()
    };
    assert_eq!(cleared(), 0, "nothing is cleared while the person drives");
    browser.hand_back();
    assert_eq!(cleared(), 1);
}

#[test]
fn an_address_is_on_the_origin_a_page_spells() {
    assert_eq!(
        origin_of("https://Shop.Example.test/login?next=/").as_deref(),
        Some("https://shop.example.test")
    );
    assert_eq!(
        origin_of("https://shop.example.test:443/").as_deref(),
        Some("https://shop.example.test")
    );
    assert_eq!(
        origin_of("http://127.0.0.1:8123/login").as_deref(),
        Some("http://127.0.0.1:8123")
    );
    assert_eq!(
        origin_of("http://[::1]:8123/").as_deref(),
        Some("http://[::1]:8123")
    );
    assert_eq!(origin_of("about:blank"), None);
    assert_eq!(origin_of("chrome-error://chromewebdata/"), None);
    assert_eq!(origin_of("https://user@shop.example.test/"), None);
}

/// A login whose fill could not be told to have gone in whole ends the browser.
fn ends_the_browser(twist: Twist) {
    let (browser, engine) = browser_with(quick());
    as_a_login_form_that(&engine, true, twist);
    let ended = browser.log_in(&login_at(ORIGIN), holds()).unwrap();
    match ended.outcome {
        Err(Refusal::NotLoggedIn(why)) => assert!(why.contains("ended this browser"), "{why}"),
        other => panic!("refused otherwise: {}", ended_as(&other)),
    }
    assert_eq!(engine.sent("Browser.close").len(), 1);
    let after = browser.call(
        &id(9),
        Call::Snapshot {
            page: None,
            within: None,
            from: 1,
            lines: None,
        },
    );
    assert!(matches!(after, Err(Refusal::Ended)), "{after:?}");
}

#[test]
fn a_field_that_keeps_less_than_purlis_typed_ends_the_browser() {
    ends_the_browser(Twist::Shortens);
}

#[test]
fn a_field_that_cannot_be_asked_whether_it_has_the_focus_ends_the_browser() {
    ends_the_browser(Twist::Unread);
}

#[test]
fn a_field_whose_own_document_is_on_another_origin_ends_the_browser_before_anything_is_typed() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form_that(&engine, true, Twist::OtherOrigin);
    let ended = browser.log_in(&login_at(ORIGIN), holds()).unwrap();
    match ended.outcome {
        Err(Refusal::NotLoggedIn(why)) => assert!(why.contains("ended this browser"), "{why}"),
        other => panic!("refused otherwise: {}", ended_as(&other)),
    }
    assert!(inserted(&engine).is_empty(), "nothing is typed");
    assert_eq!(engine.sent("Browser.close").len(), 1);
    let asked: Vec<_> = engine
        .sent("Runtime.callFunctionOn")
        .into_iter()
        .filter(|sent| sent.params["functionDeclaration"] == FIELD_HAS_FOCUS)
        .collect();
    assert!(!asked.is_empty());
    for sent in &asked {
        assert_eq!(sent.params["arguments"][0]["value"], ORIGIN, "{sent:?}");
    }
}

/// A browser opened from kept logins (#2021): where its page asks for no password, purlis
/// fills nothing and says so; where it asks, purlis fills it as for any login.
#[test]
fn a_page_that_asks_for_nothing_is_signed_in_from_kept_logins_and_nothing_is_filled() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form_that(&engine, true, Twist::AsksNothing);
    let login = Login {
        only_if_asked: true,
        clean_already: false,
        suggested: false,
        ..login_at(ORIGIN)
    };
    let ended = browser
        .log_in(
            &login,
            Arc::new(|| -> Result<(), String> {
                panic!("nothing is bound for a fill that never happens")
            }),
        )
        .unwrap();
    let answer = ended.outcome.unwrap();
    let note = answer.note.unwrap_or_default();
    assert!(
        note.contains("asks for no password"),
        "the note says the page asks for no password"
    );
    assert!(inserted(&engine).is_empty(), "nothing filled");
}

#[test]
fn a_page_that_asks_is_filled_though_the_browser_opened_from_kept_logins() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form(&engine, true);
    let login = Login {
        only_if_asked: true,
        clean_already: false,
        suggested: false,
        ..login_at(ORIGIN)
    };
    let ended = browser.log_in(&login, holds()).unwrap();
    assert!(ended.outcome.is_ok());
    assert_eq!(inserted(&engine), vec![FILLED.to_owned()]);
}

/// Every script a login runs on its page runs in purlis's own world (#2613): the fields are
/// found by scripts that name the world, and focused, asked and cleared through objects of it.
#[test]
fn every_script_a_login_runs_on_its_page_runs_in_purlis_s_own_world() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form(&engine, false);
    let ended = browser.log_in(&login_at(ORIGIN), holds()).unwrap();
    assert!(
        matches!(ended.outcome, Err(Refusal::NotLoggedIn(_))),
        "not logged in: {}",
        ended_as(&ended.outcome)
    );
    assert_eq!(inserted(&engine), vec![FILLED.to_owned()]);
    let finds: Vec<_> = engine
        .sent("Runtime.evaluate")
        .into_iter()
        .filter(|sent| {
            sent.params["expression"] == PASSWORD_FIELD || sent.params["expression"] == NAME_FIELD
        })
        .collect();
    assert!(!finds.is_empty());
    for find in &finds {
        assert!(
            find.params["uniqueContextId"].is_string(),
            "a find names purlis's world: {find:?}"
        );
    }
    let run_on: Vec<_> = engine
        .sent("Runtime.callFunctionOn")
        .into_iter()
        .filter(|sent| {
            [FOCUS_FIELD, FIELD_HAS_FOCUS, FIELD_LENGTH, CLEAR_FIELD]
                .iter()
                .any(|f| sent.params["functionDeclaration"] == *f)
        })
        .collect();
    assert!(
        run_on
            .iter()
            .any(|sent| sent.params["functionDeclaration"] == CLEAR_FIELD)
    );
    for sent in &run_on {
        let object = sent.params["objectId"]
            .as_str()
            .or_else(|| sent.params["arguments"][0]["objectId"].as_str())
            .unwrap_or_default();
        assert!(
            object == "PASSWORD-1" || object.starts_with("OBJECT-"),
            "run on an object of purlis's world: {sent:?}"
        );
    }
    for resolved in engine.sent("DOM.resolveNode") {
        assert!(
            resolved.params["executionContextId"].is_i64(),
            "resolved into purlis's world: {resolved:?}"
        );
    }
}

#[test]
fn a_login_with_no_world_of_purlis_s_own_fills_nothing_and_hands_the_browser_back() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form_that(&engine, true, Twist::NoWorld);
    let ended = browser.log_in(&login_at(ORIGIN), holds()).unwrap();
    match ended.outcome {
        Err(Refusal::NotLoggedIn(why)) => assert!(
            why.contains("could not read the login page on http://fixture.test"),
            "{why}"
        ),
        other => panic!("refused otherwise: {}", ended_as(&other)),
    }
    assert!(inserted(&engine).is_empty());
    assert_eq!(ended.driver, Driver::Agent);
    assert_eq!(browser.driver(), Driver::Agent);
    assert!(engine.sent("Browser.close").is_empty());
}

#[test]
fn a_login_whose_world_ends_before_the_fill_fills_nothing_and_hands_the_browser_back() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form_that(&engine, true, Twist::WorldGone);
    let ended = browser.log_in(&login_at(ORIGIN), holds()).unwrap();
    match ended.outcome {
        Err(Refusal::NotLoggedIn(why)) => {
            assert!(why.contains("could not fill the login"), "{why}");
        }
        other => panic!("refused otherwise: {}", ended_as(&other)),
    }
    assert!(inserted(&engine).is_empty());
    assert_eq!(ended.driver, Driver::Agent);
    assert!(engine.sent("Browser.close").is_empty());
}

#[test]
fn a_field_is_cleared_only_in_purlis_s_world_though_its_number_now_names_the_pages() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form_that(&engine, false, Twist::WorldReused);
    let ended = browser.log_in(&login_at(ORIGIN), holds()).unwrap();
    assert!(
        matches!(ended.outcome, Err(Refusal::NotLoggedIn(_))),
        "not logged in: {}",
        ended_as(&ended.outcome)
    );
    let clears: Vec<_> = engine
        .sent("Runtime.callFunctionOn")
        .into_iter()
        .filter(|sent| sent.params["functionDeclaration"] == CLEAR_FIELD)
        .collect();
    assert!(!clears.is_empty(), "the field was cleared");
    for clear in &clears {
        assert!(
            clear.params["uniqueContextId"]
                .as_str()
                .is_some_and(|unique| unique.starts_with("U-")),
            "a clear names purlis's world by its unique id"
        );
        assert!(clear.params["objectId"].is_null());
    }
    // The element the stale number resolved to is the page's own: the engine refuses it in
    // purlis's world, and the world is made again for the clear.
    assert!(
        clears
            .iter()
            .any(|clear| clear.params["arguments"][0]["objectId"]
                .as_str()
                .is_some_and(|object| object.starts_with("OBJECT-"))),
        "cleared in a world of purlis's own"
    );
}

/// #4995: purlis learns where a page sends the browser to sign in, from a page of its own and
/// the engine's record of its document, typing nothing.
#[test]
fn purlis_finds_where_a_page_shows_its_login_form_and_types_nothing() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form(&engine, false);
    let answer = browser
        .call(
            &id(1),
            Call::FindLoginForm {
                address: WebAddress::parse(ADDRESS).unwrap(),
            },
        )
        .unwrap();
    let page = answer.page.expect("a page");
    assert_eq!(origin_of(&page.address).as_deref(), Some(ORIGIN));
    assert!(inserted(&engine).is_empty());
    assert!(engine.sent("Input.dispatchKeyEvent").is_empty());
}

#[test]
fn a_page_that_shows_no_login_form_in_time_is_refused() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form_that(&engine, false, Twist::AsksNothing);
    let refused = browser
        .call(
            &id(1),
            Call::FindLoginForm {
                address: WebAddress::parse(ADDRESS).unwrap(),
            },
        )
        .unwrap_err();
    match refused {
        Refusal::NotLoggedIn(why) => assert!(why.contains("no login form appeared"), "{why}"),
        other => panic!("refused otherwise: {}", ended_as::<()>(&Err(other))),
    }
}

/// #4995: a form on another host sends the browser back to the site's page once the login went
/// through; that is a login that went through, where it names that page's origin alone.
#[test]
fn a_login_whose_form_sends_the_browser_back_to_its_page_went_through() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form_that(&engine, false, Twist::GoesBack);
    let back = Login {
        back_to: Some("http://app.fixture.test".to_owned()),
        ..login_at(ORIGIN)
    };
    let ended = browser.log_in(&back, holds()).unwrap();
    let note = ended
        .outcome
        .expect("went through")
        .note
        .unwrap_or_default();
    assert!(
        note.contains("went back to http://app.fixture.test"),
        "{note}"
    );
    assert_eq!(inserted(&engine), vec![FILLED.to_owned()]);

    let (browser, engine) = browser_with(quick());
    as_a_login_form_that(&engine, false, Twist::GoesBack);
    let ended = browser.log_in(&login_at(ORIGIN), holds()).unwrap();
    assert_eq!(ended_as(&ended.outcome), "not logged in");
}

/// A holder that counts what it was told.
#[derive(Default)]
struct Counted {
    begun: AtomicUsize,
    bound: AtomicUsize,
    back: AtomicUsize,
    /// Refuses the login as it begins.
    refuses: bool,
}

impl Hold for Counted {
    fn begins(&self) -> Result<(), String> {
        self.begun.fetch_add(1, Ordering::SeqCst);
        if self.refuses {
            return Err("its sign-in did not open".to_owned());
        }
        Ok(())
    }

    fn bind(&self) -> Result<(), String> {
        self.bound.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    fn back(&self) {
        self.back.fetch_add(1, Ordering::SeqCst);
    }
}

/// `count` reaches `want` within a few seconds: events are read on a thread of their own.
fn comes_to(count: &AtomicUsize, want: usize) -> bool {
    let start = std::time::Instant::now();
    while start.elapsed() < Duration::from_secs(5) {
        if count.load(Ordering::SeqCst) == want {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    false
}

/// Page `session`'s own document moves to `url`, as the engine tells it.
fn page_moves(engine: &Engine, session: &str, url: &str) {
    engine.emit(
        "Page.frameNavigated",
        json!({ "frame": {
            "id": session.trim_start_matches("S-"),
            "loaderId": "LOADER-MOVED",
            "url": url,
            "name": "",
        } }),
        Some(session),
    );
}

/// #4995: a login whose form sends its page back to the page's origin has its holder told so,
/// once, however often the page loads a document there after.
#[test]
fn a_login_whose_page_comes_back_to_its_origin_tells_its_holder_once() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form_that(&engine, false, Twist::GoesBack);
    let back = Login {
        back_to: Some("http://app.fixture.test".to_owned()),
        ..login_at(ORIGIN)
    };
    let held = Arc::new(Counted::default());
    let ended = browser
        .log_in(&back, Arc::clone(&held) as Arc<dyn Hold>)
        .unwrap();
    assert!(ended.outcome.is_ok(), "{}", ended_as(&ended.outcome));
    assert_eq!(held.begun.load(Ordering::SeqCst), 1);
    assert_eq!(held.bound.load(Ordering::SeqCst), 1);
    assert!(comes_to(&held.back, 1), "told it came back once");
    page_moves(&engine, "S-PAGE-2", BACK);
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(held.back.load(Ordering::SeqCst), 1, "told once only");
}

/// #4995: a form whose site asks something more once the password went (its page stays on the
/// form's origin) has the holder told only when the login's own page comes back to the page's
/// origin later; another page there tells it nothing.
#[test]
fn a_login_whose_page_comes_back_after_it_answered_tells_its_holder_then() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form(&engine, true);
    let back = Login {
        back_to: Some("http://app.fixture.test".to_owned()),
        ..login_at(ORIGIN)
    };
    let held = Arc::new(Counted::default());
    let ended = browser
        .log_in(&back, Arc::clone(&held) as Arc<dyn Hold>)
        .unwrap();
    assert!(ended.outcome.is_ok(), "{}", ended_as(&ended.outcome));
    assert_eq!(
        held.back.load(Ordering::SeqCst),
        0,
        "still on the form's origin"
    );
    page_moves(&engine, "S-PAGE-1", BACK);
    page_moves(&engine, "S-PAGE-2", "http://fixture.test/next-step");
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(
        held.back.load(Ordering::SeqCst),
        0,
        "not its page, or still on the form's origin"
    );
    page_moves(&engine, "S-PAGE-2", BACK);
    assert!(comes_to(&held.back, 1), "told once its page came back");
}

/// #4995: a login's page that leaves the form's origin for anywhere but its own page's (a chat
/// that sends it elsewhere, a page that can't load) tells its holder as well: the sign-in is
/// done with.
#[test]
fn a_login_whose_page_leaves_its_forms_origin_for_elsewhere_tells_its_holder() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form(&engine, true);
    let back = Login {
        back_to: Some("http://app.fixture.test".to_owned()),
        ..login_at(ORIGIN)
    };
    let held = Arc::new(Counted::default());
    let ended = browser
        .log_in(&back, Arc::clone(&held) as Arc<dyn Hold>)
        .unwrap();
    assert!(ended.outcome.is_ok(), "{}", ended_as(&ended.outcome));
    assert_eq!(held.back.load(Ordering::SeqCst), 0);
    page_moves(&engine, "S-PAGE-2", "chrome-error://chromewebdata/");
    assert!(comes_to(&held.back, 1), "told once its page left");
    page_moves(&engine, "S-PAGE-2", BACK);
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(held.back.load(Ordering::SeqCst), 1, "told once only");
}

/// A login whose form is on its page's own origin waits for no page to come back: it tells
/// nothing.
#[test]
fn a_login_with_no_page_to_come_back_to_tells_its_holder_nothing() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form_that(&engine, false, Twist::GoesBack);
    let held = Arc::new(Counted::default());
    let ended = browser
        .log_in(&login_at(ORIGIN), Arc::clone(&held) as Arc<dyn Hold>)
        .unwrap();
    assert_eq!(ended_as(&ended.outcome), "not logged in");
    page_moves(&engine, "S-PAGE-2", BACK);
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(held.back.load(Ordering::SeqCst), 0);
}

/// #4995: a login whose holder can't let the browser reach the login as it begins opens no page
/// and fills nothing.
#[test]
fn a_login_whose_holder_refuses_it_as_it_begins_opens_nothing_and_fills_nothing() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form(&engine, true);
    let held = Arc::new(Counted {
        refuses: true,
        ..Counted::default()
    });
    let ended = browser
        .log_in(&login_at(ORIGIN), Arc::clone(&held) as Arc<dyn Hold>)
        .unwrap();
    match ended.outcome {
        Err(Refusal::NotLoggedIn(why)) => {
            assert!(why.contains("its sign-in did not open"), "{why}");
            assert!(why.contains("nothing was filled"), "{why}");
        }
        other => panic!("refused otherwise: {}", ended_as(&other)),
    }
    assert_eq!(held.bound.load(Ordering::SeqCst), 0);
    assert!(engine.sent("Page.navigate").is_empty(), "no page opened");
    assert!(inserted(&engine).is_empty());
    assert_eq!(ended.driver, Driver::Agent);
}

/// #5014: reopened from kept logins, a page whose form is on another origin and that sends the
/// browser there by script a moment after it loaded is no page signed in already: purlis waits
/// for it, and fills the form.
#[test]
fn a_kept_login_whose_page_sends_it_to_its_form_late_is_filled_there() {
    let (browser, engine) = browser_with(Limits {
        login_within: Duration::from_secs(4),
        ..limits()
    });
    as_a_login_form(&engine, true);
    let login = Login {
        address: WebAddress::parse(BACK).unwrap(),
        only_if_asked: true,
        clean_already: false,
        back_to: Some("http://app.fixture.test".to_owned()),
        ..login_at(ORIGIN)
    };
    let late = {
        let engine = Arc::clone(&engine);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(500));
            page_moves(&engine, "S-PAGE-2", ADDRESS);
            // And so does the page of the clean load, as it's filled only on its form's origin.
            while went_on(&engine, "S-PAGE-3").is_empty() {
                std::thread::sleep(Duration::from_millis(20));
            }
            std::thread::sleep(Duration::from_millis(500));
            page_moves(&engine, "S-PAGE-3", ADDRESS);
        })
    };
    let ended = browser
        .log_in(&login, Arc::new(Counted::default()) as Arc<dyn Hold>)
        .unwrap();
    late.join().unwrap();
    assert!(ended.outcome.is_ok(), "{}", ended_as(&ended.outcome));
    assert_eq!(inserted(&engine), vec![FILLED.to_owned()]);
}

/// #5121, SF-7: a login's field gives nothing to a copy, a cut or a drag from before its value
/// goes in, as any fill's does.
#[test]
fn a_logins_field_is_guarded_before_its_value_goes_in() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form(&engine, true);
    let ended = browser.log_in(&login_at(ORIGIN), holds()).unwrap();
    assert!(ended.outcome.is_ok(), "{}", ended_as(&ended.outcome));
    let guards: Vec<_> = engine
        .sent("Runtime.callFunctionOn")
        .into_iter()
        .filter(|sent| sent.params["functionDeclaration"] == GUARD_FIELD)
        .collect();
    assert_eq!(guards.len(), 1, "the one field filled");
    assert_eq!(guards[0].params["arguments"][0]["value"], FILLED);
    assert!(
        guards[0].params["objectId"].as_str().is_some(),
        "run on the field, an object of purlis's own world"
    );
}

/// #5121: where the field can't be guarded, its value doesn't go in.
#[test]
fn a_field_that_cannot_be_guarded_is_not_filled() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form_that(&engine, true, Twist::Unguarded);
    let ended = browser.log_in(&login_at(ORIGIN), holds()).unwrap();
    assert!(
        matches!(ended.outcome, Err(Refusal::NotLoggedIn(_))),
        "{}",
        ended_as(&ended.outcome)
    );
    assert!(inserted(&engine).is_empty(), "nothing went in");
}

/// #5121: from a login on, the agent copies and drags nothing in that browser, as after a fill.
#[test]
fn after_a_login_the_agent_copies_nothing_in_that_browser() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form(&engine, true);
    let ended = browser.log_in(&login_at(ORIGIN), holds()).unwrap();
    assert!(ended.outcome.is_ok(), "{}", ended_as(&ended.outcome));
    let copied = browser.call(
        &id(2),
        Call::Press {
            page: None,
            keys: vec!["Control+c".to_owned()],
        },
    );
    assert_eq!(copied.err(), Some(Refusal::CopyWithheld));
}

/// #5121: a login that never reached a fill leaves the agent's copies alone.
#[test]
fn a_login_of_a_page_that_asks_nothing_withholds_no_copy() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form_that(&engine, true, Twist::AsksNothing);
    let login = Login {
        only_if_asked: true,
        clean_already: false,
        ..login_at(ORIGIN)
    };
    let ended = browser.log_in(&login, holds()).unwrap();
    assert!(ended.outcome.is_ok(), "{}", ended_as(&ended.outcome));
    let note = ended.outcome.ok().and_then(|answer| answer.note);
    assert!(
        note.unwrap_or_default().contains("already logged in"),
        "the note says so"
    );
    let copied = browser.call(
        &id(2),
        Call::Press {
            page: None,
            keys: vec!["Control+c".to_owned()],
        },
    );
    assert_ne!(copied.err(), Some(Refusal::CopyWithheld));
}

/// #5121: the page a login fills is the one purlis made, by what the engine said it made, though
/// another tab opens one as it opens, which would have become the browser's current page.
#[test]
fn a_page_another_tab_opens_as_the_login_opens_is_not_the_one_filled() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form_that(&engine, true, Twist::PopupAsItOpens);
    let ended = browser.log_in(&login_at(ORIGIN), holds()).unwrap();
    assert!(ended.outcome.is_ok(), "{}", ended_as(&ended.outcome));
    let typed_on: Vec<_> = engine
        .sent("Input.insertText")
        .iter()
        .map(|sent| sent.session.clone().unwrap_or_default())
        .collect();
    assert_eq!(typed_on, ["S-PAGE-2"]);
}

/// #5121: a page that went elsewhere asks for nothing, and says nothing of a session.
#[test]
fn a_login_page_that_went_elsewhere_is_not_taken_for_one_signed_in() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form_that(&engine, true, Twist::LandsElsewhere);
    let login = Login {
        only_if_asked: true,
        clean_already: false,
        ..login_at(ORIGIN)
    };
    let ended = browser.log_in(&login, holds()).unwrap();
    assert!(
        matches!(ended.outcome, Err(Refusal::NotLoggedIn(_))),
        "{}",
        ended_as(&ended.outcome)
    );
    assert!(inserted(&engine).is_empty(), "nothing filled");
}

/// A login on `fixture.test`, in a browser that has held something.
fn in_a_used_browser() -> Login {
    Login {
        clean_already: false,
        ..login_at(ORIGIN)
    }
}

/// What was sent to the page on `session`, of the addresses it was sent to.
fn went_on(engine: &Engine, session: &str) -> Vec<String> {
    engine
        .sent("Page.navigate")
        .iter()
        .filter(|sent| sent.session.as_deref() == Some(session))
        .map(|sent| sent.params["url"].as_str().unwrap_or_default().to_owned())
        .collect()
}

/// #5272, the person's ruling: every login that fills starts clean on its own site, whoever chose
/// it, with all its sites store gone before anything is filled, and what others store left alone.
#[test]
fn a_login_in_a_used_browser_clears_all_its_site_stores_before_anything_is_filled() {
    for suggested in [false, true] {
        let (browser, engine) = browser_with(quick());
        as_a_login_form_that(&engine, true, Twist::HoldsCookies);
        let login = Login {
            suggested,
            ..in_a_used_browser()
        };
        let ended = browser.log_in(&login, holds()).unwrap();
        assert!(ended.outcome.is_ok(), "{}", ended_as(&ended.outcome));
        let deleted: Vec<_> = engine
            .sent("Network.deleteCookies")
            .iter()
            .map(|sent| sent.params["name"].as_str().unwrap_or_default().to_owned())
            .collect();
        assert_eq!(deleted, ["own", "parent"], "others' are left alone");
        let stores = engine.sent("Storage.clearDataForOrigin");
        assert_eq!(stores.len(), 1);
        assert_eq!(stores[0].params["storageTypes"], "all");
        assert_eq!(stores[0].params["origin"], ORIGIN);
        assert_eq!(inserted(&engine).len(), 1, "and only then filled");
    }
}

/// #5272: what a tab holds for its own life goes with the tab, so the form shows in a new one,
/// past the HTTP cache, and what the used browser would have shown isn't even loaded.
#[test]
fn a_used_browsers_login_loads_its_page_in_a_new_tab_past_the_cache() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form_that(&engine, true, Twist::None);
    let ended = browser.log_in(&in_a_used_browser(), holds()).unwrap();
    assert!(ended.outcome.is_ok(), "{}", ended_as(&ended.outcome));
    assert_eq!(went_on(&engine, "S-PAGE-2"), ["about:blank"]);
    assert_eq!(went_on(&engine, "S-PAGE-3"), [ADDRESS]);
    let closed = engine.sent("Target.closeTarget");
    assert_eq!(closed[0].params["targetId"], "PAGE-2", "{closed:?}");
    let cache: Vec<_> = engine
        .sent("Network.setCacheDisabled")
        .iter()
        .map(|sent| (sent.session.clone(), sent.params["cacheDisabled"].clone()))
        .collect();
    assert_eq!(
        cache,
        [
            (Some("S-PAGE-3".to_owned()), json!(true)),
            (Some("S-PAGE-3".to_owned()), json!(false)),
        ],
        "past the cache for the login alone"
    );
    let all = super::super::lock(&engine.sent).clone();
    let at = |method: &str, session: &str| {
        all.iter()
            .position(|sent| sent.method == method && sent.session.as_deref() == Some(session))
            .unwrap_or_else(|| panic!("{method}"))
    };
    assert!(
        at("Network.setCacheDisabled", "S-PAGE-3") < at("Page.navigate", "S-PAGE-3"),
        "before it loads"
    );
}

#[test]
fn a_cookie_that_will_not_go_fills_nothing() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form_that(&engine, true, Twist::CookiesStay);
    let ended = browser.log_in(&in_a_used_browser(), holds()).unwrap();
    assert!(
        matches!(ended.outcome, Err(Refusal::NotLoggedIn(_))),
        "{}",
        ended_as(&ended.outcome)
    );
    assert!(inserted(&engine).is_empty(), "nothing filled");
}

#[test]
fn a_store_that_will_not_go_fills_nothing() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form_that(&engine, true, Twist::WorkersStay);
    let ended = browser.log_in(&in_a_used_browser(), holds()).unwrap();
    assert!(
        matches!(ended.outcome, Err(Refusal::NotLoggedIn(_))),
        "{}",
        ended_as(&ended.outcome)
    );
    assert!(inserted(&engine).is_empty(), "nothing filled");
}

/// #5272: no other page runs from before the site is cleared until the login has answered.
#[test]
fn every_other_page_is_held_still_while_a_login_clears_and_fills() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form_that(&engine, true, Twist::None);
    // Its pages are told of as the agent's calls find them.
    let _ = snapshot(&browser, 1);
    let ended = browser.log_in(&in_a_used_browser(), holds()).unwrap();
    assert!(ended.outcome.is_ok(), "{}", ended_as(&ended.outcome));
    let all = super::super::lock(&engine.sent).clone();
    let at = |method: &str, state: Option<&str>| {
        all.iter()
            .position(|sent| {
                sent.method == method
                    && state.is_none_or(|state| sent.params["state"] == state)
                    && (state.is_none() || sent.session.as_deref() == Some("S-PAGE-1"))
            })
            .unwrap_or_else(|| panic!("{method} {state:?}"))
    };
    let frozen = at("Page.setWebLifecycleState", Some("frozen"));
    let active = at("Page.setWebLifecycleState", Some("active"));
    assert!(frozen < at("Storage.clearDataForOrigin", None));
    assert!(at("Input.insertText", None) < active, "until it answered");
    assert!(
        !all.iter()
            .any(|sent| sent.method == "Page.setWebLifecycleState"
                && sent.session.as_deref() == Some("S-PAGE-3")),
        "never the login's own"
    );
}

/// #5272: a load in flight would run on, whatever the page's scripts do.
#[test]
fn a_page_held_still_has_its_loads_stopped_first() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form_that(&engine, true, Twist::None);
    let _ = snapshot(&browser, 1);
    let ended = browser.log_in(&in_a_used_browser(), holds()).unwrap();
    assert!(ended.outcome.is_ok(), "{}", ended_as(&ended.outcome));
    let all = super::super::lock(&engine.sent).clone();
    let on_the_page = |method: &str| {
        all.iter()
            .position(|sent| sent.method == method && sent.session.as_deref() == Some("S-PAGE-1"))
            .unwrap_or_else(|| panic!("{method}"))
    };
    assert!(on_the_page("Page.stopLoading") < on_the_page("Page.setWebLifecycleState"));
}

/// #5272: the person taking the browser over doesn't leave its pages held still.
#[test]
fn a_login_the_person_cut_lets_every_other_page_go() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form(&engine, false);
    let _ = snapshot(&browser, 1);
    let browser = Arc::new(browser);
    let running = {
        let browser = Arc::clone(&browser);
        std::thread::spawn(move || browser.log_in(&in_a_used_browser(), holds()).unwrap())
    };
    let start = std::time::Instant::now();
    while inserted(&engine).is_empty() {
        assert!(start.elapsed() < Duration::from_secs(5), "never filled");
        std::thread::sleep(Duration::from_millis(5));
    }
    browser.take_over();
    let ended = running.join().unwrap();
    assert!(matches!(ended.outcome, Err(Refusal::Interrupted)));
    let states: Vec<_> = engine
        .sent("Page.setWebLifecycleState")
        .iter()
        .filter(|sent| sent.session.as_deref() == Some("S-PAGE-1"))
        .map(|sent| sent.params["state"].as_str().unwrap_or_default().to_owned())
        .collect();
    assert_eq!(states, ["frozen", "active"]);
    let cache = engine.sent("Network.setCacheDisabled");
    assert_eq!(cache.last().unwrap().params["cacheDisabled"], false);
}

/// #5272: a page that opens while the site is cleared is held still before anything is filled.
#[test]
fn a_page_opened_on_the_clean_load_is_held_still_before_the_fill() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form_that(&engine, true, Twist::PopupOnCleanLoad);
    let _ = snapshot(&browser, 1);
    let ended = browser.log_in(&in_a_used_browser(), holds()).unwrap();
    assert!(ended.outcome.is_ok(), "{}", ended_as(&ended.outcome));
    let all = super::super::lock(&engine.sent).clone();
    let frozen = all
        .iter()
        .position(|sent| {
            sent.method == "Page.setWebLifecycleState"
                && sent.session.as_deref() == Some("S-PAGE-7")
                && sent.params["state"] == "frozen"
        })
        .expect("held still");
    let typed = all
        .iter()
        .position(|sent| sent.method == "Input.insertText")
        .expect("filled");
    assert!(frozen < typed);
}

#[test]
fn a_page_that_will_not_hold_still_fills_nothing() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form_that(&engine, true, Twist::WontHoldStill);
    let _ = snapshot(&browser, 1);
    let ended = browser.log_in(&in_a_used_browser(), holds()).unwrap();
    assert!(
        matches!(ended.outcome, Err(Refusal::NotLoggedIn(_))),
        "{}",
        ended_as(&ended.outcome)
    );
    assert!(engine.sent("Storage.clearDataForOrigin").is_empty());
    assert!(inserted(&engine).is_empty(), "nothing filled");
}

/// The engine takes a request to freeze at once and freezes the page later. A page is held still
/// once its documents say so, and nothing is cleared before: a frame that still ran could put back
/// what is cleared (#5272).
#[test]
fn nothing_is_cleared_until_a_page_that_freezes_late_says_it_is_frozen() {
    let (browser, engine) = browser_with(Limits {
        login_within: Duration::from_secs(3),
        ..limits()
    });
    as_a_login_form(&engine, true);
    super::super::lock(&engine.model).freezing.lag = 1;
    let _ = snapshot(&browser, 1);
    let ended = browser.log_in(&in_a_used_browser(), holds()).unwrap();
    assert!(ended.outcome.is_ok(), "{}", ended_as(&ended.outcome));
    let all = super::super::lock(&engine.sent).clone();
    let cleared = all
        .iter()
        .position(|sent| sent.method == "Storage.clearDataForOrigin")
        .expect("cleared");
    let said_frozen_before = all[..cleared]
        .iter()
        .filter(|sent| {
            sent.method == "Runtime.evaluate"
                && sent.session.as_deref() == Some("S-PAGE-1")
                && sent.params["expression"] == super::super::login::READ_FREEZE_WATCH
        })
        .count();
    assert!(
        said_frozen_before >= 2,
        "cleared after {said_frozen_before} reads of the page, the first of which said it still ran"
    );
}

#[test]
fn a_page_that_never_says_it_is_frozen_fails_the_login_before_anything_is_cleared() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form(&engine, true);
    super::super::lock(&engine.model).freezing.never = true;
    let _ = snapshot(&browser, 1);
    let ended = browser.log_in(&in_a_used_browser(), holds()).unwrap();
    assert!(
        matches!(ended.outcome, Err(Refusal::NotLoggedIn(_))),
        "{}",
        ended_as(&ended.outcome)
    );
    assert!(engine.sent("Storage.clearDataForOrigin").is_empty());
    assert!(engine.sent("Network.deleteCookies").is_empty());
    assert!(inserted(&engine).is_empty(), "nothing filled");
}

#[test]
fn a_page_that_runs_again_while_the_sites_are_cleared_fails_the_login() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form_that(&engine, true, Twist::HoldsCookies);
    super::super::lock(&engine.model)
        .freezing
        .thaws_when_cleared = true;
    let _ = snapshot(&browser, 1);
    let ended = browser.log_in(&in_a_used_browser(), holds()).unwrap();
    assert!(
        matches!(ended.outcome, Err(Refusal::NotLoggedIn(_))),
        "{}",
        ended_as(&ended.outcome)
    );
    assert!(inserted(&engine).is_empty(), "nothing filled");
}

/// A blank page, which the engine takes the request to freeze for and never tells it is frozen
/// (a document nothing was armed in), has nothing to keep: it is closed, and the login goes on
/// once it is gone. Nothing is cleared while it is there (#5272).
#[test]
fn a_blank_page_the_engine_never_says_is_frozen_is_closed_before_anything_is_cleared() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form(&engine, true);
    engine.emit(
        "Target.targetCreated",
        json!({"targetInfo":{"targetId":"PAGE-6","type":"page","title":"","url":"about:blank","attached":false}}),
        None,
    );
    {
        let mut model = super::super::lock(&engine.model);
        model.freezing.silent.insert("S-PAGE-6".to_owned());
        model.freezing.closing_ends_pages = true;
    }
    let _ = snapshot(&browser, 1);
    let ended = browser.log_in(&in_a_used_browser(), holds()).unwrap();
    assert!(ended.outcome.is_ok(), "{}", ended_as(&ended.outcome));
    let all = super::super::lock(&engine.sent).clone();
    let closed = all
        .iter()
        .position(|sent| sent.method == "Target.closeTarget" && sent.params["targetId"] == "PAGE-6")
        .expect("the blank page was closed");
    let cleared = all
        .iter()
        .position(|sent| sent.method == "Storage.clearDataForOrigin")
        .expect("cleared");
    assert!(closed < cleared, "closed at {closed}, cleared at {cleared}");
}

/// A page `PAGE-6` at `url` that refuses to stop its loads `times` times, in a browser whose login
/// waits long enough to ask it again.
fn with_a_page_that_refuses_to_stop(url: &str, times: u32) -> (super::StandIn, Arc<Engine>) {
    let (browser, engine) = browser_with(Limits {
        login_within: Duration::from_secs(3),
        ..limits()
    });
    as_a_login_form(&engine, true);
    engine.emit(
        "Target.targetCreated",
        json!({"targetInfo":{"targetId":"PAGE-6","type":"page","title":"","url":url,"attached":false}}),
        None,
    );
    {
        let mut model = super::super::lock(&engine.model);
        model
            .freezing
            .stops_refused
            .insert("S-PAGE-6".to_owned(), times);
        model.freezing.closing_ends_pages = true;
    }
    let _ = snapshot(&browser, 1);
    (browser, engine)
}

/// The calls of `method` sent to `PAGE-6`, by where each comes in all that was sent.
fn sent_to_page_6(engine: &Engine, method: &str) -> Vec<usize> {
    super::super::lock(&engine.sent)
        .iter()
        .enumerate()
        .filter(|(_, sent)| {
            sent.method == method
                && (sent.session.as_deref() == Some("S-PAGE-6")
                    || sent.params["targetId"] == "PAGE-6")
        })
        .map(|(at, _)| at)
        .collect()
}

/// A page purlis has just sent blank can refuse to stop its loads for a moment (-32000): it is
/// asked again, and held still as any other once it takes the request (#10088).
#[test]
fn a_blank_page_that_refuses_at_first_to_stop_its_loads_is_asked_again_and_held_still() {
    let (browser, engine) = with_a_page_that_refuses_to_stop("about:blank", 2);
    let ended = browser.log_in(&in_a_used_browser(), holds()).unwrap();
    assert!(ended.outcome.is_ok(), "{}", ended_as(&ended.outcome));
    let stops = sent_to_page_6(&engine, "Page.stopLoading");
    assert_eq!(stops.len(), 3, "refused twice, then taken");
    let frozen = sent_to_page_6(&engine, "Page.setWebLifecycleState");
    assert!(stops[2] < frozen[0], "frozen once its loads stopped");
    assert!(sent_to_page_6(&engine, "Target.closeTarget").is_empty());
}

/// A blank page that never takes the request holds nothing of anyone's: it is closed, before
/// anything is cleared (#10088).
#[test]
fn a_blank_page_that_never_stops_its_loads_is_closed_before_anything_is_cleared() {
    let (browser, engine) = with_a_page_that_refuses_to_stop("about:blank", u32::MAX);
    let ended = browser.log_in(&in_a_used_browser(), holds()).unwrap();
    assert!(ended.outcome.is_ok(), "{}", ended_as(&ended.outcome));
    let closed = sent_to_page_6(&engine, "Target.closeTarget");
    let cleared = super::super::lock(&engine.sent)
        .iter()
        .position(|sent| sent.method == "Storage.clearDataForOrigin")
        .expect("cleared");
    assert!(closed.first().expect("closed") < &cleared);
}

/// A page of another site that never takes the request is left open, and the login still fails
/// before anything is cleared or filled (#10088).
#[test]
fn a_site_page_that_never_stops_its_loads_is_left_open_and_fails_the_login() {
    let (browser, engine) = with_a_page_that_refuses_to_stop("http://other.test/", u32::MAX);
    let ended = browser.log_in(&in_a_used_browser(), holds()).unwrap();
    let said = refused_for_a_page(&ended);
    assert!(
        said.starts_with("a page of this browser would not hold still (site page, no opener, 1 frame: the engine would not take the request of stopping its loads (CDP error -32000)"),
        "{said}"
    );
    assert!(
        sent_to_page_6(&engine, "Page.stopLoading").len() > 1,
        "asked again before it is refused"
    );
    assert!(sent_to_page_6(&engine, "Target.closeTarget").is_empty());
    assert!(engine.sent("Storage.clearDataForOrigin").is_empty());
    assert!(inserted(&engine).is_empty(), "nothing filled");
}

/// A page of another site that never says it is frozen is not closed to make the login go: it
/// may be the person's, and it may take the browser to the login's site. The login fails, and
/// the page is still there (#5272).
#[test]
fn a_page_of_another_site_that_never_says_it_is_frozen_is_left_open_and_fails_the_login() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form(&engine, true);
    super::super::lock(&engine.model)
        .freezing
        .silent
        .insert("S-PAGE-1".to_owned());
    let _ = snapshot(&browser, 1);
    let ended = browser.log_in(&in_a_used_browser(), holds()).unwrap();
    assert!(
        matches!(ended.outcome, Err(Refusal::NotLoggedIn(_))),
        "{}",
        ended_as(&ended.outcome)
    );
    assert!(
        engine.sent("Target.closeTarget").is_empty(),
        "nothing closed"
    );
    assert!(engine.sent("Storage.clearDataForOrigin").is_empty());
    assert!(inserted(&engine).is_empty(), "nothing filled");
}

/// A page of another site is left as it was (#5272): the engine thaws it later than it says, and
/// the login answers only once the page runs again, so what the person reads next is a page that
/// runs.
#[test]
fn a_page_of_another_site_runs_again_by_the_time_the_login_answers() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form(&engine, true);
    super::super::lock(&engine.model).freezing.thaw_lag = 2;
    let _ = snapshot(&browser, 1);
    let ended = browser.log_in(&in_a_used_browser(), holds()).unwrap();
    assert!(ended.outcome.is_ok(), "{}", ended_as(&ended.outcome));
    let said = super::super::lock(&engine.model)
        .freezing
        .said
        .get("S-PAGE-1")
        .copied();
    assert_eq!(
        said,
        Some("running"),
        "its last word, as the login answered"
    );
}

/// A read that does not come back on a busy runner says nothing of the page: it is asked again
/// until the time is up, and only a page that said it runs, or that never answered, fails the login.
#[test]
fn a_read_that_does_not_come_back_after_the_clear_is_asked_again() {
    let (browser, engine) = browser_with(Limits {
        login_within: Duration::from_secs(3),
        ..limits()
    });
    as_a_login_form(&engine, true);
    super::super::lock(&engine.model)
        .freezing
        .unanswered_after_clear = 2;
    let _ = snapshot(&browser, 1);
    let ended = browser.log_in(&in_a_used_browser(), holds()).unwrap();
    assert!(ended.outcome.is_ok(), "{}", ended_as(&ended.outcome));
}

#[test]
fn a_read_that_never_comes_back_after_the_clear_fails_the_login() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form(&engine, true);
    super::super::lock(&engine.model)
        .freezing
        .unanswered_after_clear = u32::MAX;
    let _ = snapshot(&browser, 1);
    let ended = browser.log_in(&in_a_used_browser(), holds()).unwrap();
    assert!(
        matches!(ended.outcome, Err(Refusal::NotLoggedIn(_))),
        "{}",
        ended_as(&ended.outcome)
    );
    assert!(inserted(&engine).is_empty(), "nothing filled");
}

/// A page that ran after the sites were cleared is not taken for held by a later read that
/// times out and a freeze asked again: it ran.
#[test]
fn a_page_that_ran_after_the_clear_and_then_goes_unread_still_fails_the_login() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form_that(&engine, true, Twist::HoldsCookies);
    {
        let mut model = super::super::lock(&engine.model);
        model.freezing.thaws_when_cleared = true;
        model.freezing.unanswered_after_clear = 1;
    }
    let _ = snapshot(&browser, 1);
    let ended = browser.log_in(&in_a_used_browser(), holds()).unwrap();
    assert!(
        matches!(ended.outcome, Err(Refusal::NotLoggedIn(_))),
        "{}",
        ended_as(&ended.outcome)
    );
    assert!(inserted(&engine).is_empty(), "nothing filled");
}

#[test]
fn a_page_of_its_site_that_comes_back_after_the_clearing_fills_nothing() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form_that(&engine, true, Twist::PageComesBack);
    let _ = snapshot(&browser, 1);
    let ended = browser.log_in(&in_a_used_browser(), holds()).unwrap();
    assert!(
        matches!(ended.outcome, Err(Refusal::NotLoggedIn(_))),
        "{}",
        ended_as(&ended.outcome)
    );
    assert!(inserted(&engine).is_empty(), "nothing filled");
}

/// #5272: a held login clears only for a form it sees: a page that went elsewhere says nothing of
/// its session, and it's kept.
#[test]
fn a_held_login_whose_page_went_elsewhere_clears_nothing() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form_that(&engine, true, Twist::LandsElsewhere);
    let login = Login {
        only_if_asked: true,
        clean_already: false,
        ..login_at(ORIGIN)
    };
    let ended = browser.log_in(&login, holds()).unwrap();
    assert!(
        matches!(ended.outcome, Err(Refusal::NotLoggedIn(_))),
        "{}",
        ended_as(&ended.outcome)
    );
    assert!(engine.sent("Storage.clearDataForOrigin").is_empty());
    assert!(engine.sent("Network.deleteCookies").is_empty());
}

/// #4995: a form on another origin tells its holder from the page the clean load opened.
#[test]
fn a_used_browsers_login_whose_page_comes_back_tells_its_holder_from_the_new_tab() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form_that(&engine, true, Twist::GoesBack);
    let holder = Arc::new(Counted::default());
    let login = Login {
        back_to: Some("http://app.fixture.test".to_owned()),
        ..in_a_used_browser()
    };
    let ended = browser
        .log_in(&login, Arc::clone(&holder) as Arc<dyn Hold>)
        .unwrap();
    assert!(ended.outcome.is_ok(), "{}", ended_as(&ended.outcome));
    assert!(comes_to(&holder.back, 1), "told once it's back");
}

/// #5272: its page's first load is as clean as a load can be, and is the one a login page that
/// needs another site can load on.
#[test]
fn a_browser_that_has_held_nothing_clears_nothing() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form_that(&engine, true, Twist::HoldsCookies);
    let ended = browser.log_in(&login_at(ORIGIN), holds()).unwrap();
    assert!(ended.outcome.is_ok(), "{}", ended_as(&ended.outcome));
    assert!(engine.sent("Network.deleteCookies").is_empty());
    assert!(engine.sent("Storage.clearDataForOrigin").is_empty());
    assert_eq!(went_on(&engine, "S-PAGE-2"), [ADDRESS]);
    assert!(engine.sent("Target.closeTarget").is_empty());
}

/// #5272: a login the browser holds answers "already logged in", and clears nothing.
#[test]
fn a_held_login_whose_page_asks_for_nothing_clears_nothing() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form_that(&engine, true, Twist::AsksNothing);
    let login = Login {
        only_if_asked: true,
        clean_already: false,
        ..in_a_used_browser()
    };
    let ended = browser.log_in(&login, holds()).unwrap();
    let answer = ended.outcome.unwrap();
    assert!(answer.note.unwrap().contains("already logged in"));
    assert!(engine.sent("Network.deleteCookies").is_empty());
    assert!(engine.sent("Storage.clearDataForOrigin").is_empty());
    assert!(inserted(&engine).is_empty());
}

/// #5272: a held login whose page asks fills, so it starts clean too.
#[test]
fn a_held_login_whose_page_asks_starts_clean() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form_that(&engine, true, Twist::None);
    let login = Login {
        only_if_asked: true,
        clean_already: false,
        ..in_a_used_browser()
    };
    let ended = browser.log_in(&login, holds()).unwrap();
    assert!(ended.outcome.is_ok(), "{}", ended_as(&ended.outcome));
    assert_eq!(engine.sent("Storage.clearDataForOrigin").len(), 1);
    assert_eq!(went_on(&engine, "S-PAGE-2"), [ADDRESS, "about:blank"]);
    assert_eq!(went_on(&engine, "S-PAGE-3"), [ADDRESS]);
}

/// #5272: a form that doesn't appear on the clean load is said by its own kind, for the caller to
/// open a new browser on, and nothing else happens.
#[test]
fn a_form_that_does_not_appear_on_the_clean_load_is_said_by_its_own_kind() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form_that(&engine, true, Twist::AsksNothing);
    let ended = browser.log_in(&in_a_used_browser(), holds()).unwrap();
    assert!(
        matches!(ended.outcome, Err(Refusal::NoFormOnCleanLoad(_))),
        "{}",
        ended_as(&ended.outcome)
    );
    assert!(inserted(&engine).is_empty(), "nothing filled");
    let cache = engine.sent("Network.setCacheDisabled");
    assert_eq!(cache.last().unwrap().params["cacheDisabled"], false);
}

/// #5272: one that has held nothing has nowhere cleaner to go, so it's said as any other.
#[test]
fn a_form_that_does_not_appear_in_a_browser_that_has_held_nothing_is_a_plain_failure() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form_that(&engine, true, Twist::AsksNothing);
    let ended = browser.log_in(&login_at(ORIGIN), holds()).unwrap();
    assert!(
        matches!(ended.outcome, Err(Refusal::NotLoggedIn(_))),
        "{}",
        ended_as(&ended.outcome)
    );
}

#[test]
fn a_cookie_reaches_its_host_and_every_host_under_a_parent_domain_alone() {
    use super::super::login::reaches;
    assert!(reaches("app.example.test", "app.example.test"));
    assert!(reaches(".example.test", "app.example.test"), "a parent's");
    assert!(reaches(".app.example.test", "app.example.test"), "its own");
    assert!(reaches(".EXAMPLE.test", "app.example.test"), "in any case");
    assert!(
        !reaches("example.test", "app.example.test"),
        "a bare parent"
    );
    assert!(!reaches("other.example.test", "app.example.test"), "beside");
    assert!(
        !reaches("sub.app.example.test", "app.example.test"),
        "under"
    );
    assert!(!reaches(".notexample.test", "app.example.test"), "alike");
    assert!(!reaches(".ample.test", "app.example.test"), "alike");
}

/// #5121: a form on another host counts: its page's site is cleared with it.
#[test]
fn a_login_with_its_form_elsewhere_clears_both_sites() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form_that(&engine, true, Twist::None);
    let login = Login {
        back_to: Some("https://app.example.test".to_owned()),
        ..in_a_used_browser()
    };
    let ended = browser.log_in(&login, holds()).unwrap();
    assert!(ended.outcome.is_ok(), "{}", ended_as(&ended.outcome));
    let origins: Vec<_> = engine
        .sent("Storage.clearDataForOrigin")
        .iter()
        .map(|sent| {
            sent.params["origin"]
                .as_str()
                .unwrap_or_default()
                .to_owned()
        })
        .collect();
    assert_eq!(origins, [ORIGIN, "https://app.example.test"]);
}

#[test]
fn a_host_is_read_from_an_origin_as_a_cookie_spells_it() {
    use super::super::login::host_of;
    assert_eq!(
        host_of("https://app.example.test"),
        Some("app.example.test")
    );
    assert_eq!(host_of("http://localhost:8080"), Some("localhost"));
    assert_eq!(host_of("no-scheme"), None);
    assert_eq!(host_of("https://"), None);
}

/// The person's ruling of 2026-11-05: a login's page is held as a fill's is. A window related to it
/// on its site could read the field, so nothing goes in beside one.
#[test]
fn a_login_fills_nothing_beside_a_window_its_page_opened_on_its_site() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form_that(&engine, true, Twist::OpensOnItsSite);
    let ended = browser.log_in(&login_at(ORIGIN), holds()).unwrap();
    match &ended.outcome {
        Err(Refusal::NotLoggedIn(why)) => {
            assert!(why.contains("related to the login's page"), "{why}");
            assert!(why.contains("nothing was filled"), "{why}");
        }
        other => panic!("refused otherwise: {}", ended_as(other)),
    }
    assert!(inserted(&engine).is_empty(), "nothing filled");
}

/// The person's ruling of 2026-11-05: a window related to a login's page on another site stays while
/// the page holds what was filled, and closes once the page loads another document, the chat told.
#[test]
fn a_window_a_logins_page_opened_elsewhere_closes_once_the_page_is_done() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form_that(&engine, true, Twist::OpensElsewhere);
    let ended = browser.log_in(&login_at(ORIGIN), holds()).unwrap();
    assert!(ended.outcome.is_ok(), "{}", ended_as(&ended.outcome));
    assert_eq!(inserted(&engine), [FILLED]);
    let closed = || {
        engine
            .sent("Target.closeTarget")
            .iter()
            .any(|sent| sent.params["targetId"] == "PAGE-8")
    };
    let start = std::time::Instant::now();
    while !closed() {
        assert!(start.elapsed() < Duration::from_secs(5), "the window stays");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(
        crate::drive::lock(&browser.inner.state)
            .leaving_said
            .iter()
            .any(|said| said
                .contains("purlis closed 1 other window related to the page purlis logged in on")),
        "the chat is told"
    );
}

/// What a refusal says of a page that did not confirm it is held still, so a run that fails on a
/// machine nobody can reach says which page and which step: its kind, its opener, its frames, the
/// step and the wait, and no address. The refusal around it names the login's own site, which the
/// chat asked for; what is said of the page is the part from "a page of this browser".
fn refused_for_a_page(ended: &crate::drive::browser::login::LoginEnded) -> String {
    match &ended.outcome {
        Err(Refusal::NotLoggedIn(said)) => {
            let at = said
                .find("a page of this browser")
                .expect("it names the page");
            let page = said[at..]
                .strip_suffix("), so nothing was filled")
                .expect("it is what the login's refusal wraps")
                .to_owned();
            for address in ["http", "://", "fixture.test", "other.test", "about:"] {
                assert!(!page.contains(address), "{page} names {address}");
            }
            page
        }
        _ => panic!("{}", ended_as(&ended.outcome)),
    }
}

/// A page of another site, open and never told it is frozen.
fn a_site_page_that_stays_silent(engine: &Arc<Engine>) {
    engine.emit(
        "Target.targetCreated",
        json!({"targetInfo":{"targetId":"PAGE-6","type":"page","title":"","url":"http://other.test/","attached":false}}),
        None,
    );
    super::super::lock(&engine.model)
        .freezing
        .silent
        .insert("S-PAGE-6".to_owned());
}

#[test]
fn a_site_page_that_never_says_it_is_frozen_is_named_by_kind_and_step_in_the_refusal() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form(&engine, true);
    a_site_page_that_stays_silent(&engine);
    let _ = snapshot(&browser, 1);
    let ended = browser.log_in(&in_a_used_browser(), holds()).unwrap();
    let said = refused_for_a_page(&ended);
    assert!(
        said.starts_with("a page of this browser did not stay held still (site page, no opener, 1 frame: no freeze event, waited "),
        "{said}"
    );
    assert!(said.ends_with(" s)"), "{said}");
}

#[test]
fn a_page_whose_state_the_engine_will_not_read_says_which_error_in_the_refusal() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form(&engine, true);
    a_site_page_that_stays_silent(&engine);
    super::super::lock(&engine.model)
        .freezing
        .unreadable
        .insert("S-PAGE-6".to_owned());
    let _ = snapshot(&browser, 1);
    let ended = browser.log_in(&in_a_used_browser(), holds()).unwrap();
    let said = refused_for_a_page(&ended);
    assert!(
        said.contains("site page, no opener, 1 frame: watch not armed (read refused: CDP error -32000: Cannot find context with specified id)"),
        "{said}"
    );
}

#[test]
fn a_page_whose_state_is_never_answered_says_a_read_timed_out_in_the_refusal() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form(&engine, true);
    a_site_page_that_stays_silent(&engine);
    super::super::lock(&engine.model)
        .freezing
        .unanswered
        .insert("S-PAGE-6".to_owned());
    let _ = snapshot(&browser, 1);
    let ended = browser.log_in(&in_a_used_browser(), holds()).unwrap();
    let said = refused_for_a_page(&ended);
    assert!(
        said.contains("site page, no opener, 1 frame: a read timed out, waited "),
        "{said}"
    );
}

#[test]
fn a_popup_that_never_freezes_is_named_a_popup_with_an_opener() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form(&engine, true);
    engine.emit(
        "Target.targetCreated",
        json!({"targetInfo":{"targetId":"PAGE-6","type":"page","title":"","url":"http://other.test/","attached":false,"openerId":"PAGE-1"}}),
        None,
    );
    super::super::lock(&engine.model)
        .freezing
        .silent
        .insert("S-PAGE-6".to_owned());
    let _ = snapshot(&browser, 1);
    let ended = browser.log_in(&in_a_used_browser(), holds()).unwrap();
    let said = refused_for_a_page(&ended);
    assert!(
        said.contains("popup, has an opener, 1 frame: no freeze event, waited "),
        "{said}"
    );
}

#[test]
fn a_request_to_freeze_the_engine_refuses_is_named_with_the_page_and_the_error() {
    let (browser, engine) = browser_with(quick());
    as_a_login_form_that(&engine, true, Twist::WontHoldStill);
    let _ = snapshot(&browser, 1);
    let ended = browser.log_in(&in_a_used_browser(), holds()).unwrap();
    let said = refused_for_a_page(&ended);
    assert!(
        said.starts_with("a page of this browser would not hold still (site page, no opener, 2 frames: the engine would not take the request of freezing it (CDP error -32000)"),
        "{said}"
    );
}

#[test]
fn the_refusal_names_each_page_and_leaves_an_error_text_no_address() {
    use super::super::login::{Kind, Unconfirmed, not_held_said, said_of};
    let engine_said = said_of(&crate::cdp::CallError::Engine {
        code: -32000,
        message: "Navigation to intranet:8443 blocked".into(),
    });
    assert_eq!(engine_said, "CDP error -32000");
    let pages = [
        Unconfirmed::new(
            Kind::Blank,
            false,
            0,
            vec![],
            Some(Duration::from_millis(3000)),
        ),
        Unconfirmed::new(
            Kind::Extension,
            true,
            2,
            vec!["no freeze event".into(), "no freeze event".into()],
            Some(Duration::from_millis(10_250)),
        ),
    ];
    assert_eq!(
        not_held_said(&pages),
        "a page of this browser did not stay held still (page 1: blank page, no opener, 0 frames: no frame known, waited 3.0 s; page 2: extension page, has an opener, 2 frames: no freeze event in 2 frames, waited 10.2 s)"
    );
}

/// A page's cross-site frames live in processes of their own, each with a session that owns it:
/// a world made for such a frame on the page's session is refused as there being no such frame.
/// The login arms and reads every frame through the session that owns it.
fn with_a_frame_in_a_process_of_its_own(
    set: impl FnOnce(&mut super::Freezing),
) -> (super::StandIn, Arc<Engine>) {
    let (browser, engine) = browser_with(quick());
    as_a_login_form(&engine, true);
    {
        let mut model = super::super::lock(&engine.model);
        model.freezing.frames_owned = true;
        set(&mut model.freezing);
    }
    let _ = snapshot(&browser, 1);
    if super::super::lock(&engine.model).freezing.oopif_unannounced {
        // The driver never heard of the frame's session: it holds the frame as its page's own.
        let mut state = super::super::lock(&browser.inner.state);
        state.sessions.remove("S-PAYMENT");
        state
            .page_mut("PAGE-1")
            .and_then(|page| page.frames.get_mut("PAYMENT-FRAME"))
            .expect("the frame is known")
            .session = "S-PAGE-1".to_owned();
    }
    (browser, engine)
}

#[test]
fn a_frame_in_a_process_of_its_own_is_armed_and_read_through_the_session_that_owns_it() {
    let (browser, engine) = with_a_frame_in_a_process_of_its_own(|_| {});
    let ended = browser.log_in(&in_a_used_browser(), holds()).unwrap();
    assert!(ended.outcome.is_ok(), "{}", ended_as(&ended.outcome));
    let worlds = engine.sent("Page.createIsolatedWorld");
    assert!(
        worlds
            .iter()
            .any(|sent| sent.params["frameId"] == "PAYMENT-FRAME"
                && sent.session.as_deref() == Some("S-PAYMENT")),
        "the frame's world is made on its own session"
    );
}

#[test]
fn a_frame_whose_process_the_driver_was_never_told_of_is_attached_to_and_armed_there() {
    let (browser, engine) = with_a_frame_in_a_process_of_its_own(|freezing| {
        freezing.oopif_unannounced = true;
    });
    let ended = browser.log_in(&in_a_used_browser(), holds()).unwrap();
    assert!(ended.outcome.is_ok(), "{}", ended_as(&ended.outcome));
    assert!(
        engine
            .sent("Target.attachToTarget")
            .iter()
            .any(
                |sent| sent.params["targetId"] == "PAYMENT-FRAME" && sent.params["flatten"] == true
            )
    );
    assert!(!engine.sent("Storage.clearDataForOrigin").is_empty());
}

#[test]
fn a_frame_in_a_process_that_the_pages_freeze_does_not_reach_is_frozen_through_its_own_session() {
    let (browser, engine) = with_a_frame_in_a_process_of_its_own(|freezing| {
        freezing.oopif_apart = true;
    });
    let ended = browser.log_in(&in_a_used_browser(), holds()).unwrap();
    assert!(ended.outcome.is_ok(), "{}", ended_as(&ended.outcome));
    let all = super::super::lock(&engine.sent).clone();
    let frozen_own = all
        .iter()
        .position(|sent| {
            sent.method == "Page.setWebLifecycleState"
                && sent.params["state"] == "frozen"
                && sent.session.as_deref() == Some("S-PAYMENT")
        })
        .expect("frozen on the frame's own session");
    let cleared = all
        .iter()
        .position(|sent| sent.method == "Storage.clearDataForOrigin")
        .expect("cleared");
    assert!(frozen_own < cleared);
}

#[test]
fn a_frame_that_goes_while_it_is_armed_runs_nothing_and_does_not_fail_the_login() {
    let (browser, engine) = with_a_frame_in_a_process_of_its_own(|freezing| {
        freezing.oopif_unannounced = true;
        freezing.oopif_gone = true;
    });
    let ended = browser.log_in(&in_a_used_browser(), holds()).unwrap();
    assert!(ended.outcome.is_ok(), "{}", ended_as(&ended.outcome));
    assert!(!engine.sent("Storage.clearDataForOrigin").is_empty());
}

#[test]
fn a_frame_that_still_exists_and_cannot_be_reached_fails_the_login_before_anything_is_cleared() {
    let (browser, engine) = with_a_frame_in_a_process_of_its_own(|freezing| {
        freezing.oopif_unannounced = true;
        freezing.attach_refused = true;
    });
    let ended = browser.log_in(&in_a_used_browser(), holds()).unwrap();
    let Err(Refusal::NotLoggedIn(why)) = &ended.outcome else {
        panic!("{}", ended_as(&ended.outcome));
    };
    assert!(why.contains("watch not armed"), "{why}");
    assert!(engine.sent("Storage.clearDataForOrigin").is_empty());
    assert!(inserted(&engine).is_empty(), "nothing filled");
}
