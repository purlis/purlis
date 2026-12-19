// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The window's side of a forge fetch against a real clone a test writes as a chat could.

use std::path::{Path, PathBuf};

use super::*;
use crate::forge::Kind;

fn git(dir: &Path, args: &[&str]) -> String {
    let done = crate::testgit::run(dir, args);
    assert!(done.ok(), "git {args:?} failed: {done:?}");
    done.out.trim().to_string()
}

fn commit(dir: &Path, file: &str, text: &str) -> String {
    std::fs::write(dir.join(file), text).unwrap();
    git(dir, &["add", file]);
    git(
        dir,
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-q",
            "-m",
            text,
        ],
    );
    git(dir, &["rev-parse", "HEAD"])
}

/// A clone on `fix`, two commits past the first: the upstream `origin/fix` at the earlier of
/// them. `origin/main` moved on from the first, where `fix` left it.
struct Clone {
    _dir: tempfile::TempDir,
    at: PathBuf,
    first: String,
    upstream: String,
    default: String,
}

impl Clone {
    fn new() -> Clone {
        let dir = tempfile::tempdir().unwrap();
        let at = dir.path().canonicalize().unwrap();
        git(&at, &["init", "-q", "-b", "main", "."]);
        let first = commit(&at, "README", "one\n");
        let default = commit(&at, "README", "two\n");
        git(&at, &["checkout", "-q", "-b", "fix", &first]);
        let upstream = commit(&at, "fix.txt", "fixed\n");
        commit(&at, "fix.txt", "fixed again\n");
        git(
            &at,
            &["remote", "add", "origin", "git@github.com:acme/app.git"],
        );
        git(&at, &["update-ref", "refs/remotes/origin/fix", &upstream]);
        git(&at, &["update-ref", "refs/remotes/origin/main", &default]);
        git(&at, &["config", "branch.fix.remote", "origin"]);
        git(&at, &["config", "branch.fix.merge", "refs/heads/fix"]);
        Clone {
            _dir: dir,
            at,
            first,
            upstream,
            default,
        }
    }

    fn tips(&self) -> Vec<ForgeWant> {
        tip_wants(&self.at, "fix", Some("main")).unwrap()
    }

    /// A ref written as a chat writes one: any forty digits, no git asked.
    fn write_ref(&self, name: &str, oid: &str) {
        std::fs::write(self.at.join(".git").join(name), format!("{oid}\n")).unwrap();
    }
}

fn want(role: ForgeRole, oid: &str) -> ForgeWant {
    ForgeWant {
        role,
        oid: oid.to_owned(),
    }
}

fn confirmed_repo(path: &str) -> ConfirmedRepo {
    ConfirmedRepo {
        clone_key: "clone".to_owned(),
        kind: Kind::GitHub,
        host: "github.com".to_owned(),
        path: path.to_owned(),
        repo_id: 1,
        account: String::new(),
        client_id: String::new(),
    }
}

/// R-110 (#9363): a remote URL a chat wrote picks a confirmed repository or nothing, and is
/// never the address.
#[test]
fn a_planted_remote_url_never_becomes_the_address() {
    let one = [confirmed_repo("acme/app")];
    let two = [confirmed_repo("acme/app"), confirmed_repo("acme/other")];
    for planted in [
        "https://evil.example/acme/app.git",
        "https://github.com.evil.example/acme/app",
        "git@evil.example:acme/other.git",
        "https://github.com:8443/acme/other",
        "https://github.com/evil/app",
        "ext::sh -c evil",
    ] {
        let address = address_of_confirmed(&one, Some(planted)).unwrap();
        assert_eq!(
            address.url(),
            "https://github.com/acme/app.git",
            "{planted}"
        );
        assert_eq!(address_of_confirmed(&two, Some(planted)), None, "{planted}");
    }
    for names in [
        "git@github.com:Acme/Other.git",
        "https://git@github.com/acme/other",
        "ssh://git@github.com/acme/other.git",
    ] {
        let address = address_of_confirmed(&two, Some(names)).unwrap();
        assert_eq!(
            address.url(),
            "https://github.com/acme/other.git",
            "{names}"
        );
    }
    let named = Some("git@github.com:acme/app.git");
    assert_eq!(address_of_confirmed(&[], named), None);
    assert_eq!(address_of_confirmed(&two, None), None);
    assert_eq!(upstream_url(&Clone::new().at, "fix").as_deref(), named);
}

