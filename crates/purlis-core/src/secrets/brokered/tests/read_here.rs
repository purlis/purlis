// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A vault read a sandboxed chat makes in its own process leaves a line in the app's log**
//! (#9897): a `secret exec` no app took tells the app which vault and which key names, never a
//! value, and the chat's own process, which cannot write that log, says nothing else.

use super::*;

/// An app that takes no `secret exec` and records every line it is told of a read here.
fn an_app_that_hears_reads_here(
    heard: Arc<Mutex<Vec<crate::hookwire::VaultReadHereAsk>>>,
) -> crate::hookwire::Answerer {
    Box::new(move |_, ask| match ask {
        crate::hookwire::Ask::VaultReadHere(read) => {
            heard.lock().unwrap().push(read);
            crate::hookwire::Answer::Said {
                lines: Vec::new(),
                code: 0,
            }
        }
        _ => crate::hookwire::Answer::No {
            why: "not a read here".into(),
        },
    })
}

#[test]
fn a_secret_exec_no_app_took_tells_the_apps_log_its_vault_and_keys_and_never_a_value() {
    let project = project();
    let heard = Arc::new(Mutex::new(Vec::new()));
    let (_dir, _reading, env) = an_app_answering(
        Box::new(|_, _, writer| not_answered(writer)),
        an_app_that_hears_reads_here(Arc::clone(&heard)),
        Arc::new(AtomicBool::new(false)),
    );
    let ctx = chat_ctx(project.path(), &env);
    let req = Request {
        vault: "team".into(),
        env: vec!["X=TOKEN".into(), "Y=TOKEN".into()],
        file: vec!["KUBE=KUBECONFIG".into()],
        command: sh(r#"test -n "$X" && echo local"#),
        ..Request::default()
    };
    let mut rec = Rec::default();
    assert_eq!(exec::exec(&ctx, &req, &mut rec), 0, "{:?}", rec.said);
    assert_eq!(String::from_utf8_lossy(&rec.out), "local\n");

    let heard = heard.lock().unwrap();
    assert_eq!(
        *heard,
        [crate::hookwire::VaultReadHereAsk {
            chat: 7,
            vault: "team".into(),
            keys: vec!["KUBECONFIG".into(), "TOKEN".into()],
        }]
    );
    let line =
        serde_json::to_string(&crate::hookwire::Ask::VaultReadHere(heard[0].clone())).unwrap();
    assert!(
        !line.contains(TOKEN) && !line.contains("k8s-s3cret"),
        "{line}"
    );
}

#[test]
fn a_secret_exec_the_app_ran_tells_nothing_of_a_read_here() {
    let project = project();
    let heard = Arc::new(Mutex::new(Vec::new()));
    let (_dir, _reading, env) = an_app_answering(
        the_app_runs_it(project.path()),
        an_app_that_hears_reads_here(Arc::clone(&heard)),
        Arc::new(AtomicBool::new(false)),
    );
    let ctx = chat_ctx(project.path(), &env);
    let req = Request {
        vault: "team".into(),
        env: vec!["X=TOKEN".into()],
        command: sh(r#"test -n "$X" && echo ran"#),
        ..Request::default()
    };
    let mut rec = Rec::default();
    assert_eq!(exec::exec(&ctx, &req, &mut rec), 0, "{:?}", rec.said);
    assert!(heard.lock().unwrap().is_empty());
}

#[test]
fn only_a_sandboxed_chat_tells_the_app_of_a_read_here() {
    let project = project();
    let heard = Arc::new(Mutex::new(Vec::new()));
    let (_dir, _reading, env) = an_app_answering(
        Box::new(|_, _, writer| not_answered(writer)),
        an_app_that_hears_reads_here(Arc::clone(&heard)),
        Arc::new(AtomicBool::new(false)),
    );
    let keys = ["TOKEN".to_owned()];
    let not = || crate::secrets::setup::Sandboxed::No;
    let yes = || crate::secrets::setup::Sandboxed::Yes;

    // The mark says so.
    let marked = chat_ctx(project.path(), &env);
    assert!(read_here_where(&marked, "team", &keys, &not));

    // No mark: where the process runs decides, as it does for a `secret exec`.
    let mut unmarked = env.clone();
    unmarked.retain(|(k, _)| k != crate::hookwire::SANDBOXED_ENV);
    let unmarked = chat_ctx(project.path(), &unmarked);
    assert!(!read_here_where(&unmarked, "team", &keys, &not));
    assert!(read_here_where(&unmarked, "team", &keys, &yes));

    // No chat named, or no socket: nobody to tell.
    let mut nameless = env.clone();
    nameless.retain(|(k, _)| k != crate::hookwire::CHAT_ENV);
    assert!(!read_here_where(
        &chat_ctx(project.path(), &nameless),
        "team",
        &keys,
        &yes
    ));
    let gone: Vec<(String, String)> = env
        .iter()
        .map(|(k, v)| match k.as_str() {
            crate::hookwire::SOCKET_ENV => (k.clone(), format!("{v}.gone")),
            _ => (k.clone(), v.clone()),
        })
        .collect();
    assert!(!read_here_where(
        &chat_ctx(project.path(), &gone),
        "team",
        &keys,
        &yes
    ));

    assert_eq!(
        heard.lock().unwrap().len(),
        2,
        "the two sandboxed reads alone"
    );
}

#[test]
fn the_keys_a_secret_exec_names_are_read_from_each_flag_sorted_and_once_each() {
    let req = Request {
        vault: "team".into(),
        env: vec!["X=TOKEN".into(), "BROKEN".into()],
        file: vec!["KUBE=KUBECONFIG".into(), "AGAIN=TOKEN".into()],
        dotenv: vec!["ENVS=DB_URL:db.url".into(), "ENVS=NOKEY".into()],
        ..Request::default()
    };
    assert_eq!(exec::keys_asked(&req), ["KUBECONFIG", "TOKEN", "db.url"]);
}

#[test]
fn a_value_with_characters_no_key_name_has_is_never_sent() {
    let project = project();
    let heard = Arc::new(Mutex::new(Vec::new()));
    let (_dir, _reading, env) = an_app_answering(
        Box::new(|_, _, writer| not_answered(writer)),
        an_app_that_hears_reads_here(Arc::clone(&heard)),
        Arc::new(AtomicBool::new(false)),
    );
    let ctx = chat_ctx(project.path(), &env);
    let req = Request {
        vault: "team".into(),
        // A token pasted for a key name holds characters no key name has.
        env: vec![
            "X=TOKEN".into(),
            "GH=ghp/live+s3cret==".into(),
            "Y=has space".into(),
            "Z=\u{202e}KEY".into(),
        ],
        command: sh("true"),
        ..Request::default()
    };
    let mut rec = Rec::default();
    let _ = exec::exec(&ctx, &req, &mut rec);
    let heard = heard.lock().unwrap();
    assert_eq!(heard.len(), 1, "{:?}", rec.said);
    assert_eq!(heard[0].keys, ["TOKEN"]);
}

/// A value shaped like a key name: letters, digits and an underscore up front.
const KEY_SHAPED: &str = "_tok3nLive9q2Zx7Rm4Wd8";

#[test]
fn a_key_shaped_value_typed_where_a_key_belongs_is_named_only_if_the_vault_holds_it() {
    let project = project();
    let heard = Arc::new(Mutex::new(Vec::new()));
    let (_dir, _reading, env) = an_app_answering(
        Box::new(|_, _, writer| not_answered(writer)),
        an_app_that_hears_reads_here(Arc::clone(&heard)),
        Arc::new(AtomicBool::new(false)),
    );
    let ctx = chat_ctx(project.path(), &env);
    let typed = format!("{KEY_SHAPED}2");
    for req in [
        Request {
            vault: "team".into(),
            env: vec!["X=TOKEN".into(), format!("DEPLOY_TOKEN={KEY_SHAPED}")],
            command: sh("true"),
            ..Request::default()
        },
        Request {
            vault: "team".into(),
            env: vec!["X=TOKEN".into()],
            dotenv: vec![format!("NAME=file:{typed}")],
            command: sh("true"),
            ..Request::default()
        },
    ] {
        let mut rec = Rec::default();
        let _ = exec::exec(&ctx, &req, &mut rec);
    }
    let heard = heard.lock().unwrap();
    assert_eq!(heard.len(), 2, "{heard:?}");
    // The chat cannot tell a key-shaped value from a key, so it sends what was typed...
    assert_eq!(heard[0].keys, ["TOKEN", KEY_SHAPED]);
    assert_eq!(heard[1].keys, ["TOKEN", typed.as_str()]);
    // ...and what the app's line names is only what the vault holds, the rest counted.
    for read in heard.iter() {
        assert_eq!(
            names_the_vault_holds(&ctx, "team", &read.keys),
            (vec!["TOKEN".to_owned()], 1)
        );
    }
}

#[test]
fn a_vault_that_cannot_be_listed_holds_none_of_the_names_a_line_would_carry() {
    let project = project();
    let ctx = Ctx::new(project.path(), Env::of(&[]));
    let named = vec!["TOKEN".to_owned(), KEY_SHAPED.to_owned()];
    assert_eq!(names_the_vault_holds(&ctx, "nowhere", &named), (vec![], 2));
}

#[test]
fn a_line_carries_at_most_its_named_limit_of_key_names_and_each_within_a_key_names_length() {
    let many: Vec<String> = (0..crate::hookwire::A_READ_HERE_NAMES_AT_MOST + 5)
        .map(|n| format!("KEY_{n:03}"))
        .collect();
    let told = names_told(&many);
    assert_eq!(told.len(), crate::hookwire::A_READ_HERE_NAMES_AT_MOST);
    assert_eq!(told[0], "KEY_000");

    let long = "K".repeat(crate::secrets::needs::MOST_KEY_BYTES + 1);
    let edge = "K".repeat(crate::secrets::needs::MOST_KEY_BYTES);
    assert_eq!(names_told(&[long, edge.clone()]), [edge]);
}

/// A project whose app issued chat 7 its token and is gone: the hook socket is the project's own,
/// `.purlis/app/hooks.sock`, nothing listens on it, and the chat's read-here folder is made, as
/// the host makes it before the chat starts (#9961).
fn no_app_listening(
    root: &Path,
) -> (
    Vec<(String, String)>,
    std::path::PathBuf,
    std::path::PathBuf,
) {
    use crate::hookwire::{ChatToken, spool};
    let app = root.join(".purlis/app");
    std::fs::create_dir_all(&app).unwrap();
    let socket = app.join("hooks.sock");
    let token = ChatToken::from("7a".repeat(32).as_str());
    spool::remember(&spool::dir_for(&socket), 7, &token).unwrap();
    let folder = crate::secrets::readherespool::folder_for(&socket, &token).unwrap();
    crate::secrets::readherespool::ready(&folder).unwrap();
    let env = vec![
        ("PATH".to_owned(), "/usr/bin:/bin".to_owned()),
        (crate::hookwire::SANDBOXED_ENV.to_owned(), "1".to_owned()),
        (
            crate::hookwire::SOCKET_ENV.to_owned(),
            socket.display().to_string(),
        ),
        (crate::hookwire::CHAT_ENV.to_owned(), "7".to_owned()),
        (
            crate::hookwire::TOKEN_ENV.to_owned(),
            token.expose().to_owned(),
        ),
    ];
    (env, socket, folder)
}

#[test]
fn a_secret_exec_while_no_app_listens_leaves_a_line_the_app_reads_on_its_next_read() {
    use crate::secrets::readherespool::{Heard, drain};
    let project = project();
    let (env, socket, folder) = no_app_listening(project.path());
    let ctx = chat_ctx(project.path(), &env);
    let req = Request {
        vault: "team".into(),
        env: vec!["X=TOKEN".into()],
        file: vec!["KUBE=KUBECONFIG".into()],
        command: sh(r#"test -n "$X" && echo local"#),
        ..Request::default()
    };
    let mut rec = Rec::default();
    assert_eq!(exec::exec(&ctx, &req, &mut rec), 0, "{:?}", rec.said);
    assert_eq!(String::from_utf8_lossy(&rec.out), "local\n");
    assert_eq!(
        std::fs::read_dir(&folder).unwrap().count(),
        1,
        "the line is kept for the app"
    );

    let mut heard = Vec::new();
    drain(&socket, &mut |item| heard.push(item)).unwrap();
    assert_eq!(
        heard,
        [Heard::Claim(crate::hookwire::VaultReadHereAsk {
            chat: 7,
            vault: "team".into(),
            keys: vec!["KUBECONFIG".into(), "TOKEN".into()],
        })]
    );
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0, "read once");
}

#[test]
fn a_value_never_reaches_the_read_here_spool() {
    let project = project();
    let (env, _socket, folder) = no_app_listening(project.path());
    let ctx = chat_ctx(project.path(), &env);
    let req = Request {
        vault: "team".into(),
        // A value pasted where a key belongs, beside the real keys.
        env: vec![
            "X=TOKEN".into(),
            format!("Y={TOKEN}"),
            "Z=ghp/live+s3cret==".into(),
        ],
        file: vec!["KUBE=KUBECONFIG".into()],
        command: sh("true"),
        ..Request::default()
    };
    let mut rec = Rec::default();
    let _ = exec::exec(&ctx, &req, &mut rec);
    let kept: Vec<String> = std::fs::read_dir(&folder)
        .unwrap()
        .map(|entry| std::fs::read_to_string(entry.unwrap().path()).unwrap())
        .collect();
    assert_eq!(kept.len(), 1, "{:?}", rec.said);
    for text in &kept {
        for value in [TOKEN, "k8s-s3cret", "apiVersion", "ghp/live", "s3cret=="] {
            assert!(!text.contains(value), "{value} in {text}");
        }
    }
}

#[test]
fn an_app_that_listens_and_refuses_the_line_has_nothing_kept() {
    let project = project();
    let (_dir, _reading, env) = an_app_answering(
        Box::new(|_, _, writer| not_answered(writer)),
        Box::new(|_, _| crate::hookwire::Answer::No {
            why: "refused".into(),
        }),
        Arc::new(AtomicBool::new(false)),
    );
    let (_, socket, folder) = no_app_listening(project.path());
    let ctx = chat_ctx(project.path(), &env);
    assert!(!read_here_where(
        &ctx,
        "team",
        &["TOKEN".to_owned()],
        &|| crate::secrets::setup::Sandboxed::Yes
    ));
    // The app said no: nothing is kept to be read as if it had been away, here or anywhere.
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0);
    let mut heard = Vec::new();
    crate::secrets::readherespool::drain(&socket, &mut |item| heard.push(item)).unwrap();
    assert!(heard.is_empty(), "{heard:?}");
}
