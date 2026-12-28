// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A value a `purlis` command reads in a chat is told to the app** (#9917): sandboxed or not,
//! before the command has it, and printed only once the app took it.

use super::*;
use crate::hookwire::{Answer, Ask};
use crate::secrets::tells::{self, Told};

/// An app that takes every value it is told, and keeps them for the test.
fn an_app_that_hears_values(heard: Arc<Mutex<Vec<(u32, String)>>>) -> crate::hookwire::Answerer {
    Box::new(move |_, ask| match ask {
        Ask::VaultValueRead(read) => {
            heard.lock().unwrap().push((read.chat, read.value.clone()));
            Answer::Said {
                lines: Vec::new(),
                code: 0,
            }
        }
        _ => Answer::No {
            why: "not a value".into(),
        },
    })
}

/// `env` as a chat outside a sandbox has it.
fn unsandboxed(env: &[(String, String)]) -> Vec<(String, String)> {
    env.iter()
        .filter(|(name, _)| name != crate::hookwire::SANDBOXED_ENV)
        .cloned()
        .collect()
}

#[test]
fn a_value_a_command_reads_in_a_chat_is_told_to_the_app_in_a_sandbox_or_out_of_one() {
    let project = project();
    let heard = Arc::new(Mutex::new(Vec::new()));
    let (_dir, _reading, env) = an_app_answering(
        Box::new(|_, _, writer| not_answered(writer)),
        an_app_that_hears_values(Arc::clone(&heard)),
        Arc::new(AtomicBool::new(false)),
    );
    for env in [unsandboxed(&env), env] {
        let ctx = chat_ctx(project.path(), &env);
        let vault = cmd::provider(&ctx, "team").unwrap();
        assert_eq!(*cmd::get_value(&ctx, &vault, "TOKEN").unwrap(), TOKEN);
        assert_eq!(
            std::mem::take(&mut *heard.lock().unwrap()),
            [(7, TOKEN.to_owned())]
        );
    }
}

#[test]
fn a_value_a_command_stores_in_a_chat_is_told_to_the_app() {
    let project = project();
    let heard = Arc::new(Mutex::new(Vec::new()));
    let (_dir, _reading, env) = an_app_answering(
        Box::new(|_, _, writer| not_answered(writer)),
        an_app_that_hears_values(Arc::clone(&heard)),
        Arc::new(AtomicBool::new(false)),
    );
    let ctx = chat_ctx(project.path(), &unsandboxed(&env));
    let vault = cmd::provider(&ctx, "team").unwrap();
    cmd::set_value(&ctx, &vault, "NEW", "stored-in-a-chat-6k").unwrap();
    assert_eq!(
        *heard.lock().unwrap(),
        [(7, "stored-in-a-chat-6k".to_owned())]
    );
}

/// What `secret get --reveal --force` of `TOKEN` does in the chat `env` is of: its code, and what it
/// printed.
fn revealed(root: &Path, env: &[(String, String)]) -> (i32, String, Rec) {
    let ctx = chat_ctx(root, env);
    let mut rec = Rec::default();
    let code = cmd::get(&ctx, "team", "TOKEN", true, true, &mut rec);
    (code, rec.out(), rec)
}

#[test]
fn a_value_is_printed_in_a_chat_once_the_app_took_it_and_not_where_it_did_not() {
    let project = project();
    let heard = Arc::new(Mutex::new(Vec::new()));
    let (_dir, _reading, env) = an_app_answering(
        Box::new(|_, _, writer| not_answered(writer)),
        an_app_that_hears_values(Arc::clone(&heard)),
        Arc::new(AtomicBool::new(false)),
    );
    let env = unsandboxed(&env);
    let (code, printed, _) = revealed(project.path(), &env);
    assert_eq!((code, printed), (0, format!("{TOKEN}\n")));
    assert_eq!(heard.lock().unwrap().last(), Some(&(7, TOKEN.to_owned())));

    // An app that answers no, one that is gone, and a chat that does not say which it is.
    let (_no_dir, _no_reading, no) = an_app_answering(
        Box::new(|_, _, writer| not_answered(writer)),
        Box::new(|_, _| Answer::No {
            why: "it has no more room".into(),
        }),
        Arc::new(AtomicBool::new(false)),
    );
    let gone = env.iter().map(|(name, value)| {
        let gone = name == crate::hookwire::SOCKET_ENV;
        let value = if gone {
            format!("{value}.gone")
        } else {
            value.clone()
        };
        (name.clone(), value)
    });
    let unnamed = env
        .iter()
        .filter(|(name, _)| name != crate::hookwire::CHAT_ENV);
    for env in [unsandboxed(&no), gone.collect(), unnamed.cloned().collect()] {
        let (code, printed, rec) = revealed(project.path(), &env);
        assert_eq!((code, printed), (1, String::new()));
        let said = rec.said();
        assert!(
            said.contains("not printed") && !said.contains(TOKEN),
            "{said}"
        );
    }

    // Outside a chat there is no window to mask it.
    let (code, printed, _) = revealed(project.path(), &[]);
    assert_eq!((code, printed), (0, format!("{TOKEN}\n")));
}

