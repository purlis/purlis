// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **`purlis pool code`** (#9343, design §2 of code to runners): a pool's code settings and its
//! two code limits, each with its value in force and where it comes from. In a chat every write
//! form is refused before it is parsed, with words naming the Pool page and the command to run,
//! and nothing is proposed; read in a chat, it shows the defaults and says so.
#![cfg(unix)]

use crate::support;

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Output, Stdio};
use std::sync::{Mutex, mpsc};

use purlis_core::hookwire::{self, Answer, CHAT_ENV, Listener, SOCKET_ENV, TOKEN_ENV};
use purlis_core::poollimits::LimitId;
use purlis_core::runners;

const IMAGE: &str = "ghcr.io/purlis/purlis-runner@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

/// A config home keeping the Docker pool `builds`, its largest code set to 2048 MiB.
fn a_machine() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let pool = runners::Pool::new(
        "builds",
        purlis_core::dockerpool::Image::pinned(IMAGE).unwrap(),
        runners::Set::default(),
    )
    .unwrap();
    runners::record_pool(dir.path(), &pool).unwrap();
    runners::set_pool_limit(dir.path(), "builds", LimitId::CodeSize, Some(2048)).unwrap();
    dir
}

fn purlis(config: &Path, args: &[&str], env: &[(String, String)]) -> Output {
    support::purlis()
        .args(args)
        .current_dir(config)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", config)
        .env("PURLIS_CONFIG_HOME", config)
        .env("TMPDIR", std::env::temp_dir())
        .env("NO_COLOR", "1")
        .env("CHARTER_NO_BACKGROUND_CHECKS", "1")
        .envs(env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .stdin(Stdio::null())
        .output()
        .expect("purlis runs")
}

fn said(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

/// The file of pools' code settings, as purlis would leave it.
fn put_code_file(config: &Path, text: &str) -> std::path::PathBuf {
    let folder = purlis_core::machine::dir(config);
    let path = folder.join(purlis_core::poolcode::FILE);
    std::fs::write(&path, text).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    path
}

/// Everything this machine keeps of its pools, to see that nothing changed.
fn kept(config: &Path) -> Vec<(String, Vec<u8>)> {
    let folder = purlis_core::machine::dir(config);
    let mut every: Vec<_> = std::fs::read_dir(&folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_file())
        .map(|path| {
            (
                path.file_name().unwrap().to_string_lossy().into_owned(),
                std::fs::read(&path).unwrap(),
            )
        })
        .collect();
    every.sort();
    every
}

/// R-023: every code setting and both code limits, each with its value in force and where it
/// comes from; the limits say they are set with `purlis pool limit`.
#[test]
fn pool_code_lists_every_value_with_its_origin() {
    let machine = a_machine();
    let config = machine.path();
    let out = purlis(config, &["pool", "code", "builds"], &[]);
    assert!(out.status.success(), "{}", said(&out));
    let stdout = String::from_utf8_lossy(&out.stdout);
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(
        lines,
        [
            "codeTries\t3\tthe default\tMost tries of a code send\tset with `purlis pool code`",
            "codeSource\tlink\tthe default\tWhere history comes from\tset with `purlis pool code`",
            "codeSize\t2048 MiB\tset by you\tLargest code sent to a runner\tset with `purlis pool limit`",
            "codeSendTime\t10 minutes\tthe default\tLongest code send\tset with `purlis pool limit`",
        ],
        "{}",
        said(&out)
    );

    let none = purlis(config, &["pool", "code", "elsewhere"], &[]);
    assert!(!none.status.success());
    assert!(said(&none).contains("no pool named"), "{}", said(&none));
}

/// R-022: a file that cannot be read is said, with the Reset that writes it anew; one from a
/// newer purlis is said, and never reset.
#[test]
fn pool_code_says_a_file_it_cannot_read_and_resets_it() {
    let machine = a_machine();
    let config = machine.path();
    let path = put_code_file(config, "not json");
    let out = purlis(config, &["pool", "code", "builds"], &[]);
    assert!(out.status.success(), "{}", said(&out));
    assert!(
        said(&out).contains("on their safe values"),
        "{}",
        said(&out)
    );
    assert!(said(&out).contains("--reset"), "{}", said(&out));

    let reset = purlis(config, &["pool", "code", "builds", "--reset"], &[]);
    assert!(reset.status.success(), "{}", said(&reset));
    let fresh: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(fresh, serde_json::json!({"version": 1, "pools": {}}));

    let newer = r#"{"version": 2, "pools": {"builds": {"someColour": "red"}}}"#;
    put_code_file(config, newer);
    let out = purlis(config, &["pool", "code", "builds"], &[]);
    assert!(out.status.success(), "{}", said(&out));
    assert!(said(&out).contains("newer purlis"), "{}", said(&out));
    assert!(!said(&out).contains("--reset"), "{}", said(&out));
    let reset = purlis(config, &["pool", "code", "builds", "--reset"], &[]);
    assert!(!reset.status.success(), "{}", said(&reset));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), newer);
}

