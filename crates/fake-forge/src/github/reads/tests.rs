// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! One test per path of A2a2 (#8984): `search/issues`, `compare`, `contents`, `git/trees`,
//! `commits` and `rate_limit`, each driven through [`Upstream::send`] as the listener drives the
//! fake. No test reads or waits on the wall.

use base64::Engine as _;
use serde_json::{Value, json};

use super::super::tests::{Answer, Fx, numbers, validation};
use crate::{git_in, git_ok};

const ROOT: &str = "https://api.github.com/";

impl Fx {
    fn search(&self, q: &str) -> Answer {
        self.send("GET", &format!("{ROOT}search/issues?q={q}"), vec![], &[])
    }

    /// `main` moved on by a commit adding `docs/guide.md` and `docs/img/x.txt`; its sha.
    fn docs(&self) -> String {
        let bare = self.forge.bare();
        let main = self.forge.tip("main").unwrap();
        let guide = git_in(bare, &["hash-object", "-w", "--stdin"], b"guide\n");
        let x = git_in(bare, &["hash-object", "-w", "--stdin"], b"x\n");
        let img = git_in(
            bare,
            &["mktree"],
            format!("100644 blob {x}\tx.txt\n").as_bytes(),
        );
        let docs = git_in(
            bare,
            &["mktree"],
            format!("100644 blob {guide}\tguide.md\n040000 tree {img}\timg\n").as_bytes(),
        );
        let listing = git_in(bare, &["ls-tree", &main], b"");
        let root = git_in(
            bare,
            &["mktree"],
            format!("{listing}\n040000 tree {docs}\tdocs\n").as_bytes(),
        );
        let commit = git_in(
            bare,
            &["commit-tree", &root, "-p", &main, "-m", "docs"],
            b"",
        );
        self.set("main", &commit);
        commit
    }

    fn tree_of(&self, rev: &str) -> String {
        git_in(
            self.forge.bare(),
            &["rev-parse", &format!("{rev}^{{tree}}")],
            b"",
        )
    }
}

fn shas(list: &Value) -> Vec<String> {
    list.as_array()
        .unwrap()
        .iter()
        .map(|c| c["sha"].as_str().unwrap().to_owned())
        .collect()
}

fn paths(tree: &Value) -> Vec<String> {
    tree["tree"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["path"].as_str().unwrap().to_owned())
        .collect()
}

// ---- search/issues ----

#[test]
fn search_issues_finds_by_repo_kind_state_label_and_author() {
    let fx = Fx::new();
    fx.branch("fix", "a.txt", "a");
    fx.call(
        "POST",
        "issues",
        &json!({"title": "one", "labels": ["bug"]}),
    );
    fx.open_pull("fix");
    fx.call(
        "POST",
        "issues",
        &json!({"title": "three", "labels": ["good first issue"]}),
    );
    fx.call("PATCH", "issues/3", &json!({"state": "closed"}));

    // As the forge proxy sends it: `:` and `/` escaped, spaces as `+`.
    let issues = fx.search("repo%3Aacme%2Fapp+is%3Aissue");
    assert_eq!(issues.status, 200, "{}", issues.body);
    assert_eq!(issues.body["total_count"], 2);
    assert_eq!(issues.body["incomplete_results"], false);
    assert_eq!(numbers(&issues.body["items"]), [3, 1]);
    assert_eq!(issues.body["items"][0]["score"], 1.0);

    let pulls = fx.search("repo:acme/app+is:pr");
    assert_eq!(numbers(&pulls.body["items"]), [2]);
    assert_eq!(
        pulls.body["items"][0]["pull_request"]["url"],
        "https://api.github.com/repos/acme/app/pulls/2"
    );
    assert_eq!(
        numbers(&fx.search("repo:acme/app+is:pull-request").body["items"]),
        [2]
    );
    assert_eq!(
        numbers(&fx.search("repo:acme/app+is:issue+is:open").body["items"]),
        [1]
    );
    assert_eq!(
        numbers(&fx.search("repo:acme/app+is:issue+state:closed").body["items"]),
        [3]
    );
    assert_eq!(
        numbers(&fx.search("repo:acme/app+is:closed").body["items"]),
        [3]
    );
    assert_eq!(
        numbers(&fx.search("repo:acme/app+label:BUG").body["items"]),
        [1],
        "a label matches case aside"
    );
    assert_eq!(
        numbers(&fx.search("repo:acme/app+label:%22good+first+issue%22").body["items"]),
        [3],
        "a quoted label holds its spaces"
    );
    assert_eq!(
        numbers(&fx.search("repo:acme/app+author:octocat").body["items"]),
        [3, 2, 1]
    );
    assert_eq!(
        numbers(&fx.search("repo:acme/app+author:@me+is:issue").body["items"]),
        [3, 1]
    );
    fx.no_unknown();
}

