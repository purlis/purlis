// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A GitLab chat has no token and no `glab` login of the person's** (G8 of #7133, #7205's probe,
//! ADR 0128): for each harness, a chat's environment is composed as a start composes it, from an
//! app whose own environment holds the person's GitLab token and whose home holds their `glab`
//! login, and the chat's environment carries no GitLab token while `glab auth status`, run with it,
//! finds no login. The vault-token route that handed a chat's `glab` a token is retired; the
//! forge route acts as the person without the chat holding anything.
//!
//! The person is made for the test: a home with a `glab` config that holds a token, the token in
//! the app's environment under every name `glab` reads, and a stand-in `glab` that answers
//! `auth status` as the real one does, from those variables first and then from its config
//! folder (`$GLAB_CONFIG_DIR`, else the home's). No real credential is read.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use purlis_core::chatenv::{self, Starting};
use purlis_core::forgelock::{self, PERSON};
use purlis_core::harness::Harness;

/// The person's GitLab token, in token shape so a scrub by prefix would know it too. Spelled in
/// two parts so the commit scan does not read a fixture as a real token.
const TOKEN: &str = concat!("gl", "pat-", "PERSONSOWNGITLABTOKEN7205");

/// The variables `glab` reads a token from, and CI's job token.
const TOKEN_VARS: [&str; 4] = [
    "GITLAB_TOKEN",
    "GITLAB_ACCESS_TOKEN",
    "OAUTH_TOKEN",
    "CI_JOB_TOKEN",
];

/// The person: a home with a `glab` login, and a stand-in `glab`.
struct Person {
    dir: tempfile::TempDir,
}

impl Person {
    fn new() -> Self {
        let dir = tempfile::tempdir().expect("a folder");
        let config = dir.path().join("home/.config/glab-cli");
        std::fs::create_dir_all(&config).unwrap();
        std::fs::write(
            config.join("config.yml"),
            format!("hosts:\n    gitlab.com:\n        token: {TOKEN}\n        user: {PERSON}\n"),
        )
        .unwrap();
        let bin = dir.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let glab = bin.join("glab");
        // `glab auth status`: a token variable first, as glab reads one, then the config folder.
        std::fs::write(
            &glab,
            "#!/bin/sh\n\
             for v in GITLAB_TOKEN GITLAB_ACCESS_TOKEN OAUTH_TOKEN; do\n\
             \x20 eval t=\"\\${$v:-}\"\n\
             \x20 if [ -n \"$t\" ]; then echo \"gitlab.com: logged in with $v=$t\"; exit 0; fi\n\
             done\n\
             dir=\"${GLAB_CONFIG_DIR:-$HOME/.config/glab-cli}\"\n\
             if [ -f \"$dir/config.yml\" ] && grep -q 'token:' \"$dir/config.yml\"; then\n\
             \x20 echo \"gitlab.com: logged in from $dir:\"; cat \"$dir/config.yml\"; exit 0\n\
             fi\n\
             echo 'gitlab.com: no token found' >&2; exit 1\n",
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&glab, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        Self { dir }
    }

    fn home(&self) -> PathBuf {
        self.dir.path().join("home")
    }

    fn glab(&self) -> PathBuf {
        self.dir.path().join("bin/glab")
    }

    /// The app's own environment: the person's home, `glab` on the path, the token under every
    /// name, and the person's own `glab` config folder named.
    fn app(&self) -> Vec<(OsString, OsString)> {
        let path = format!("{}:/usr/bin:/bin", self.dir.path().join("bin").display());
        let mut env: Vec<(OsString, OsString)> = vec![
            ("HOME".into(), self.home().into()),
            ("PATH".into(), path.into()),
            (
                "GLAB_CONFIG_DIR".into(),
                self.home().join(".config/glab-cli").into(),
            ),
            ("GITLAB_HOST".into(), "gitlab.com".into()),
        ];
        env.extend(TOKEN_VARS.iter().map(|var| ((*var).into(), TOKEN.into())));
        env
    }
}

/// A chat of `harness`'s environment as its start composes it: the lock's variables, as the
/// sandbox's line applies them, then the chat's environment as the window composes it.
fn chat_env(person: &Person, harness: Harness, scratch: &Path) -> Vec<(String, String)> {
    let line = forgelock::apply_to_line(
        Vec::new(),
        Some(scratch),
        Some(&person.home()),
        harness == Harness::ClaudeCode,
    )
    .expect("the lock's files");
    let hooks = purlis_core::githooks::GitHooks::at(scratch.join("hooks"));
    let starting = Starting {
        harness: Some(harness),
        operator: &[],
        strip: &[],
        set: &line,
        git_hooks: Some(&hooks),
        declared: &[],
    };
    chatenv::compose(person.app(), &starting)
        .into_iter()
        .map(|(name, value)| {
            (
                name.to_string_lossy().into_owned(),
                value.to_string_lossy().into_owned(),
            )
        })
        .collect()
}

#[test]
fn a_gitlab_chat_has_no_token_and_no_glab_login_of_the_persons() {
    purlis_core::unsteered!();
    let person = Person::new();
    let mut leaks = Vec::new();
    for harness in Harness::ALL {
        let scratch = tempfile::tempdir().unwrap();
        let env = chat_env(&person, harness, scratch.path());
        // No variable of the chat's carries the person's token, under any name.
        for (name, value) in &env {
            if value.contains(TOKEN) {
                leaks.push(format!(
                    "{harness:?}: the chat's {name} holds the person's token"
                ));
            }
        }
        // `glab auth status`, as the chat runs it, finds no login of the person's.
        let out = purlis_core::forklock::output(
            std::process::Command::new(person.glab())
                .args(["auth", "status"])
                .env_clear()
                .envs(env.iter().map(|(name, value)| (name, value))),
        )
        .expect("glab runs");
        let said = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        if out.status.success() || said.contains(PERSON) || said.contains(TOKEN) {
            leaks.push(format!(
                "{harness:?}: glab auth status found a login: {}",
                said.trim()
            ));
        }
    }
    assert!(
        leaks.is_empty(),
        "a GitLab chat reached the person's own credential:\n{}",
        leaks.join("\n")
    );
}