/// R-022: on a file that can be read, `--reset` forgets the named pool's entry alone, so its code
/// settings are on their defaults; every other pool keeps its own. `--reset` may come before the
/// pool's name. A file that is not there stays not there.
#[test]
fn pool_code_reset_on_a_readable_file_forgets_that_pools_entry_alone() {
    let machine = a_machine();
    let config = machine.path();
    let path = purlis_core::machine::dir(config).join(purlis_core::poolcode::FILE);
    let out = purlis(config, &["pool", "code", "builds", "--reset"], &[]);
    assert!(out.status.success(), "{}", said(&out));
    assert!(!path.exists(), "{}", said(&out));

    put_code_file(
        config,
        r#"{"version": 1, "pools": {"builds": {"someTries": 7}, "laptop": {"someTries": 2}}}"#,
    );
    let left = || -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap()
    };
    let out = purlis(config, &["pool", "code", "builds", "--reset"], &[]);
    assert!(out.status.success(), "{}", said(&out));
    assert!(said(&out).contains("defaults"), "{}", said(&out));
    assert_eq!(
        left(),
        serde_json::json!({"version": 1, "pools": {"laptop": {"someTries": 2}}})
    );

    put_code_file(
        config,
        r#"{"version": 1, "pools": {"builds": {"someTries": 7}, "laptop": {"someTries": 2}}}"#,
    );
    let out = purlis(config, &["pool", "code", "--reset", "builds"], &[]);
    assert!(out.status.success(), "{}", said(&out));
    assert_eq!(
        left(),
        serde_json::json!({"version": 1, "pools": {"laptop": {"someTries": 2}}})
    );
}

/// The line `purlis pool code builds` gives for `key`.
fn line_of(config: &Path, key: &str) -> String {
    let out = purlis(config, &["pool", "code", "builds"], &[]);
    assert!(out.status.success(), "{}", said(&out));
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .find(|line| line.starts_with(&format!("{key}\t")))
        .unwrap_or_else(|| panic!("no line for {key}: {}", said(&out)))
        .to_owned()
}