#[test]
fn a_label_list_with_a_comma_matches_either_and_two_label_qualifiers_both() {
    let fx = Fx::new();
    fx.call("POST", "issues", &json!({"title": "a", "labels": ["bug"]}));
    fx.call(
        "POST",
        "issues",
        &json!({"title": "b", "labels": ["bug", "question"]}),
    );
    fx.call(
        "POST",
        "issues",
        &json!({"title": "c", "labels": ["question"]}),
    );

    assert_eq!(
        numbers(&fx.search("repo:acme/app+label:bug,question").body["items"]),
        [3, 2, 1]
    );
    assert_eq!(
        numbers(&fx.search("repo:acme/app+label:bug+label:question").body["items"]),
        [2]
    );
    fx.no_unknown();
}

#[test]
fn a_milestone_qualifier_matches_by_the_milestones_quoted_title() {
    // What `gh issue list --milestone "M66 · UI system"` searches for (#8084).
    let fx = Fx::new();
    fx.call("POST", "milestones", &json!({"title": "M66 · UI system"}));
    fx.call("POST", "milestones", &json!({"title": "M12"}));
    fx.call("POST", "issues", &json!({"title": "a", "milestone": 1}));
    fx.call("POST", "issues", &json!({"title": "b", "milestone": 2}));
    fx.call("POST", "issues", &json!({"title": "c"}));

    assert_eq!(
        numbers(
            &fx.search("repo:acme/app+milestone:%22M66+%C2%B7+UI+system%22")
                .body["items"]
        ),
        [1]
    );
    assert_eq!(
        numbers(&fx.search("repo:acme/app+milestone:m12+type:issue").body["items"]),
        [2]
    );
    assert_eq!(
        numbers(&fx.search("repo:acme/app+milestone:M13").body["items"]),
        Vec::<u64>::new()
    );
    fx.no_unknown();
}

#[test]
fn search_issues_sorts_orders_and_pages_with_a_link_on_search() {
    let fx = Fx::new();
    fx.open_issue("a");
    fx.open_issue("b");
    fx.open_issue("c");
    fx.tick();
    fx.call("POST", "issues/1/comments", &json!({"body": "x"}));

    let q = "repo%3Aacme%2Fapp+is%3Aissue";
    let get = |rest: &str| {
        fx.send(
            "GET",
            &format!("{ROOT}search/issues?q={q}{rest}"),
            vec![],
            &[],
        )
    };
    assert_eq!(
        numbers(&get("&sort=created&order=asc").body["items"]),
        [1, 2, 3]
    );
    assert_eq!(numbers(&get("&sort=updated").body["items"]), [1, 3, 2]);
    assert_eq!(
        numbers(&get("&sort=comments&order=desc").body["items"]),
        [1, 3, 2]
    );

    let first = get("&per_page=2");
    assert_eq!(first.body["total_count"], 3, "the count is of every match");
    assert_eq!(numbers(&first.body["items"]), [3, 2]);
    let link = first.header("Link").expect("a Link header");
    assert!(
        link.contains(&format!(
            "<{ROOT}search/issues?q={q}&per_page=2&page=2>; rel=\"next\""
        )),
        "{link}"
    );
    assert_eq!(numbers(&get("&per_page=2&page=2").body["items"]), [1]);
    fx.no_unknown();
}

#[test]
fn a_free_word_finds_an_item_by_a_whole_word_of_its_title_body_or_comments() {
    let fx = Fx::new();
    fx.call("POST", "issues", &json!({"title": "The Blocker"}));
    fx.call(
        "POST",
        "issues",
        &json!({"title": "two", "body": "blocker, in its body"}),
    );
    fx.call("POST", "issues", &json!({"title": "blockers"}));
    fx.call("POST", "issues/3/comments", &json!({"body": "edited"}));

    let found = |q: &str| numbers(&fx.search(&format!("repo:acme/app+{q}")).body["items"]);
    assert_eq!(found("blocker"), [2, 1]);
    assert_eq!(found("EDITED"), [3]);
    assert_eq!(found("blocker+two"), [2]);
    fx.no_unknown();
}

#[test]
fn a_search_term_the_fake_does_not_model_is_an_unknown_row_naming_it() {
    let fx = Fx::new();
    fx.open_issue("duplicate");

    let free = fx.search("repo:acme/app+is:issue+dup-licate");
    assert_eq!(free.status, 404, "{}", free.body);
    fx.search("repo:acme/app+in:title+is:issue");
    fx.search("repo:acme/app+-label:bug");
    fx.search("repo:acme/app+is:merged");
    fx.search("is:issue+author:octocat");
    fx.send(
        "GET",
        &format!("{ROOT}search/issues?q=repo:acme/app&sort=reactions"),
        vec![],
        &[],
    );

    assert_eq!(
        fx.forge.unknown(),
        [
            "GET api.github.com/search/issues?q=dup-licate",
            "GET api.github.com/search/issues?q=in:title",
            "GET api.github.com/search/issues?q=-label:bug",
            "GET api.github.com/search/issues?q=is:merged",
            "GET api.github.com/search/issues?q=(no repo:)",
            "GET api.github.com/search/issues?sort=reactions",
        ]
    );
}

