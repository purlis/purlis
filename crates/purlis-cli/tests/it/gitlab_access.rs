// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! `purlis gitlab access` (#1349, retired by ADR 0128, G8 of #7133): the command line of GitLab
//! access, from the one module the window uses. Chats no longer get a GitLab token, so it sets
//! nothing up: it lists the project's GitLab hosts, and takes away a token an older build kept in a
//! persona's vault with the `glab` line it wrote. Every token in here is fabricated.

#![cfg(unix)]

use crate::support;

use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Output, Stdio};

const TOKEN: &str = "fabricated-not-a-gitlab-token";
const HOST: &str = "git.acme.internal";

/// A project with a clone whose remote is on [`HOST`] (declared a GitLab), a persona `dev` and a
/// plain-file vault tagged for it. Returns the folder the plane is in.
fn plane() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("a directory");
    let root = dir.path().join("plane");
    for folder in ["personas/dev", "inventory", "workspaces/alpha/svc", "tmp"] {
        std::fs::create_dir_all(if folder == "tmp" {
            dir.path().join(folder)
        } else {
            root.join(folder)
        })
        .expect("a folder");
    }
    std::fs::write(
        root.join("personas/dev/persona.md"),
        "---\nname: dev\n---\n# Dev\n",
    )
    .unwrap();
    std::fs::write(
        root.join("charter.toml"),
        format!(
            "schema = 1\n[[forge]]\nkind = \"gitlab\"\nhost = \"{HOST}\"\n\n[sandbox]\n\n\
             [sandbox.personas.dev]\n"
        ),
    )
    .unwrap();
    let clone = root.join("workspaces/alpha/svc");
    for args in [
        vec!["init", "-q", "-b", "main", "."],
        vec![
            "remote",
            "add",
            "origin",
            "https://git.acme.internal/acme/svc.git",
        ],
    ] {
        let out = Command::new("git")
            .arg("-C")
            .arg(&clone)
            .args(&args)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_SYSTEM", "/dev/null")
            .output()
            .expect("git runs");
        assert!(out.status.success(), "git {args:?}");
    }
    std::fs::create_dir_all(root.join(".charter/vaults")).unwrap();
    std::fs::write(root.join(".charter/vaults/dev.json"), "{}").unwrap();
    std::fs::write(
        root.join(".charter/vaults.json"),
        r#"{"vaults": {"dev": {"provider": "plain-file", "persona": "dev",
            "config": {"file": ".charter/vaults/dev.json"}}}}"#,
    )
    .unwrap();
    dir
}

