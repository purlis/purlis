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
    let heard_it = |told| matches!(told, ReadHere::Heard);
    let nobody = |told| matches!(told, ReadHere::Nobody);
    assert!(heard_it(read_here_where(&marked, "team", &keys, &not)));

    // No mark: where the process runs decides, as it does for a `secret exec`.
    let mut unmarked = env.clone();
    unmarked.retain(|(k, _)| k != crate::hookwire::SANDBOXED_ENV);
    let unmarked = chat_ctx(project.path(), &unmarked);
    assert!(nobody(read_here_where(&unmarked, "team", &keys, &not)));
    assert!(heard_it(read_here_where(&unmarked, "team", &keys, &yes)));

    // No chat named, or no socket: nobody to tell.
    let mut nameless = env.clone();
    nameless.retain(|(k, _)| k != crate::hookwire::CHAT_ENV);
    assert!(nobody(read_here_where(
        &chat_ctx(project.path(), &nameless),
        "team",
        &keys,
        &yes
    )));
    let gone: Vec<(String, String)> = env
        .iter()
        .map(|(k, v)| match k.as_str() {
            crate::hookwire::SOCKET_ENV => (k.clone(), format!("{v}.gone")),
            _ => (k.clone(), v.clone()),
        })
        .collect();
    assert!(!heard_it(read_here_where(
        &chat_ctx(project.path(), &gone),
        "team",
        &keys,
        &yes
    )));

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
/// `.purlis/app/hooks.sock`, nothing listens on it, and the chat's read-here folder is made in the
/// app's data folder and named to it, as its start does before the chat runs (#9961).
struct Away {
    env: Vec<(String, String)>,
    /// The project's folder of the read-here spool, and the hook spool its keys are in.
    spooled: std::path::PathBuf,
    keys: std::path::PathBuf,
    folder: std::path::PathBuf,
    _data: tempfile::TempDir,
}

/// What chat 7's prompt key repeats.
const PROMPT_KEY: &str = "9c";

fn no_app_listening(root: &Path) -> Away {
    use crate::hookwire::{ChatToken, spool};
    use crate::secrets::readherespool;
    let app = root.join(".purlis/app");
    std::fs::create_dir_all(&app).unwrap();
    let socket = app.join("hooks.sock");
    let token = ChatToken::from("7a".repeat(32).as_str());
    let keys = spool::dir_for(&socket);
    spool::remember(&keys, 7, &token).unwrap();
    let data = tempfile::tempdir().unwrap();
    let spool = crate::hoststart::read_here_in(data.path());
    let prompt_key = crate::skillspan::PromptSalt::of_key(&PROMPT_KEY.repeat(32));
    let folder = crate::hoststart::read_here_folder(
        Some(&spool),
        root,
        Some("01J9CHAT000000000000000007"),
        prompt_key.as_ref(),
        Some(&socket),
        Some("devops"),
        Some(7),
    )
    .expect("its folder");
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
        (
            crate::hookwire::PROMPT_KEY_ENV.to_owned(),
            PROMPT_KEY.repeat(32),
        ),
        (
            crate::hookwire::READ_HERE_ENV.to_owned(),
            folder.display().to_string(),
        ),
    ];
    Away {
        env,
        spooled: readherespool::project_in(&spool, root),
        keys,
        folder,
        _data: data,
    }
}

impl Away {
    fn kept(&self) -> usize {
        std::fs::read_dir(&self.folder).unwrap().count()
    }

    /// What the app hears on its next read.
    fn heard(&self) -> Vec<crate::secrets::readherespool::Heard> {
        let mut heard = Vec::new();
        crate::secrets::readherespool::drain(&self.spooled, &self.keys, &mut |item| {
            heard.push(item);
        })
        .unwrap();
        heard
    }
}

/// The one claim of chat 7, started as `devops`, that it read `keys` of `vault`.
fn claimed(vault: &str, keys: &[&str]) -> [crate::secrets::readherespool::Heard; 1] {
    [crate::secrets::readherespool::Heard::Claim(
        crate::hookwire::VaultReadHereAsk {
            chat: 7,
            vault: vault.into(),
            keys: keys.iter().map(|key| (*key).to_owned()).collect(),
        },
        crate::secrets::readherespool::StartedAs::As(Some("devops".to_owned())),
    )]
}

#[test]
fn a_secret_exec_while_no_app_listens_leaves_a_line_the_app_reads_on_its_next_read() {
    let project = project();
    let away = no_app_listening(project.path());
    let ctx = chat_ctx(project.path(), &away.env);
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
    assert_eq!(away.kept(), 1, "the line is kept for the app");
    assert_eq!(away.heard(), claimed("team", &["KUBECONFIG", "TOKEN"]));
    assert_eq!(away.kept(), 0, "read once");
}

/// The session host holds the hook socket while no window does, and answers the line that nobody
/// hears it: the app is away then as much as where nothing listens.
#[test]
fn a_line_the_session_host_hears_with_no_window_there_is_kept_as_one_nobody_heard() {
    let project = project();
    let away = no_app_listening(project.path());
    for said in [
        crate::hookwire::relay::NOBODY_HEARS,
        crate::hookwire::NOTHING_ANSWERS,
    ] {
        let (_dir, _reading, host) = an_app_answering(
            Box::new(|_, _, writer| not_answered(writer)),
            Box::new(move |_, _| crate::hookwire::Answer::No { why: said.into() }),
            Arc::new(AtomicBool::new(false)),
        );
        let mut env = host;
        env.push((
            crate::hookwire::PROMPT_KEY_ENV.to_owned(),
            PROMPT_KEY.repeat(32),
        ));
        env.push((
            crate::hookwire::READ_HERE_ENV.to_owned(),
            away.folder.display().to_string(),
        ));
        let ctx = chat_ctx(project.path(), &env);
        let req = Request {
            vault: "team".into(),
            env: vec!["X=TOKEN".into()],
            command: sh("true"),
            ..Request::default()
        };
        let mut rec = Rec::default();
        assert_eq!(exec::exec(&ctx, &req, &mut rec), 0, "{:?}", rec.said);
        assert_eq!(away.kept(), 1, "{said}");
        // Signed with that host's token, which this project's keys do not hold.
        away.heard();
        assert_eq!(away.kept(), 0);
    }
}