#[test]
fn a_search_of_another_repo_or_login_or_of_nothing_is_githubs_422() {
    let fx = Fx::new();

    for q in ["repo:acme/other+is:issue", "repo:acme/app+author:nobody"] {
        let refused = fx.search(q);
        let row = validation(&refused);
        assert_eq!(row["resource"], "Search", "{}", refused.body);
        assert_eq!(row["field"], "q");
        assert_eq!(row["code"], "invalid");
        assert!(
            row["message"]
                .as_str()
                .unwrap()
                .starts_with("The listed users and repositories cannot be searched"),
            "{}",
            refused.body
        );
    }
    let none = fx.send("GET", &format!("{ROOT}search/issues"), vec![], &[]);
    let row = validation(&none);
    assert_eq!(
        row,
        json!({"resource": "Search", "field": "q", "code": "missing"})
    );
    fx.no_unknown();
}

// ---- compare ----

#[test]
fn compare_reads_ahead_behind_its_commits_and_files_with_slashes_in_both_refs() {
    let fx = Fx::new();
    let main = fx.forge.tip("main").unwrap();
    fx.set("release/1.x", &main);
    let head = fx.branch("feature/a/b", "a.txt", "a\nb\n");

    let ahead = fx.get("compare/release/1.x...feature/a/b");
    assert_eq!(ahead.status, 200, "{}", ahead.body);
    assert_eq!(ahead.body["status"], "ahead");
    assert_eq!(ahead.body["ahead_by"], 1);
    assert_eq!(ahead.body["behind_by"], 0);
    assert_eq!(ahead.body["total_commits"], 1);
    assert_eq!(shas(&ahead.body["commits"]), std::slice::from_ref(&head));
    assert_eq!(ahead.body["base_commit"]["sha"], main);
    assert_eq!(ahead.body["merge_base_commit"]["sha"], main);
    assert_eq!(ahead.body["files"][0]["filename"], "a.txt");
    assert_eq!(ahead.body["files"][0]["status"], "added");
    assert_eq!(ahead.body["files"][0]["additions"], 2);
    assert_eq!(
        ahead.body["html_url"],
        "https://github.com/acme/app/compare/release/1.x...feature/a/b"
    );

    let moved = fx.commit(&main, "b.txt", "b");
    fx.set("main", &moved);
    let diverged = fx.get("compare/main...acme:feature/a/b");
    assert_eq!(diverged.body["status"], "diverged", "{}", diverged.body);
    assert_eq!(diverged.body["ahead_by"], 1);
    assert_eq!(diverged.body["behind_by"], 1);
    assert_eq!(diverged.body["merge_base_commit"]["sha"], main);

    let behind = fx.get(&format!("compare/{moved}...{main}"));
    assert_eq!(behind.body["status"], "behind", "{}", behind.body);
    assert_eq!(behind.body["total_commits"], 0);
    assert_eq!(fx.get("compare/main...main").body["status"], "identical");
    fx.no_unknown();
}

#[test]
fn compare_of_a_ref_that_is_not_there_is_githubs_404() {
    let fx = Fx::new();
    let main = fx.forge.tip("main").unwrap();
    let ahead = fx.commit(&main, "a.txt", "a");
    fx.set("main", &ahead);

    for path in [
        "compare/main...nope",
        "compare/nope...main",
        "compare/main...other:main",
        // Revision syntax is no ref name: `main~1` names nothing here.
        "compare/main~1...main",
    ] {
        let missing = fx.get(path);
        assert_eq!(missing.status, 404, "{path}: {}", missing.body);
        assert_eq!(missing.body["message"], "Not Found", "{path}");
    }
    fx.no_unknown();
}

// ---- contents ----

