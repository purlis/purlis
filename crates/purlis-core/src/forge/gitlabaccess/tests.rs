// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;
use crate::secrets::{Env, registry};

/// A token's shape, never a real one.
const TOKEN: &str = "fabricated-not-a-gitlab-token";

const SELF_HOSTED: &str = "git.acme.internal";

/// A project whose one clone has a remote on the self-hosted GitLab and one on GitHub, with
/// `extra` appended to its settings.
fn project(extra: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(
        crate::names::manifest(root),
        format!(
            "schema = 1\n[[forge]]\nkind = \"gitlab\"\nhost = \"{SELF_HOSTED}\"\n\n[sandbox]\n\n\
             [sandbox.personas.dev]\n\n[sandbox.personas.ops]\n{extra}"
        ),
    )
    .unwrap();
    for folder in ["personas", "inventory", "workspaces"] {
        std::fs::create_dir_all(root.join(folder)).unwrap();
    }
    let clone = root.join("workspaces/alpha/svc");
    std::fs::create_dir_all(&clone).unwrap();
    let git = |args: &[&str]| {
        let out = crate::forklock::output(
            std::process::Command::new("git")
                .arg("-C")
                .arg(&clone)
                .args(args)
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .env("GIT_CONFIG_SYSTEM", "/dev/null"),
        )
        .expect("git runs");
        assert!(out.status.success(), "git {args:?}");
    };
    git(&["init", "-q", "-b", "main", "."]);
    git(&[
        "remote",
        "add",
        "origin",
        &format!("https://{SELF_HOSTED}/acme/svc.git"),
    ]);
    git(&["remote", "add", "mirror", "https://github.com/acme/svc.git"]);
    dir
}

/// Machine state with a plain-file vault for each of `personas`, tagged for it.
fn machine(personas: &[&str]) -> (tempfile::TempDir, Ctx) {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::new(dir.path(), Env::of(&[]));
    for persona in personas {
        let file = dir.path().join(format!("{persona}.json"));
        std::fs::write(&file, "{}").unwrap();
        registry::add_vault(
            &ctx,
            persona,
            "plain-file",
            serde_json::json!({ "file": file })
                .as_object()
                .unwrap()
                .clone(),
            Some(persona),
            false,
            false,
        )
        .unwrap();
    }
    (dir, ctx)
}

fn stored(ctx: &Ctx, vault: &str, key: &str) -> Option<String> {
    let vault = cmd::provider(ctx, vault).unwrap();
    cmd::get_value(ctx, &vault, key).ok().map(|v| v.to_string())
}

/// **The line the retired flow wrote** for `persona`, its token in `vault`, on `SELF_HOSTED`: what
/// a project set up before One login still has.
fn old_line(persona: &str, vault: &str) -> String {
    format!(
        "\n[sandbox.personas.{persona}.tools]\nglab = {{ vault = \"{vault}\", as = \"GITLAB_TOKEN env\", \
         key = \"gitlab-token-{SELF_HOSTED}\", host = \"{SELF_HOSTED}\" }}\n"
    )
}

/// A project set up for `dev` by the retired flow: its line, and the token in dev's vault.
fn set_up_before(ctx: &Ctx) -> tempfile::TempDir {
    let plane = project("");
    rewrite_manifest(plane.path(), |text| {
        Ok(format!("{text}{}", old_line("dev", "dev")))
    })
    .unwrap();
    let vault = cmd::provider(ctx, "dev").unwrap();
    cmd::set_value(ctx, &vault, &key_of(SELF_HOSTED), TOKEN).unwrap();
    plane
}

#[test]
fn the_hosts_shown_are_the_gitlab_remotes_of_the_projects_clones() {
    let plane = project("");
    // GitHub is not a GitLab, so the mirror's host is not a row.
    assert_eq!(hosts(plane.path()), [SELF_HOSTED]);
}

#[test]
fn removing_takes_out_only_the_lines_the_retired_flow_wrote_for_that_host() {
    let text = format!(
        "[sandbox.personas.dev.tools]\nglab = {{ vault = \"v\", as = \"GITLAB_TOKEN env\", \
         key = \"mine\", host = \"git.acme.internal\" }}\n{}",
        old_line("ops", "ops")
    );
    let gone = without_lines(&text, SELF_HOSTED).unwrap();
    assert!(
        gone.contains("key = \"mine\""),
        "a hand-written line stays: {gone}"
    );
    assert!(!gone.contains("gitlab-token-"), "{gone}");
    // Another host's line of the same flow is not this host's to take out.
    assert_eq!(without_lines(&text, "gitlab.com").unwrap(), text);
}

#[test]
fn held_reads_each_personas_glab_line_and_says_which_are_ours() {
    let plane = project("");
    rewrite_manifest(plane.path(), |text| {
        Ok(format!(
            "{text}{}\n[sandbox.personas.ops.tools]\nglab = {{ vault = \"v\", as = \"GITLAB_TOKEN env\", \
             key = \"k\" }}\n",
            old_line("dev", "dev")
        ))
    })
    .unwrap();
    let found = held(plane.path()).unwrap();
    let by = |persona: &str| found.iter().find(|one| one.persona == persona).unwrap();
    assert!(by("dev").ours(), "{:?}", by("dev"));
    assert_eq!(by("dev").host, SELF_HOSTED);
    assert!(!by("ops").ours());
    assert_eq!(
        by("ops").host,
        "gitlab.com",
        "a glab that names no host reaches gitlab.com"
    );
}

#[test]
fn removing_takes_the_token_and_the_line_away_and_refuses_what_it_did_not_write() {
    let (_machine, ctx) = machine(&["dev"]);
    let plane = set_up_before(&ctx);
    assert!(held(plane.path()).unwrap()[0].ours());
    remove(&ctx, plane.path(), SELF_HOSTED).unwrap();
    assert_eq!(stored(&ctx, "dev", &key_of(SELF_HOSTED)), None);
    assert!(held(plane.path()).unwrap().is_empty());
    // Nothing of ours is left, so a second press is refused and changes nothing.
    assert!(
        remove(&ctx, plane.path(), SELF_HOSTED)
            .unwrap_err()
            .contains("didn't write")
    );
}