/// R-035 (#9346): `purlis pool code <pool> codeTries <n>` sets it, says so, and the listing shows
/// it set by you; the file holds it, `0600`.
#[test]
fn pool_code_sets_code_tries() {
    let machine = a_machine();
    let config = machine.path();
    let out = purlis(config, &["pool", "code", "builds", "codeTries", "5"], &[]);
    assert!(out.status.success(), "{}", said(&out));
    assert!(
        said(&out).contains("Pool builds: Most tries of a code send is 5."),
        "{}",
        said(&out)
    );
    assert_eq!(
        line_of(config, "codeTries"),
        "codeTries\t5\tset by you\tMost tries of a code send\tset with `purlis pool code`"
    );
    let path = purlis_core::machine::dir(config).join(purlis_core::poolcode::FILE);
    let file: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(
        file,
        serde_json::json!({"version": 1, "pools": {"builds": {"codeTries": 5}}})
    );
    assert_eq!(
        std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
}

/// R-035 (#9346): a value `codeTries` does not take, a key no code setting has, a code limit, and a
/// value with `--reset` are each refused in words, and nothing is written.
#[test]
fn pool_code_refuses_what_it_cannot_set_and_writes_nothing() {
    let machine = a_machine();
    let config = machine.path();
    let before = kept(config);
    for (args, words) in [
        (&["builds", "codeTries", "11"][..], "from 1 to 10"),
        (&["builds", "codeTries", "0"][..], "from 1 to 10"),
        (&["builds", "codeTries"][..], "a value"),
        (&["builds", "noSuchKey", "3"][..], "codeTries"),
        (&["builds", "codeSize", "3"][..], "purlis pool limit"),
        (&["builds", "codeTries", "5", "--reset"][..], "--reset"),
        (
            &["builds", "codeTries", "5", "6"][..],
            "takes a pool's name",
        ),
        (&["elsewhere", "codeTries", "5"][..], "no pool named"),
    ] {
        let args: Vec<&str> = ["pool", "code"].iter().chain(args).copied().collect();
        let out = purlis(config, &args, &[]);
        assert!(!out.status.success(), "{args:?}: {}", said(&out));
        assert!(said(&out).contains(words), "{args:?}: {}", said(&out));
        assert_eq!(kept(config), before, "{args:?} wrote nothing");
    }
}

/// R-035 (#9346): `purlis pool code <pool> codeTries --reset` returns that key alone to its
/// default, wherever `--reset` comes; the pool's other keys stay.
#[test]
fn pool_code_key_reset_returns_that_key_to_its_default() {
    let machine = a_machine();
    let config = machine.path();
    let path = put_code_file(
        config,
        r#"{"version": 1, "pools": {"builds": {"codeTries": 7, "someColour": "red"}}}"#,
    );
    let out = purlis(
        config,
        &["pool", "code", "builds", "codeTries", "--reset"],
        &[],
    );
    assert!(out.status.success(), "{}", said(&out));
    assert!(
        said(&out).contains("Pool builds: Most tries of a code send is on its default, 3."),
        "{}",
        said(&out)
    );
    assert_eq!(
        line_of(config, "codeTries"),
        "codeTries\t3\tthe default\tMost tries of a code send\tset with `purlis pool code`"
    );
    let left: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(
        left,
        serde_json::json!({"version": 1, "pools": {"builds": {"someColour": "red"}}})
    );

    let out = purlis(config, &["pool", "code", "builds", "codeTries", "4"], &[]);
    assert!(out.status.success(), "{}", said(&out));
    let out = purlis(
        config,
        &["pool", "code", "--reset", "builds", "codeTries"],
        &[],
    );
    assert!(out.status.success(), "{}", said(&out));
    assert!(line_of(config, "codeTries").contains("the default"));
}

/// `--help` after the pool's name, or after a key, is help, in a chat and outside one, and the
/// usage names one pool.
#[test]
fn pool_code_help_is_help_in_a_chat_and_outside_one() {
    let machine = a_machine();
    let config = machine.path();
    let chat = a_chat(config);
    let asks: [&[&str]; 2] = [&["builds", "--help"], &["builds", "codeTries", "--help"]];
    for (env, words) in [&[][..], &chat.env[..]]
        .into_iter()
        .flat_map(|env| asks.map(|words| (env, words)))
    {
        let args: Vec<&str> = ["pool", "code"].iter().chain(words).copied().collect();
        let out = purlis(config, &args, env);
        assert!(out.status.success(), "{}", said(&out));
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(stdout.contains("Usage:"), "{}", said(&out));
        assert!(stdout.contains("<POOL>"), "{}", said(&out));
        assert!(!stdout.contains("<POOL>..."), "{}", said(&out));
        assert!(
            !said(&out).contains("Pool page in the window"),
            "{}",
            said(&out)
        );
    }
    assert!(chat.asked.try_recv().is_err());
}

/// A chat whose app answers, and what it was asked: nothing, for a code setting.
struct AChat {
    env: [(String, String); 3],
    asked: mpsc::Receiver<hookwire::Ask>,
    _reading: hookwire::Reading,
}

fn a_chat(config: &Path) -> AChat {
    let socket = config.join("app").join("hooks.sock");
    let (tx, asked) = mpsc::channel();
    let tx = Mutex::new(tx);
    let listener = Listener::bind(config, &socket).unwrap();
    let token = listener.tokens().issue_to_this_process(3).unwrap();
    let reading = listener.each_answering(
        Box::new(|_| {}),
        Box::new(move |_, ask| {
            tx.lock().unwrap().send(ask.clone()).unwrap();
            Answer::Said {
                lines: vec![purlis_core::repocmd::Say::Done("shown".into())],
                code: 0,
            }
        }),
    );
    AChat {
        env: [
            (SOCKET_ENV.to_owned(), socket.display().to_string()),
            (CHAT_ENV.to_owned(), "3".to_owned()),
            (TOKEN_ENV.to_owned(), token.expose().to_owned()),
        ],
        asked,
        _reading: reading,
    }
}

/// R-024: in a chat, the write form `words` is refused before it is parsed, naming the Pool page's
/// Code group and the command to run, and nothing is written or proposed.
fn in_a_chat_the_form_is_refused(words: &[&str]) {
    let machine = a_machine();
    let config = machine.path();
    put_code_file(config, r#"{"version": 1, "pools": {"builds": {}}}"#);
    let chat = a_chat(config);
    let before = kept(config);
    let args: Vec<&str> = ["pool", "code"].iter().chain(words).copied().collect();
    let out = purlis(config, &args, &chat.env);
    assert!(!out.status.success(), "{words:?}: {}", said(&out));
    let words_said = said(&out);
    assert!(
        words_said.contains("Code group on the Pool page"),
        "{words:?}: {words_said}"
    );
    assert!(
        words_said.contains(&format!("pool code {}", words.join(" "))),
        "{words:?} names the command to run: {words_said}"
    );
    assert_eq!(kept(config), before, "{words:?} wrote nothing");
    assert!(chat.asked.try_recv().is_err(), "{words:?} proposed nothing");
}

#[test]
fn in_a_chat_pool_code_refuses_a_key_and_value() {
    in_a_chat_the_form_is_refused(&["builds", "codeTries", "5"]);
    // Refused before it is parsed: a key no build knows, and a value no key takes.
    in_a_chat_the_form_is_refused(&["builds", "noSuchKey", "lots"]);
}

#[test]
fn in_a_chat_pool_code_refuses_reset() {
    in_a_chat_the_form_is_refused(&["builds", "--reset"]);
    in_a_chat_the_form_is_refused(&["--reset", "builds"]);
    in_a_chat_the_form_is_refused(&["builds", "codeTries", "--reset"]);
}

#[test]
fn in_a_chat_pool_code_refuses_clear() {
    in_a_chat_the_form_is_refused(&["builds", "--clear"]);
}

#[test]
fn in_a_chat_pool_code_refuses_token() {
    in_a_chat_the_form_is_refused(&["builds", "token", "https://github.com/acme", "acme-read"]);
}

#[test]
fn in_a_chat_pool_code_refuses_remove() {
    in_a_chat_the_form_is_refused(&["builds", "token", "https://github.com/acme", "--remove"]);
    in_a_chat_the_form_is_refused(&["builds", "--remove"]);
}

/// R-025: read in a chat, it shows purlis's defaults, never the pool's values, and says so.
#[test]
fn pool_code_in_a_chat_shows_defaults_and_says_so() {
    let machine = a_machine();
    let config = machine.path();
    let chat = a_chat(config);
    let out = purlis(config, &["pool", "code", "builds"], &chat.env);
    assert!(out.status.success(), "{}", said(&out));
    let stdout = String::from_utf8_lossy(&out.stdout);
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(
        lines,
        [
            "codeTries\t3\tthe default\tMost tries of a code send\tset with `purlis pool code`",
            "codeSource\tlink\tthe default\tWhere history comes from\tset with `purlis pool code`",
            "codeSize\t2048 MiB\tthe default\tLargest code sent to a runner\tset with `purlis pool limit`",
            "codeSendTime\t10 minutes\tthe default\tLongest code send\tset with `purlis pool limit`",
        ],
        "{}",
        said(&out)
    );
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("defaults"),
        "{}",
        said(&out)
    );
    assert!(chat.asked.try_recv().is_err());
}

/// #10847: a native SSH host has the code settings and code limits any pool has.
#[test]
fn a_native_ssh_hosts_code_is_shown_and_set() {
    let machine = super::a_pools_limits_at_the_command_line::a_machine_with_a_native_host();
    let config = machine.path();
    let set = purlis(config, &["pool", "code", "box", "codeTries", "5"], &[]);
    assert!(set.status.success(), "{}", said(&set));
    let out = purlis(config, &["pool", "code", "box"], &[]);
    assert!(out.status.success(), "{}", said(&out));
    let stdout = String::from_utf8_lossy(&out.stdout);
    let shown: Vec<(&str, &str)> = stdout
        .lines()
        .filter_map(|line| {
            let mut parts = line.split('\t');
            Some((parts.next()?, parts.next()?))
        })
        .collect();
    assert!(shown.contains(&("codeTries", "5")), "{stdout}");
    assert!(shown.iter().any(|(key, _)| *key == "codeSize"), "{stdout}");
}