fn gitlab(tmp: &tempfile::TempDir, args: &[&str], stdin: Option<&str>) -> Output {
    let root = tmp.path().join("plane");
    let mut command = support::purlis();
    command
        .args(["gitlab", "access"])
        .args(args)
        .current_dir(&root)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", tmp.path())
        .env("TMPDIR", tmp.path().join("tmp"))
        .env("CHARTER_ROOT", &root)
        .env("CHARTER_SESSION_ID", "gitlab-access-test")
        .env("CHARTER_PLANE_FENCE", tmp.path())
        .env("NO_COLOR", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn().expect("the binary runs");
    if let Some(text) = stdin {
        child
            .stdin
            .take()
            .unwrap()
            .write_all(text.as_bytes())
            .unwrap();
    }
    child.wait_with_output().expect("it ends")
}

fn said(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

/// The `glab` line the retired flow wrote for `dev` on [`HOST`], and its token in dev's vault: a
/// project set up before One login.
fn set_up_before(tmp: &tempfile::TempDir) {
    let root = tmp.path().join("plane");
    let manifest = root.join("charter.toml");
    std::fs::write(
        &manifest,
        format!(
            "{}\n[sandbox.personas.dev.tools]\nglab = {{ vault = \"dev\", as = \"GITLAB_TOKEN env\", \
             key = \"gitlab-token-{HOST}\", host = \"{HOST}\" }}\n",
            read(&manifest)
        ),
    )
    .unwrap();
    std::fs::write(
        root.join(".charter/vaults/dev.json"),
        format!("{{\"gitlab-token-{HOST}\": \"{TOKEN}\"}}"),
    )
    .unwrap();
}

#[test]
fn it_names_each_gitlab_host_the_projects_clones_are_on_and_offers_no_setup() {
    let tmp = plane();
    let out = gitlab(&tmp, &[], None);
    assert!(out.status.success(), "{}", said(&out));
    let err = said(&out);
    assert!(err.contains(&format!("{HOST}: no token set up.")), "{err}");
    assert!(!err.contains("--persona"), "{err}");
}

#[test]
fn naming_a_host_sets_nothing_up_and_says_to_sign_in() {
    let tmp = plane();
    let root = tmp.path().join("plane");
    let before = read(&root.join("charter.toml"));
    let out = gitlab(&tmp, &[HOST], Some(TOKEN));
    let err = said(&out);
    assert_eq!(out.status.code(), Some(1), "{err}");
    assert!(err.contains("Settings › Accounts"), "{err}");
    assert!(
        err.contains(&format!("purlis gitlab access {HOST} --remove")),
        "{err}"
    );
    assert_eq!(read(&root.join("charter.toml")), before);
    assert_eq!(read(&root.join(".charter/vaults/dev.json")), "{}");
    // The setup's flags are gone: the parser refuses them (purlis answers every parse error
    // with 1), before anything is read or written.
    let out = gitlab(&tmp, &[HOST, "--persona", "dev", "--stdin"], Some(TOKEN));
    let err = said(&out);
    assert_eq!(out.status.code(), Some(1), "{err}");
    assert!(err.contains("unexpected argument '--persona'"), "{err}");
    assert_eq!(read(&root.join(".charter/vaults/dev.json")), "{}");
}

#[test]
fn removing_takes_the_token_and_the_glab_line_an_older_build_set_up_away() {
    let tmp = plane();
    let root = tmp.path().join("plane");
    set_up_before(&tmp);
    let listed = said(&gitlab(&tmp, &[], None));
    assert!(
        listed.contains(&format!("{HOST}: a token set up before is kept for dev")),
        "{listed}"
    );
    let out = gitlab(&tmp, &[HOST, "--remove"], None);
    assert!(out.status.success(), "{}", said(&out));
    let manifest = read(&root.join("charter.toml"));
    assert!(!manifest.contains("gitlab-token-"), "{manifest}");
    let vault = read(&root.join(".charter/vaults/dev.json"));
    assert!(!vault.contains(TOKEN), "{vault}");
    // Nothing of purlis's is left, so a second removal is refused.
    assert_eq!(
        gitlab(&tmp, &[HOST, "--remove"], None).status.code(),
        Some(1)
    );
}

/// A sandboxed chat never takes the person's token away either: the command is the person's,
/// refused before any vault or project file is read, and the vault and the file are as they were.
#[test]
fn a_sandboxed_chat_is_refused_and_changes_nothing() {
    let tmp = plane();
    let root = tmp.path().join("plane");
    set_up_before(&tmp);
    let before = read(&root.join("charter.toml"));
    let vault = read(&root.join(".charter/vaults/dev.json"));
    let out = support::purlis()
        .args(["gitlab", "access", HOST, "--remove"])
        .current_dir(&root)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", tmp.path())
        .env("CHARTER_ROOT", &root)
        .env("CHARTER_PLANE_FENCE", tmp.path())
        .env("PURLIS_SANDBOXED", "1")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let err = said(&out);
    assert_eq!(out.status.code(), Some(1), "{err}");
    assert!(err.contains("sandboxed chat"), "{err}");
    assert!(err.contains("Settings › GitLab access"), "{err}");
    assert!(err.contains("own terminal"), "{err}");
    assert!(!err.contains(TOKEN), "{err}");
    assert_eq!(read(&root.join("charter.toml")), before);
    assert_eq!(read(&root.join(".charter/vaults/dev.json")), vault);
}