/// R-111 (#9363): a ref naming a commit the clone lacks, an object that is no commit, or a
/// commit whose history has a hole is never a want.
#[test]
fn an_unproven_want_is_never_sent() {
    let clone = Clone::new();
    clone.write_ref("refs/remotes/origin/fix", &"ab".repeat(20));
    assert_eq!(clone.tips(), [want(ForgeRole::Default, &clone.default)]);

    let tree = git(&clone.at, &["rev-parse", "HEAD^{tree}"]);
    clone.write_ref("refs/remotes/origin/fix", &tree);
    assert_eq!(clone.tips(), [want(ForgeRole::Default, &clone.default)]);

    // The first commit's object gone: both tips stand on it.
    clone.write_ref("refs/remotes/origin/fix", &clone.upstream);
    let (folder, file) = clone.first.split_at(2);
    std::fs::remove_file(clone.at.join(".git/objects").join(folder).join(file)).unwrap();
    assert_eq!(clone.tips(), []);
}

/// R-111 (#9363): a clone with a shallow file or a graft proves nothing, whatever it holds.
#[test]
fn a_shallow_clone_and_a_grafted_one_are_refused() {
    for name in [".git/shallow", ".git/info/grafts"] {
        let clone = Clone::new();
        let asked = clone.tips();
        std::fs::create_dir_all(clone.at.join(".git/info")).unwrap();
        std::fs::write(clone.at.join(name), format!("{}\n", clone.first)).unwrap();
        assert_eq!(clone.tips(), [], "{name}");
        assert_eq!(
            base_wants(&clone.at, "fix", &asked, &[]).unwrap(),
            [],
            "{name}"
        );
    }
}

/// R-112 (#9363): the tips are asked first, upstream then default; a merge base is asked only
/// for a tip that was not served, in that tip's base role, and never the tip again.
#[test]
fn wants_carry_roles_tips_first() {
    let clone = Clone::new();
    let tips = clone.tips();
    assert_eq!(
        tips,
        [
            want(ForgeRole::Upstream, &clone.upstream),
            want(ForgeRole::Default, &clone.default),
        ]
    );
    assert_eq!(base_wants(&clone.at, "fix", &tips, &tips).unwrap(), []);
    // The upstream's tip is an ancestor of `fix`, so its base is the tip itself.
    assert_eq!(
        base_wants(&clone.at, "fix", &tips, &[]).unwrap(),
        [want(ForgeRole::BaseDefault, &clone.first)]
    );
    // An upstream that moved on from the branch has a base of its own.
    git(
        &clone.at,
        &["checkout", "-q", "-b", "theirs", &clone.upstream],
    );
    let theirs = commit(&clone.at, "theirs.txt", "theirs\n");
    git(
        &clone.at,
        &["update-ref", "refs/remotes/origin/fix", &theirs],
    );
    let tips = clone.tips();
    assert_eq!(
        base_wants(&clone.at, "fix", &tips, &tips[1..]).unwrap(),
        [want(ForgeRole::BaseUpstream, &clone.upstream)]
    );
}

/// R-113 (#9363): an answer naming a commit or a role that was not asked, or one twice, is
/// refused whole.
#[test]
fn an_answer_outside_the_wants_is_refused() {
    let one = "11".repeat(20);
    let two = "22".repeat(20);
    let asked = [
        want(ForgeRole::Upstream, &one),
        want(ForgeRole::Default, &two),
    ];
    assert_eq!(answered(&asked, asked[1..].to_vec()).unwrap(), asked[1..]);
    assert_eq!(answered(&asked, Vec::new()).unwrap(), []);
    for outside in [
        vec![asked[0].clone(), want(ForgeRole::Default, &"33".repeat(20))],
        vec![want(ForgeRole::Default, &one)],
        vec![want(ForgeRole::BaseDefault, &two)],
        vec![asked[0].clone(), asked[0].clone()],
    ] {
        assert!(answered(&asked, outside.clone()).is_err(), "{outside:?}");
    }
}