#[test]
fn contents_reads_a_file_as_base64_and_a_directory_as_its_entries() {
    let fx = Fx::new();
    fx.docs();

    let readme = fx.get("contents/README.md");
    assert_eq!(readme.status, 200, "{}", readme.body);
    assert_eq!(readme.body["type"], "file");
    assert_eq!(readme.body["encoding"], "base64");
    assert_eq!(readme.body["name"], "README.md");
    assert_eq!(readme.body["path"], "README.md");
    assert_eq!(readme.body["size"], 6);
    let wrapped = readme.body["content"].as_str().unwrap();
    assert!(
        wrapped.ends_with('\n') && wrapped.lines().all(|l| l.len() <= 60),
        "GitHub's lines of 60, each ended: {wrapped:?}"
    );
    let content: String = wrapped.chars().filter(|c| *c != '\n').collect();
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(content)
        .unwrap();
    assert_eq!(bytes, b"hello\n");
    let blob = git_in(fx.forge.bare(), &["rev-parse", "main:README.md"], b"");
    assert_eq!(readme.body["sha"], blob);
    assert_eq!(
        readme.body["download_url"],
        "https://raw.githubusercontent.com/acme/app/main/README.md"
    );

    let docs = fx.get("contents/docs");
    assert_eq!(docs.status, 200, "{}", docs.body);
    let entries: Vec<(String, String, u64)> = docs
        .body
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            (
                e["path"].as_str().unwrap().to_owned(),
                e["type"].as_str().unwrap().to_owned(),
                e["size"].as_u64().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        entries,
        [
            ("docs/guide.md".into(), "file".into(), 6),
            ("docs/img".into(), "dir".into(), 0),
        ]
    );
    assert_eq!(docs.body[1]["download_url"], Value::Null);

    assert_eq!(
        fx.get("contents/docs/").body,
        docs.body,
        "a trailing slash names the same"
    );

    // 100 bytes are 136 characters of base64: lines of 60, 60 and 16.
    fx.branch("long", "long.txt", &"x".repeat(100));
    let long = fx.get("contents/long.txt?ref=long");
    let lines: Vec<usize> = long.body["content"]
        .as_str()
        .unwrap()
        .lines()
        .map(str::len)
        .collect();
    assert_eq!(lines, [60, 60, 16], "{}", long.body);

    let nested = fx.get("contents/docs/img/x.txt");
    assert_eq!(nested.body["path"], "docs/img/x.txt", "{}", nested.body);
    let root = fx.get("contents");
    let names: Vec<&str> = root
        .body
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["README.md", "docs"]);
    assert_eq!(fx.get("contents/").body, root.body);
    fx.no_unknown();
}

#[test]
fn contents_reads_at_a_ref_and_a_missing_path_or_ref_is_githubs_404() {
    let fx = Fx::new();
    let head = fx.branch("feature/x", "a.txt", "a");

    let on_branch = fx.get("contents/a.txt?ref=feature/x");
    assert_eq!(on_branch.status, 200, "{}", on_branch.body);
    assert_eq!(
        on_branch.body["url"],
        "https://api.github.com/repos/acme/app/contents/a.txt?ref=feature/x"
    );
    assert_eq!(
        fx.get(&format!("contents/a.txt?ref={head}")).status,
        200,
        "a commit's sha is a ref too"
    );
    for path in [
        "contents/a.txt",
        "contents/a.txt?ref=nope",
        "contents/README.md/more",
    ] {
        let missing = fx.get(path);
        assert_eq!(missing.status, 404, "{path}: {}", missing.body);
        assert_eq!(missing.body["message"], "Not Found");
        assert_eq!(
            missing.body["documentation_url"],
            "https://docs.github.com/rest/repos/contents#get-repository-content"
        );
    }
    fx.no_unknown();
}

// ---- git/trees ----

#[test]
fn git_trees_lists_one_level_and_with_recursive_every_level() {
    let fx = Fx::new();
    fx.docs();
    let root = fx.tree_of("main");

    let top = fx.get("git/trees/main");
    assert_eq!(top.status, 200, "{}", top.body);
    assert_eq!(top.body["sha"], root);
    assert_eq!(top.body["truncated"], false);
    assert_eq!(paths(&top.body), ["README.md", "docs"]);
    assert_eq!(top.body["tree"][0]["type"], "blob");
    assert_eq!(top.body["tree"][0]["mode"], "100644");
    assert_eq!(top.body["tree"][0]["size"], 6);
    assert_eq!(top.body["tree"][1]["type"], "tree");
    assert_eq!(top.body["tree"][1]["mode"], "040000");
    assert!(
        top.body["tree"][1].get("size").is_none(),
        "a tree has no size"
    );

    let every = fx.get("git/trees/main?recursive=1");
    assert_eq!(
        paths(&every.body),
        [
            "README.md",
            "docs",
            "docs/guide.md",
            "docs/img",
            "docs/img/x.txt"
        ]
    );
    assert_eq!(
        paths(&fx.get("git/trees/main?recursive=0").body),
        paths(&every.body),
        "any value of recursive recurses, as GitHub documents"
    );
    assert_eq!(fx.get(&format!("git/trees/{root}")).body, top.body);
    let docs_tree = git_in(fx.forge.bare(), &["rev-parse", "main:docs"], b"");
    let docs = fx.get(&format!("git/trees/{docs_tree}"));
    assert_eq!(paths(&docs.body), ["guide.md", "img"]);
    fx.no_unknown();
}

#[test]
fn git_trees_of_a_name_that_is_not_there_is_githubs_404() {
    let fx = Fx::new();
    for path in [
        "git/trees/nope",
        "git/trees/main~1",
        "git/trees/0123456789abcdef",
    ] {
        let missing = fx.get(path);
        assert_eq!(missing.status, 404, "{path}: {}", missing.body);
        assert_eq!(missing.body["message"], "Not Found");
    }
    fx.no_unknown();
}

