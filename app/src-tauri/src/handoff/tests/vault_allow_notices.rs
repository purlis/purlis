// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A refusal the app makes itself, of a vault the chat's persona may not use, raises that
//! vault's Notice** (#8583), driven through a held project as a chat's call is: a browser login
//! on this machine (`chatbrowsers::login_of`) and on a pool's runner
//! (`chatbrowsers::pool_login_of`), and a `secret_ask` line (`secretasks::asked`). Each test is
//! red where its call site leaves the refusal as the core said it.

use std::sync::Arc;

use purlis_session_protocol::session::RunSandbox;

use super::*;
use crate::vaultroute::VaultRefused;

/// The vault steward's login reads: tagged for devops, not steward.
const VAULT: &str = "devops";

/// Steward's browser login `qa-login`, whose password is in [`VAULT`].
const SETTINGS: &str = "[sandbox]\nmode = \"on\"\n\n[sandbox.personas.steward]\ntools = { qa-login = \
                        { vault = \"devops\", browser = \"https://qa.example.test/login\", key = \
                        \"pass\" } }\n";

/// A held project whose window is told each vault Notice raised, into what it answers.
fn held_telling() -> (Plane, Planes, Arc<Held>, Arc<Mutex<Vec<VaultRefused>>>) {
    let plane = Plane::new().a_persona("steward", "");
    std::fs::write(
        plane.root.join("vaults.json"),
        r#"{"vaults": {"devops": {"provider": "plain-file", "config": {"file": "d.json"}, "persona": "devops"}}}"#,
    )
    .expect("a registry");
    std::fs::write(plane.root.join("d.json"), r#"{"pass": "p4ss-word"}"#).expect("the vault");
    let heard = Arc::new(Mutex::new(Vec::new()));
    let into = Arc::clone(&heard);
    let host = Pretend::default();
    let planes = planes_on(&host).telling_vault_refusals(Arc::new(move |one: VaultRefused| {
        into.lock().unwrap().push(one);
    }));
    let id = planes.open(&plane.root);
    let held = planes.held(&id).expect("held");
    (plane, planes, held, heard)
}

/// A chat as steward, its run recorded as `ran`, once steward's login is declared and allowed on
/// this machine.
fn a_steward_chat(held: &Held, plane: &Plane, ran: RunSandbox) -> u32 {
    let start = purlis_core::start::Start {
        profile: Some("work".to_owned()),
        persona: Some("steward".to_owned()),
        name: "1".to_owned(),
        cwd: Some(plane.root.clone()),
        made: if crate::sandboxing::claude_is_wrapped_here_for_tests() {
            purlis_core::sandbox::Made::Window
        } else {
            purlis_core::sandbox::Made::default()
        },
        ..Default::default()
    };
    let ready = purlis_core::start::ready(&start, &plane.root).expect("the chat starts");
    let chat = Chat {
        program: ready.program.clone(),
        cwd: ready.cwd.clone(),
        name: "1".to_owned(),
        resume: ready.session.clone(),
        profile: Some("work".to_owned()),
        persona: Some("steward".to_owned()),
        ..Default::default()
    };
    let session = held
        .chats()
        .start_ready(&chat, &ready, STARTING)
        .expect("it runs");
    // Declared after the start, so how it starts is the plane's as every other test's is; the
    // login reads them at the call.
    std::fs::write(plane.root.join(purlis_core::plane::MANIFEST), SETTINGS).expect("settings");
    let locks = purlis_core::sandbox::policy::Locks::of(&plane.root);
    let digest = purlis_core::sandbox::persona::digest_in(&plane.root, SETTINGS, "steward", &locks)
        .expect("a digest");
    purlis_core::sandbox::local::allow_persona_hosts(&plane.root, "steward", &digest)
        .expect("allowed here");
    // Its tools read from the settings at the call, as for a chat with no record of an armed
    // start: no confines held.
    held.chats().runs_as_recorded(session, None, Some(ran));
    session
}

/// The window heard one Notice, for [`VAULT`] and `chat`, and the refusals hold it.
fn one_notice_raised(held: &Held, heard: &Mutex<Vec<VaultRefused>>, chat: u32) {
    let raised = heard.lock().unwrap().clone();
    assert_eq!(raised.len(), 1, "one Notice: {raised:?}");
    assert_eq!((raised[0].session, raised[0].vault.as_str()), (chat, VAULT));
    assert_eq!(raised[0].persona, "steward");
    assert!(held.vault_refusals().holds(chat, VAULT));
}

#[test]
fn a_browser_login_refused_for_its_vault_raises_the_vaults_notice() {
    let (plane, _planes, held, heard) = held_telling();
    let chat = a_steward_chat(&held, &plane, RunSandbox::Off);

    let Err(why) = crate::chatbrowsers::login_of(&held, chat, "qa-login") else {
        panic!("refused");
    };

    one_notice_raised(&held, &heard, chat);
    assert!(
        why.ends_with(&crate::vaultroute::waiting_said(VAULT)),
        "{why}"
    );
    assert!(!why.contains("p4ss-word"), "{why}");
}

#[test]
fn a_pool_browser_login_refused_for_its_vault_raises_the_vaults_notice() {
    let (plane, _planes, held, heard) = held_telling();
    // On a pool's runner, in its sandbox: the login is read as declared and allowed here.
    let chat = a_steward_chat(&held, &plane, RunSandbox::By("seatbelt".to_owned()));
    let browse = purlis_core::hookwire::BrowseAsk {
        chat,
        browser: None,
        call_id: "c1".to_owned(),
        asked: purlis_core::hookwire::Browsing::LogIn {
            login: "qa-login".into(),
            suggested: None,
            start: None,
        },
        waited: false,
    };

    let Err(why) = crate::chatbrowsers::pool_login_of(&held, &browse, "qa-login", "lab", 1_000)
    else {
        panic!("refused");
    };

    one_notice_raised(&held, &heard, chat);
    assert!(
        why.ends_with(&crate::vaultroute::waiting_said(VAULT)),
        "{why}"
    );
}

#[test]
fn a_secret_ask_into_a_vault_the_persona_may_not_use_raises_the_vaults_notice() {
    let (plane, _planes, held, heard) = held_telling();
    let chat = a_steward_chat(&held, &plane, RunSandbox::Off);
    let line = purlis_core::secrets::ask::SecretAsk {
        chat,
        key: "pass".to_owned(),
        purpose: "log in to QA".to_owned(),
        vault: Some(VAULT.to_owned()),
        replace: None,
        program: None,
    };

    let said = crate::secretasks::asked(&held, &line);

    assert_eq!(
        said,
        purlis_core::hookwire::Answer::Secret(purlis_core::secrets::ask::Said::AllowAsked {
            vault: VAULT.to_owned(),
            key: "pass".to_owned(),
        })
    );
    one_notice_raised(&held, &heard, chat);
    assert!(held.secret_asks().open().is_empty(), "no fill is asked");
}