#[test]
fn a_value_never_reaches_the_read_here_spool() {
    let project = project();
    let away = no_app_listening(project.path());
    let ctx = chat_ctx(project.path(), &away.env);
    let req = Request {
        vault: "team".into(),
        // Values pasted where a key belongs, one shaped like a key, beside the real keys.
        env: vec![
            "X=TOKEN".into(),
            format!("Y={KEY_SHAPED}"),
            "Z=ghp/live+s3cret==".into(),
        ],
        file: vec!["KUBE=KUBECONFIG".into()],
        command: sh("true"),
        ..Request::default()
    };
    let mut rec = Rec::default();
    assert_ne!(
        exec::exec(&ctx, &req, &mut rec),
        0,
        "a key it does not hold"
    );
    let kept: Vec<String> = std::fs::read_dir(&away.folder)
        .unwrap()
        .map(|entry| std::fs::read_to_string(entry.unwrap().path()).unwrap())
        .collect();
    assert_eq!(kept.len(), 1, "{:?}", rec.said);
    for text in &kept {
        for value in [
            TOKEN,
            KEY_SHAPED,
            "k8s-s3cret",
            "apiVersion",
            "ghp/live",
            "s3cret==",
        ] {
            assert!(!text.contains(value), "{value} in {text}");
        }
    }
    // The read was tried, and which vault it was of is still said; no key was resolved whole.
    assert_eq!(away.heard(), claimed("team", &[]));
}

/// The names come from the keys the exec resolved: the vault's own program is run to read those,
/// and never once more to list what it holds.
#[test]
fn a_kept_line_runs_the_vaults_program_for_nothing_but_the_keys_the_exec_reads() {
    let project = project();
    let away = no_app_listening(project.path());
    std::fs::write(
        project.path().join("vaults.json"),
        serde_json::json!({ "vaults": {
            "op": {"provider": "1password", "config": {"op-vault": "Fixture"}},
        }})
        .to_string(),
    )
    .unwrap();
    crate::secrets::program::stand_ins_live_in_temp_folders();
    let bin = tempfile::tempdir().unwrap();
    let ran = bin.path().join("ran");
    stand_in::program(
        bin.path(),
        "op",
        &format!(
            "#!/bin/sh\necho \"$1\" >> '{}'\n[ \"$1\" = read ] || exit 1\nprintf %s a-fixture\n",
            ran.display()
        ),
    );
    let mut env = away.env.clone();
    for (name, value) in &mut env {
        if name == "PATH" {
            *value = format!("{}:/usr/bin:/bin", bin.path().display());
        }
    }
    let ctx = chat_ctx(project.path(), &env);
    let req = Request {
        vault: "op".into(),
        env: vec!["X=DEPLOY".into()],
        command: sh(r#"test -n "$X""#),
        ..Request::default()
    };
    let mut rec = Rec::default();
    assert_eq!(exec::exec(&ctx, &req, &mut rec), 0, "{:?}", rec.said);
    assert_eq!(std::fs::read_to_string(&ran).unwrap(), "read\n");
    assert_eq!(away.heard(), claimed("op", &["DEPLOY"]));
}

#[test]
fn an_app_that_listens_and_refuses_the_line_has_nothing_kept() {
    let project = project();
    let (_dir, _reading, mut env) = an_app_answering(
        Box::new(|_, _, writer| not_answered(writer)),
        Box::new(|_, _| crate::hookwire::Answer::No {
            why: "refused".into(),
        }),
        Arc::new(AtomicBool::new(false)),
    );
    let away = no_app_listening(project.path());
    env.push((
        crate::hookwire::PROMPT_KEY_ENV.to_owned(),
        PROMPT_KEY.repeat(32),
    ));
    env.push((
        crate::hookwire::READ_HERE_ENV.to_owned(),
        away.folder.display().to_string(),
    ));
    let ctx = chat_ctx(project.path(), &env);
    let told = read_here_where(&ctx, "team", &["TOKEN".to_owned()], &|| {
        crate::secrets::setup::Sandboxed::Yes
    });
    // The app said no: nothing is kept to be read as if it had been away.
    assert!(matches!(told, ReadHere::Nobody));
    drop(told);
    assert_eq!(away.kept(), 0);
}

#[test]
fn a_chat_its_start_gave_no_folder_keeps_nothing_and_its_exec_goes_on() {
    let project = project();
    let away = no_app_listening(project.path());
    let mut env = away.env.clone();
    env.retain(|(name, _)| name != crate::hookwire::READ_HERE_ENV);
    let ctx = chat_ctx(project.path(), &env);
    let req = Request {
        vault: "team".into(),
        env: vec!["X=TOKEN".into()],
        command: sh("true"),
        ..Request::default()
    };
    let mut rec = Rec::default();
    assert_eq!(exec::exec(&ctx, &req, &mut rec), 0, "{:?}", rec.said);
    assert_eq!(away.kept(), 0);
}