// ---- commits ----

#[test]
fn commits_lists_newest_first_from_the_default_branch_a_named_one_and_by_path() {
    let fx = Fx::new();
    let first = fx.forge.tip("main").unwrap();
    let second = fx.commit(&first, "a.txt", "a");
    let third = fx.commit(&second, "b.txt", "b");
    fx.set("main", &third);
    fx.set("feature/x", &second);

    let all = fx.get("commits");
    assert_eq!(all.status, 200, "{}", all.body);
    assert_eq!(
        shas(&all.body),
        [third.clone(), second.clone(), first.clone()]
    );
    assert_eq!(all.body[0]["commit"]["message"], "change b.txt");
    assert_eq!(all.body[0]["parents"][0]["sha"], second);
    assert_eq!(
        shas(&fx.get("commits?sha=feature/x").body),
        [second.clone(), first.clone()]
    );
    assert_eq!(
        shas(&fx.get("commits?path=a.txt").body),
        std::slice::from_ref(&second)
    );
    assert_eq!(
        shas(
            &fx.get(&format!("commits?sha={second}&per_page=1&page=2"))
                .body
        ),
        [first]
    );
    fx.no_unknown();
}

/// GitHub's commit list does not count: a full page names a `next` page and the true `last`
/// one even when nothing follows, and a short page names neither (captured from github.com on
/// 2026-12-09; the forge-live scenario `j4-push-and-repush` read it from the real forge).
#[test]
fn the_commit_list_links_a_next_page_after_every_full_page_as_github_does() {
    let fx = Fx::new();
    let first = fx.forge.tip("main").unwrap();
    let second = fx.commit(&first, "a.txt", "a");
    let third = fx.commit(&second, "b.txt", "b");
    fx.set("live/1/two", &second);
    fx.set("live/1/three", &third);
    let url = |query: &str| format!("<https://api.github.com/repositories/41/commits?{query}>");

    let whole = fx.get("commits?sha=live/1/two&per_page=2");
    assert_eq!(shas(&whole.body), [second.clone(), first.clone()]);
    assert_eq!(
        whole.header("Link").map(str::to_owned),
        Some(format!(
            "{}; rel=\"next\", {}; rel=\"last\"",
            url("sha=live/1/two&per_page=2&page=2"),
            url("sha=live/1/two&per_page=2&page=1"),
        ))
    );
    assert_eq!(
        fx.get("commits?sha=live/1/two&per_page=3").header("Link"),
        None,
        "a short first page names no other"
    );
    let after = fx.get("commits?sha=live/1/two&per_page=2&page=2");
    assert_eq!(shas(&after.body), Vec::<String>::new());
    assert_eq!(
        after.header("Link").map(str::to_owned),
        Some(format!(
            "{}; rel=\"first\", {}; rel=\"prev\"",
            url("sha=live/1/two&per_page=2&page=1"),
            url("sha=live/1/two&per_page=2&page=1"),
        ))
    );
    assert_eq!(
        fx.get("commits?sha=live/1/three&per_page=2")
            .header("Link")
            .map(str::to_owned),
        Some(format!(
            "{}; rel=\"next\", {}; rel=\"last\"",
            url("sha=live/1/three&per_page=2&page=2"),
            url("sha=live/1/three&per_page=2&page=2"),
        ))
    );
    fx.no_unknown();
}

#[test]
fn git_ref_heads_reads_a_branch_with_slashes_and_not_a_tag_or_a_sha() {
    let fx = Fx::new();
    let head = fx.branch("live/42/j4", "a.txt", "one\n");
    crate::git_ok(fx.forge.bare(), &["update-ref", "refs/tags/v1", &head]);

    let found = fx.get("git/ref/heads/live/42/j4");
    assert_eq!(found.status, 200, "{}", found.body);
    assert_eq!(found.body["ref"], "refs/heads/live/42/j4");
    assert_eq!(found.body["object"]["sha"], head);
    assert_eq!(found.body["object"]["type"], "commit");
    for not_a_branch in ["git/ref/heads/v1", &format!("git/ref/heads/{head}")] {
        let missing = fx.get(not_a_branch);
        assert_eq!(missing.status, 404, "{not_a_branch}");
    }
    fx.no_unknown();
}

