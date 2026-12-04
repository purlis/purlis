// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **`forge_data_cannot_finish_a_folder`** (R-534, C3.1; design §11 C22, §12): whatever the
//! forge says, and however a list or the RequestCache carried it, a folder is finished only
//! where its local tip is inside a merged request's head. Over a local bare origin, each leaves
//! its folder unfinished:
//!
//! - a fork's request whose head ref is the folder's branch;
//! - the same branch name in another repo, whose request merged, at the very commit this
//!   repo's folder is at: only the cache's key, which names the repo, keeps them apart;
//! - a reopened request, whose older answer, merged at the tip, the cache held: the list naming
//!   the branch drops it (`RequestCache::forget`), and the forge says it is open;
//! - a newer open request under a closed one, likewise;
//! - a merged head the tip is not inside.
//!
//! The positive control: the request of the repo's own branch, merged at its tip, finishes it.
//! Each case is shown red by a mutation of the code that holds it: the ancestry check
//! (`fork`, `past-head`), `forget` (`reopened`, `newer-open`) and the cache key's repo path
//! (`web`'s `lane`).

use std::path::Path;

use purlis_core::finished::{CacheKey, Request, RequestCache};
use purlis_core::forge::Kind;
use purlis_core::sweep::{Freshness, Pending, Trigger};

use super::super::support::{self, git};
use super::{ahead, cut, folders, swept_by};

fn sha(dir: &Path, rev: &str) -> String {
    String::from_utf8(git(dir, &["rev-parse", rev]).stdout)
        .unwrap()
        .trim()
        .to_owned()
}

fn merged(number: u64, head: String) -> Request {
    Request::Merged {
        number,
        head,
        head_ref: format!("refs/pull/{number}/head"),
        base: Some("main".into()),
    }
}

#[test]
fn forge_data_cannot_finish_a_folder() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    // The origin the clones are reached at: a bare repo, holding main.
    let away = tempfile::tempdir().unwrap();
    let origin = away.path().join("origin.git");
    git(
        away.path(),
        &["init", "-q", "--bare", "-b", "main", "origin.git"],
    );
    let origin_url = origin.to_str().unwrap();
    git(&f.clone, &["remote", "add", "origin", origin_url]);
    git(&f.clone, &["push", "-q", "origin", "main"]);

    // A fork's request, its head a commit of the fork's own on the folder's branch name, kept
    // by origin under the request's ref; the clone does not have it.
    let fork = away.path().join("fork");
    git(away.path(), &["clone", "-q", origin_url, "fork"]);
    std::fs::write(fork.join("FORK.md"), "fork\n").unwrap();
    git(&fork, &["add", "FORK.md"]);
    git(&fork, &["commit", "-q", "-m", "a fork's change"]);
    git(&fork, &["push", "-q", "origin", "HEAD:refs/pull/21/head"]);
    let fork_head = sha(&fork, "HEAD");

    // `web`, another repo with the same history, its folder on a branch named `lane` cut
    // before `api`'s `lane` is pushed, then moved to the very commit that `lane` merged at.
    let web = f.plane.join("workspaces/alpha/web");
    std::fs::create_dir_all(&web).unwrap();
    git(&web, &["init", "-q", "-b", "main", "."]);
    git(&web, &["remote", "add", "origin", origin_url]);
    git(&web, &["fetch", "-q", "origin"]);
    git(&web, &["reset", "-q", "--hard", "origin/main"]);
    let web_lane = cut(&f.plane, "alpha", "web", "lane");
    ahead(&f.plane, "alpha", "api", "forked");
    let lane = ahead(&f.plane, "alpha", "api", "lane");
    git(&f.clone, &["push", "-q", "origin", "lane"]);
    git(&web, &["fetch", "-q", "origin"]);
    git(&web_lane, &["reset", "-q", "--hard", "origin/lane"]);
    let reopened = ahead(&f.plane, "alpha", "api", "reopened");
    let newer_open = ahead(&f.plane, "alpha", "api", "newer-open");
    let past = ahead(&f.plane, "alpha", "api", "past-head");
    std::fs::write(past.join("README.md"), "after the head\n").unwrap();
    git(&past, &["commit", "-q", "-a", "-m", "after the head"]);

    let cache = RequestCache::empty();
    cache.bind("alpha", "api", Kind::GitHub, "github.com", "acme/api");
    cache.bind("alpha", "web", Kind::GitHub, "github.com", "acme/web");
    // What earlier answers left in the cache: `api`'s `lane` merged at its tip, and the older
    // requests of `reopened` and `newer-open`, merged at their tips too.
    let api = |branch: &str| CacheKey::new(Kind::GitHub, "github.com", "acme/api", branch);
    cache.keep(api("lane"), merged(11, sha(&lane, "HEAD")));
    cache.keep(api("reopened"), merged(30, sha(&reopened, "HEAD")));
    cache.keep(api("newer-open"), merged(40, sha(&newer_open, "HEAD")));
    // A list since named both branches: their answers are dropped, as the merge watch drops
    // them, and the forge is asked again.
    cache.forget(&api("reopened"));
    cache.forget(&api("newer-open"));
    let past_head = sha(&past, "HEAD~1");
    // What the forge answers each miss with: the newest request whose head is the branch.
    let forge = |_: &str, repo: &str, branch: &str| match (repo, branch) {
        ("api", "forked") => merged(21, fork_head.clone()),
        ("api", "reopened") => Request::Open { number: 31 },
        ("api", "newer-open") => Request::Open { number: 42 },
        ("api", "past-head") => merged(51, past_head.clone()),
        _ => Request::None,
    };
    let pending = Pending::new(
        folders(&[
            ("alpha", "api", "forked"),
            ("alpha", "api", "lane"),
            ("alpha", "web", "lane"),
            ("alpha", "api", "reopened"),
            ("alpha", "api", "newer-open"),
            ("alpha", "api", "past-head"),
        ]),
        Trigger::PrMergeSeen(11),
        Freshness::Fresh,
    );
    let swept = swept_by(
        &f.plane,
        pending.scope.clone(),
        pending.forges(&forge, &cache),
    );

    let proposed: Vec<(&str, &str)> = swept
        .proposed
        .iter()
        .map(|(folder, _)| (folder.repo.as_str(), folder.piece.as_str()))
        .collect();
    assert_eq!(
        proposed,
        [("api", "lane")],
        "only the repo's own merged branch at its tip is finished; kept: {:?}",
        swept.kept
    );
    let mut kept: Vec<(String, String)> = swept
        .kept
        .iter()
        .map(|(folder, _)| (folder.repo.clone(), folder.piece.clone()))
        .collect();
    kept.sort();
    assert_eq!(
        kept,
        [
            ("api".to_owned(), "forked".to_owned()),
            ("api".to_owned(), "newer-open".to_owned()),
            ("api".to_owned(), "past-head".to_owned()),
            ("api".to_owned(), "reopened".to_owned()),
            ("web".to_owned(), "lane".to_owned()),
        ]
    );
}