#[test]
fn a_value_the_app_does_not_take_is_not_printed_in_a_chat() {
    let project = project();
    let long = "Lw4 ".repeat(crate::hookwire::A_VALUE_TOLD_IS_AT_MOST / 4 + 1);
    let heard = Arc::new(Mutex::new(Vec::new()));
    let (_dir, _reading, env) = an_app_answering(
        Box::new(|_, _, writer| not_answered(writer)),
        an_app_that_hears_values(Arc::clone(&heard)),
        Arc::new(AtomicBool::new(false)),
    );
    let ctx = chat_ctx(project.path(), &unsandboxed(&env));
    assert!(tells::before_it_is_printed(&ctx, &long).is_err());
    // The app hears that there was one, and none of it.
    assert_eq!(*heard.lock().unwrap(), [(7, String::new())]);
    // One too short for any mask is printed as it is.
    assert!(tells::before_it_is_printed(&ctx, "q7z").is_ok());
}

#[test]
fn a_value_is_read_all_the_same_where_no_app_takes_it() {
    let project = project();
    let heard = Arc::new(Mutex::new(Vec::new()));
    let (_dir, _reading, env) = an_app_answering(
        Box::new(|_, _, writer| not_answered(writer)),
        // One older than the line: it answers no.
        Box::new(|_, _| Answer::No {
            why: "not known".into(),
        }),
        Arc::new(AtomicBool::new(false)),
    );
    let without = |left_out: &str| -> Vec<(String, String)> {
        env.iter()
            .filter(|(name, _)| name != left_out)
            .cloned()
            .collect()
    };
    let gone: Vec<(String, String)> = env
        .iter()
        .map(|(name, value)| match name.as_str() {
            crate::hookwire::SOCKET_ENV => (name.clone(), format!("{value}.gone")),
            _ => (name.clone(), value.clone()),
        })
        .collect();
    for env in [
        env.clone(),
        gone,
        without(crate::hookwire::SOCKET_ENV),
        without(crate::hookwire::CHAT_ENV),
    ] {
        let ctx = chat_ctx(project.path(), &env);
        assert_ne!(tells::the_app(&ctx, TOKEN), Told::Taken);
        let vault = cmd::provider(&ctx, "team").unwrap();
        assert_eq!(*cmd::get_value(&ctx, &vault, "TOKEN").unwrap(), TOKEN);
    }
    // Nor does what the app itself reads for a chat go round by its own socket.
    let (_dir, _reading, env) = an_app_answering(
        Box::new(|_, _, writer| not_answered(writer)),
        an_app_that_hears_values(Arc::clone(&heard)),
        Arc::new(AtomicBool::new(false)),
    );
    let ctx = chat_ctx(project.path(), &env).for_a_chat();
    assert_eq!(tells::the_app(&ctx, TOKEN), Told::NotToTell);
    assert!(heard.lock().unwrap().is_empty());
}

#[test]
fn a_line_that_tells_a_value_never_says_it_in_a_log() {
    let ask = Ask::VaultValueRead(crate::hookwire::VaultValueReadAsk {
        chat: 7,
        value: TOKEN.to_owned(),
        kept_at_home: false,
    });
    let said = format!("{ask:?}");
    assert!(said.contains('7') && !said.contains(TOKEN), "{said}");
}