#[test]
fn commits_sha_reads_one_commit_with_its_stats_and_files() {
    let fx = Fx::new();
    let root = fx.forge.tip("main").unwrap();
    let head = fx.branch("feature/x", "a.txt", "one\ntwo\n");

    let by_sha = fx.get(&format!("commits/{head}"));
    assert_eq!(by_sha.status, 200, "{}", by_sha.body);
    assert_eq!(by_sha.body["sha"], head);
    assert_eq!(by_sha.body["parents"][0]["sha"], root);
    assert_eq!(
        by_sha.body["stats"],
        json!({"total": 2, "additions": 2, "deletions": 0})
    );
    assert_eq!(by_sha.body["files"][0]["filename"], "a.txt");
    assert_eq!(by_sha.body["files"][0]["status"], "added");
    assert_eq!(
        fx.get("commits/feature/x").body,
        by_sha.body,
        "a branch with a slash"
    );

    let first = fx.get(&format!("commits/{root}"));
    assert_eq!(
        first.body["files"][0]["filename"], "README.md",
        "{}",
        first.body
    );
    assert_eq!(first.body["parents"], json!([]));

    let missing = fx.get("commits/nope");
    assert_eq!(missing.status, 422, "{}", missing.body);
    assert_eq!(missing.body["message"], "No commit found for SHA: nope");
    fx.no_unknown();
}

// ---- rate_limit ----

#[test]
fn rate_limit_is_a_static_plausible_answer() {
    let fx = Fx::new();

    let limit = fx.send("GET", &format!("{ROOT}rate_limit"), vec![], &[]);
    assert_eq!(limit.status, 200, "{}", limit.body);
    let core = &limit.body["resources"]["core"];
    assert_eq!(core["limit"], 5000);
    assert!(core["remaining"].as_u64().unwrap() <= 5000);
    assert_eq!(
        core["used"].as_u64().unwrap() + core["remaining"].as_u64().unwrap(),
        5000
    );
    assert!(
        core["reset"].as_u64().unwrap() > 1_767_225_600,
        "after the fake's epoch"
    );
    assert_eq!(limit.body["resources"]["search"]["limit"], 30);
    assert_eq!(limit.body["resources"]["graphql"]["limit"], 5000);
    assert_eq!(&limit.body["rate"], core);
    fx.tick();
    let again = fx.send("GET", &format!("{ROOT}rate_limit"), vec![], &[]);
    assert_eq!(again.body, limit.body, "static");
    fx.no_unknown();
}

// ---- the unknown-key rule ----

#[test]
fn a_query_key_the_new_paths_do_not_read_is_an_unknown_row() {
    let fx = Fx::new();
    git_ok(fx.forge.bare(), &["tag", "v1", "main"]);

    for (path, row) in [
        (
            "compare/main...main?per_page=1",
            "repos/acme/app/compare/main...main?per_page",
        ),
        (
            "contents/README.md?foo=1",
            "repos/acme/app/contents/README.md?foo",
        ),
        (
            "git/trees/main?depth=2",
            "repos/acme/app/git/trees/main?depth",
        ),
        ("commits?author=octocat", "repos/acme/app/commits?author"),
        ("commits/v1?page=2", "repos/acme/app/commits/v1?page"),
    ] {
        let answer = fx.get(path);
        assert_eq!(answer.status, 404, "{path}: {}", answer.body);
        assert_eq!(answer.body["unknown"], format!("GET api.github.com/{row}"));
    }
    fx.send("GET", &format!("{ROOT}rate_limit?x=1"), vec![], &[]);
    fx.send(
        "GET",
        &format!("{ROOT}search/issues?q=repo:acme/app&advanced_search=true"),
        vec![],
        &[],
    );
    let rows = fx.forge.unknown();
    assert_eq!(
        rows[5..],
        [
            "GET api.github.com/rate_limit?x",
            "GET api.github.com/search/issues?advanced_search",
        ]
    );
}

// ---- the repo's own read (#739) ----

#[test]
fn the_repo_read_gives_the_signed_in_users_permissions_as_a_test_sets_them() {
    let fx = Fx::new();
    let read = || {
        let answer = fx.send("GET", &format!("{ROOT}repos/acme/app"), vec![], &[]);
        assert_eq!(answer.status, 200, "{}", answer.body);
        answer.body
    };
    let repo = read();
    assert_eq!(repo["full_name"], "acme/app");
    assert_eq!(repo["default_branch"], "main");
    assert_eq!(
        repo["permissions"],
        json!({"admin": true, "maintain": true, "push": true, "triage": true, "pull": true}),
        "octocat owns the repo"
    );
    fx.forge.set_permission("triage");
    assert_eq!(
        read()["permissions"],
        json!({"admin": false, "maintain": false, "push": false, "triage": true, "pull": true})
    );
    fx.forge.set_permission("pull");
    assert_eq!(
        read()["permissions"],
        json!({"admin": false, "maintain": false, "push": false, "triage": false, "pull": true})
    );
    fx.no_unknown();
}

#[test]
#[should_panic(expected = "\"write\" is none of pull, triage, push, maintain, admin")]
fn a_permission_github_has_no_rest_name_for_is_refused() {
    Fx::new().forge.set_permission("write");
}

// ---- the recorded answers' shapes (phase A's rule) ----

const RECORDINGS: &str = "../purlis-core/tests/forge_contract/github";

/// Where `fake` lacks a key `recorded` has, or holds another kind of value there. A `null` in
/// the recording says nothing of the kind; a list's first items are compared.
fn shape_gaps(recorded: &Value, fake: &Value, at: &str, gaps: &mut Vec<String>) {
    match (recorded, fake) {
        (Value::Null, _) => {}
        (Value::Object(r), Value::Object(f)) => {
            for (key, value) in r {
                let here = format!("{at}.{key}");
                match f.get(key) {
                    Some(f) => shape_gaps(value, f, &here, gaps),
                    None => gaps.push(format!("{here} is missing")),
                }
            }
        }
        (Value::Array(r), Value::Array(f)) => match (r.first(), f.first()) {
            (Some(r), Some(f)) => shape_gaps(r, f, &format!("{at}[]"), gaps),
            (Some(_), None) => gaps.push(format!("{at} is an empty list")),
            _ => {}
        },
        (Value::Bool(_), Value::Bool(_))
        | (Value::Number(_), Value::Number(_))
        | (Value::String(_), Value::String(_)) => {}
        (r, f) => gaps.push(format!("{at} is {f}, where the recording has {r}")),
    }
}

/// An exchange's fields as a JSON object: a `typed` field read as JSON, a `text` one as a
/// string.
fn fields(exchange: &Value) -> serde_json::Map<String, Value> {
    let mut out = serde_json::Map::new();
    for field in exchange["call"]["fields"].as_array().into_iter().flatten() {
        let (kind, pair) = field
            .as_object()
            .and_then(|f| f.iter().next())
            .expect("a field");
        let (k, v) = (pair[0].as_str().unwrap(), pair[1].as_str().unwrap());
        let value = if kind == "typed" {
            serde_json::from_str(v).unwrap_or_else(|_| json!(v))
        } else {
            json!(v)
        };
        out.insert(k.to_owned(), value);
    }
    out
}

/// Replays each exchange of `recordings/github/<name>.json` that `pick` takes (by its REST
/// path, or `graphql`) against the fake, with `acme/api` read as `acme/app`, and returns where
/// an answer's shape is not the recorded one: the whole answer for REST, the part at `pointer`
/// for GraphQL. `adjust` changes the fields first (a `sha` the fake's head must match). Asserts
/// it replayed at least one.
fn recorded_shape_gaps(
    fx: &Fx,
    name: &str,
    pick: &dyn Fn(&str) -> bool,
    pointer: &str,
    adjust: &dyn Fn(&mut serde_json::Map<String, Value>),
) -> Vec<String> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(RECORDINGS)
        .join(format!("{name}.json"));
    let recording: Value =
        serde_json::from_str(&std::fs::read_to_string(&path).expect("the recording reads"))
            .expect("the recording is JSON");
    let mut gaps = Vec::new();
    let mut replayed = 0;
    for exchange in recording["exchanges"].as_array().expect("exchanges") {
        let endpoint = &exchange["call"]["endpoint"];
        let (method, below) = match endpoint["rest"]["path"].as_str() {
            Some(p) => (
                endpoint["rest"]["method"].as_str().unwrap_or("GET"),
                p.replacen("repos/acme/api", "repos/acme/app", 1),
            ),
            None if endpoint == "graphql" => ("POST", "graphql".to_owned()),
            None => continue,
        };
        if !pick(&below) {
            continue;
        }
        let mut sent = fields(exchange);
        adjust(&mut sent);
        let body = if below == "graphql" {
            let query = sent.remove("query").expect("a query");
            if sent.get("name") == Some(&json!("api")) {
                sent.insert("name".to_owned(), json!("app"));
            }
            json!({"query": query, "variables": sent})
        } else if sent.is_empty() {
            Value::Null
        } else {
            Value::Object(sent)
        };
        let bytes = if body.is_null() {
            Vec::new()
        } else {
            body.to_string().into_bytes()
        };
        let answer = fx.send(method, &format!("{ROOT}{below}"), vec![], &bytes);
        assert!(
            (200..300).contains(&answer.status) && answer.body.get("errors").is_none(),
            "{name}: {method} {below} answered {}: {}",
            answer.status,
            answer.body
        );
        let out = exchange["reply"]["out"]
            .as_str()
            .expect("a recorded answer");
        let recorded: Value = serde_json::from_str(out).expect("the recorded answer is JSON");
        let (recorded, fake) = if below == "graphql" {
            (
                recorded
                    .pointer(pointer)
                    .expect("the recorded part")
                    .clone(),
                answer.body.pointer(pointer).cloned().unwrap_or(Value::Null),
            )
        } else {
            (recorded, answer.body)
        };
        shape_gaps(
            &recorded,
            &fake,
            &format!("{name}: {method} {below}"),
            &mut gaps,
        );
        replayed += 1;
    }
    assert!(replayed > 0, "{name} has no exchange to replay");
    gaps
}

#[test]
fn the_fakes_repo_merge_and_closed_issue_answers_have_the_shapes_the_github_recordings_hold() {
    let keep = |_: &mut serde_json::Map<String, Value>| {};

    // The repo's own read, with `permissions`, as two recordings hold it.
    let fx = Fx::new();
    fx.forge.set_permission("triage");
    for name in ["about", "fork_for"] {
        let gaps = recorded_shape_gaps(&fx, name, &|p| p == "repos/acme/app", "", &keep);
        assert!(gaps.is_empty(), "{gaps:#?}");
    }

    // `merge_at` merges pull request 12, pinning its head.
    let fx = Fx::new();
    for n in 1..=11 {
        fx.open_issue(&format!("Issue {n}"));
    }
    let head = fx.branch("api-2", "api.txt", "2");
    let made = fx.call(
        "POST",
        "pulls",
        &json!({"title": "api-2", "head": "api-2", "base": "main", "body": "Closes #11"}),
    );
    assert_eq!(made.body["number"], 12, "{}", made.body);
    let gaps = recorded_shape_gaps(&fx, "merge_at", &|p| p.ends_with("/merge"), "", &|sent| {
        sent.insert("sha".to_owned(), json!(head));
    });
    assert!(gaps.is_empty(), "{gaps:#?}");
    assert_eq!(fx.get("issues/11").body["state_reason"], "completed");

    // `read` reads issue 12, labelled and in a milestone, which pull request 20 closed by
    // merging; its GraphQL lists that pull request among `closedByPullRequestsReferences`.
    let fx = Fx::new();
    for n in 1..=19 {
        fx.open_issue(&format!("Issue {n}"));
    }
    let made = fx.call(
        "POST",
        "milestones",
        &json!({"title": "v1", "due_on": "2026-10-31T07:00:00Z"}),
    );
    assert_eq!(made.status, 201, "{}", made.body);
    let patched = fx.call(
        "PATCH",
        "issues/12",
        &json!({"labels": ["ws:alpha"], "milestone": 1,
                "body": "What the todo said.\n\nSecond paragraph."}),
    );
    assert_eq!(patched.status, 200, "{}", patched.body);
    fx.branch("fix", "fix.txt", "fixed");
    let made = fx.call(
        "POST",
        "pulls",
        &json!({"title": "Fix", "head": "fix", "base": "main", "body": "Fixes #12"}),
    );
    assert_eq!(made.body["number"], 20, "{}", made.body);
    assert_eq!(fx.call("PUT", "pulls/20/merge", &json!({})).status, 200);
    let gaps = recorded_shape_gaps(&fx, "read", &|p| p == "repos/acme/app/issues/12", "", &keep);
    // The two the model has no objects for: nothing in the fake assigns an issue or gives it a
    // type (`graphql::resolve` answers `assignees` empty and `issueType` null for the same
    // reason). Every key of the closing (`state`, `state_reason`) is the recording's.
    assert_eq!(
        gaps,
        [
            "read: GET repos/acme/app/issues/12.assignees is an empty list",
            "read: GET repos/acme/app/issues/12.type is missing",
        ],
    );
    let gaps = recorded_shape_gaps(
        &fx,
        "read",
        &|p| p == "graphql",
        "/data/repository/issue/closedByPullRequestsReferences",
        &keep,
    );
    assert!(gaps.is_empty(), "{gaps:#?}");
    let read = fx.send(
        "POST",
        &format!("{ROOT}graphql"),
        vec![],
        json!({"query": "{ repository(owner: \"acme\", name: \"app\") { issue(number: 12) { \
                closedByPullRequestsReferences(first: 5, includeClosedPrs: true) { nodes { number state } } } } }"})
        .to_string()
        .as_bytes(),
    );
    assert_eq!(
        read.body["data"]["repository"]["issue"]["closedByPullRequestsReferences"]["nodes"],
        json!([{"number": 20, "state": "MERGED"}]),
        "{}",
        read.body
    );

    // `update` (W11) changes issue 12's title, body, state, labels and milestone. A form's
    // `labels[]` is the list GitHub's JSON body names `labels`.
    let as_json = |sent: &mut serde_json::Map<String, Value>| {
        if let Some(label) = sent.remove("labels[]") {
            sent.insert("labels".to_owned(), json!([label]));
        }
    };
    let gaps = recorded_shape_gaps(
        &fx,
        "update",
        &|p| p == "repos/acme/app/issues/12",
        "",
        &as_json,
    );
    // As for `read`, nothing in the fake assigns an issue.
    assert_eq!(
        gaps,
        ["update: PATCH repos/acme/app/issues/12.assignees is an empty list"],
    );
    let changed = fx.get("issues/12").body;
    assert_eq!(
        (
            &changed["title"],
            &changed["state"],
            &changed["labels"][0]["name"]
        ),
        (
            &json!("Port the picker to React"),
            &json!("closed"),
            &json!("bug")
        ),
        "{changed}"
    );
    fx.no_unknown();
}
