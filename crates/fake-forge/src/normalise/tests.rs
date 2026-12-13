// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use serde_json::{Value, json};

use super::{Normaliser, Set, SetError};

fn real() -> Normaliser {
    Normaliser::new("fixture-org", "api")
}

fn fake() -> Normaliser {
    Normaliser::new("acme", "app")
}

fn set(at: &str, by: &str) -> Set {
    Set {
        at: at.to_owned(),
        by: by.to_owned(),
    }
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(n, v)| ((*n).to_owned(), (*v).to_owned()))
        .collect()
}

#[test]
fn a_url_keeps_its_host_and_loses_only_the_owner_and_the_repo() {
    let body = json!({
        "url": "https://api.github.com/repos/fixture-org/api/commits/abc",
        "html_url": "https://github.com/fixture-org/api/pull/12",
        "note": "fixture-org/api and fixture-org",
    });
    let got = real().body(&body, &[]).unwrap();
    assert_eq!(
        got["url"],
        "https://api.github.com/repos/<owner>/<repo>/commits/abc"
    );
    assert_eq!(got["html_url"], "https://github.com/<owner>/<repo>/pull/12");
    assert_eq!(got["note"], "<owner>/<repo> and <owner>");
    // The same answer from the fake, on another host's names, is the same text.
    let other = json!({
        "url": "https://api.github.com/repos/acme/app/commits/abc",
        "html_url": "https://github.com/acme/app/pull/12",
        "note": "acme/app and acme",
    });
    assert_eq!(fake().body(&other, &[]).unwrap(), got);
}

#[test]
fn a_name_that_only_contains_the_owner_is_left_alone() {
    let body = json!({"login": "acmecorp", "other": "my-acme"});
    let got = fake().body(&body, &[]).unwrap();
    assert_eq!(got, body);
}

#[test]
fn a_host_that_differs_stays_different() {
    let a = real()
        .body(&json!({"u": "https://github.com/fixture-org/api"}), &[])
        .unwrap();
    let b = real()
        .body(&json!({"u": "https://gitlab.com/fixture-org/api"}), &[])
        .unwrap();
    assert_ne!(a, b);
}

#[test]
fn every_timestamp_is_a_time() {
    let body = json!({
        "created_at": "2026-12-06T03:04:05Z",
        "updated_at": "2026-12-06T03:04:05.123+01:00",
        "text": "pushed at 2026-12-06T03:04:05Z by someone",
        "date": "2026-12-06",
    });
    let got = real().body(&body, &[]).unwrap();
    assert_eq!(got["created_at"], "<time>");
    assert_eq!(got["updated_at"], "<time>");
    assert_eq!(got["text"], "pushed at <time> by someone");
    // A date is not a timestamp.
    assert_eq!(got["date"], "2026-12-06");
}

#[test]
fn ids_node_ids_and_shas_are_named_in_order_of_first_appearance() {
    let sha_a = "a".repeat(40);
    let sha_b = "b".repeat(40);
    let body = json!({
        "a_first": {"id": 9001, "node_id": "PR_kwDOAbCdEf1", "sha": sha_a},
        "b_second": {"id": 17, "node_id": "I_kwDOAbCdEf2", "sha": sha_b},
        "c_again": {"id": 9001, "node_id": "PR_kwDOAbCdEf1", "sha": sha_a},
        "d_gid": {"id": "gid://gitlab/Project/4", "url": format!("/commit/{sha_b}")},
    });
    let got = real().body(&body, &[]).unwrap();
    assert_eq!(
        got["a_first"],
        json!({"id": "<id:1>", "node_id": "<node:1>", "sha": "<sha:1>"})
    );
    assert_eq!(
        got["b_second"],
        json!({"id": "<id:2>", "node_id": "<node:2>", "sha": "<sha:2>"})
    );
    assert_eq!(got["c_again"], got["a_first"]);
    assert_eq!(
        got["d_gid"],
        json!({"id": "<node:3>", "url": "/commit/<sha:2>"})
    );
}

#[test]
fn a_name_given_in_one_step_is_the_name_in_the_next() {
    let mut n = real();
    let sha = "c".repeat(40);
    let one = n.body(&json!({"sha": sha, "id": 5}), &[]).unwrap();
    let two = n
        .body(&json!({"parent": sha, "id": 6, "again_id": 5}), &[])
        .unwrap();
    assert_eq!(one, json!({"sha": "<sha:1>", "id": "<id:1>"}));
    assert_eq!(
        two,
        json!({"parent": "<sha:1>", "id": "<id:2>", "again_id": "<id:1>"})
    );
}

#[test]
fn two_sides_with_other_ids_and_shas_read_the_same() {
    let one =
        json!({"id": 123456, "head": {"sha": "1".repeat(40)}, "n": [{"id": 8}, {"id": 123456}]});
    let two = json!({"id": 3, "head": {"sha": "2".repeat(40)}, "n": [{"id": 4}, {"id": 3}]});
    assert_eq!(
        real().body(&one, &[]).unwrap(),
        fake().body(&two, &[]).unwrap()
    );
}

#[test]
fn a_set_the_scenario_declares_is_read_in_the_order_of_its_key_on_both_sides() {
    // The forge lists labels in one order, the fake in another: declared, they read the same.
    let real_side = json!({"labels": [{"name": "zeta"}, {"name": "alpha"}, {"name": "mid"}]});
    let fake_side = json!({"labels": [{"name": "alpha"}, {"name": "mid"}, {"name": "zeta"}]});
    let sets = [set("labels", "name")];
    assert_eq!(
        real().body(&real_side, &sets).unwrap(),
        fake().body(&fake_side, &sets).unwrap()
    );
}

#[test]
fn a_list_the_scenario_does_not_declare_keeps_the_order_the_forge_gave() {
    let real_side = json!({"labels": [{"name": "zeta"}, {"name": "alpha"}]});
    let fake_side = json!({"labels": [{"name": "alpha"}, {"name": "zeta"}]});
    assert_ne!(
        real().body(&real_side, &[]).unwrap(),
        fake().body(&fake_side, &[]).unwrap(),
        "a different order of an undeclared list is a difference"
    );
}

#[test]
fn the_key_is_read_naturally_so_item_10_follows_item_2() {
    let body = json!([{"title": "item 10"}, {"title": "item 2"}, {"title": "item 1"}]);
    let got = real().body(&body, &[set("", "title")]).unwrap();
    assert_eq!(
        got,
        json!([{"title": "item 1"}, {"title": "item 2"}, {"title": "item 10"}])
    );
}

#[test]
fn an_id_that_appears_before_its_set_is_sorted_is_named_after_the_sort() {
    // Each side lists the same two items in its own order, with its own ids, and a request id
    // before the set. The ids are named in the order the SORTED document reads them: the parent
    // first, then `alpha`'s, then `beta`'s. Renaming before the sort would name the first item
    // of the list `<id:2>` on one side and `<id:3>` on the other.
    let real_side = json!({
        "id": 777,
        "items": [{"id": 900, "title": "beta"}, {"id": 100, "title": "alpha"}],
    });
    let fake_side = json!({
        "id": 1,
        "items": [{"id": 2, "title": "alpha"}, {"id": 3, "title": "beta"}],
    });
    let sets = [set("items", "title")];
    let want = json!({
        "id": "<id:1>",
        "items": [{"id": "<id:2>", "title": "alpha"}, {"id": "<id:3>", "title": "beta"}],
    });
    assert_eq!(real().body(&real_side, &sets).unwrap(), want);
    assert_eq!(fake().body(&fake_side, &sets).unwrap(), want);
}

#[test]
fn a_set_is_never_sorted_by_a_value_that_is_about_to_be_renamed() {
    let body = json!({"items": [{"id": 2}, {"id": 1}]});
    for key in ["id", "node_id", "sha", "head.sha", "repository_id"] {
        let err = real().body(&body, &[set("items", key)]).unwrap_err();
        assert_eq!(err, SetError::KeyIsRenamed(key.to_owned()), "{key}");
    }
}

#[test]
fn a_key_whose_value_is_a_sha_or_an_id_in_disguise_is_refused_too() {
    let body = json!({"items": [{"name": "a".repeat(40)}, {"name": "b".repeat(40)}]});
    assert!(matches!(
        real().body(&body, &[set("items", "name")]),
        Err(SetError::KeyIsRenamed(_))
    ));
}

#[test]
fn a_declared_set_that_is_not_there_names_where() {
    let body = json!({"items": {"not": "a list"}});
    assert_eq!(
        real().body(&body, &[set("items", "title")]).unwrap_err(),
        SetError::NotAList("items".to_owned())
    );
    assert_eq!(
        real().body(&body, &[set("gone", "title")]).unwrap_err(),
        SetError::NotAList("gone".to_owned())
    );
}

#[test]
fn an_item_with_no_key_names_its_place() {
    let body = json!({"items": [{"title": "a"}, {"other": 1}]});
    assert_eq!(
        real().body(&body, &[set("items", "title")]).unwrap_err(),
        SetError::NoKey("items[1]".to_owned(), "title".to_owned())
    );
}

#[test]
fn a_set_inside_every_item_of_a_list_is_sorted_in_each() {
    let body = json!({"runs": [
        {"jobs": [{"name": "b"}, {"name": "a"}]},
        {"jobs": [{"name": "d"}, {"name": "c"}]},
    ]});
    let got = real().body(&body, &[set("runs[].jobs", "name")]).unwrap();
    assert_eq!(
        got["runs"][0]["jobs"],
        json!([{"name": "a"}, {"name": "b"}])
    );
    assert_eq!(
        got["runs"][1]["jobs"],
        json!([{"name": "c"}, {"name": "d"}])
    );
}

#[test]
fn only_the_allowlisted_headers_are_kept() {
    let got = real().headers(&pairs(&[
        ("content-type", "application/json; charset=utf-8"),
        ("Authorization", "Bearer secret"),
        ("Set-Cookie", "a=b"),
        ("X-GitHub-Request-Id", "ABCD:1234"),
        ("x-oauth-scopes", "repo"),
        ("Location", "https://github.com/fixture-org/api/pull/3"),
        ("Date", "Sun, 06 Dec 2026 03:04:05 GMT"),
    ]));
    let names: Vec<&str> = got.keys().map(String::as_str).collect();
    assert_eq!(names, ["Content-Type", "Location", "X-OAuth-Scopes"]);
    assert_eq!(got["Location"], "https://github.com/<owner>/<repo>/pull/3");
    assert_eq!(got["Content-Type"], "application/json; charset=utf-8");
}

#[test]
fn a_link_header_is_read_the_same_whatever_order_its_relations_come_in() {
    let real_link = "<https://api.github.com/repositories/777/commits?page=2>; rel=\"next\", \
                     <https://api.github.com/repositories/777/commits?page=9>; rel=\"last\"";
    let fake_link = "<https://api.github.com/repositories/5/commits?page=9>; rel=\"last\", \
                     <https://api.github.com/repositories/5/commits?page=2>; rel=\"next\"";
    let a = real().headers(&pairs(&[("Link", real_link)]));
    let b = fake().headers(&pairs(&[("link", fake_link)]));
    assert_eq!(a, b);
    assert!(
        a["Link"].contains("repositories/<id:1>/commits?page=9"),
        "{a:?}"
    );
}

#[test]
fn a_body_that_is_not_an_object_is_still_read() {
    let got = real().body(&Value::Null, &[]).unwrap();
    assert_eq!(got, Value::Null);
    let got = real().body(&json!("2026-12-06T03:04:05Z"), &[]).unwrap();
    assert_eq!(got, json!("<time>"));
}

#[test]
fn the_runs_own_id_is_read_as_the_run_so_two_nights_read_the_same() {
    let night = |run: &str| {
        Normaliser::new("fixture-org", "api")
            .run(run)
            .body(
                &json!({"ref": format!("refs/heads/live/{run}/j4"), "other": "live/9999/j4"}),
                &[],
            )
            .unwrap()
    };
    assert_eq!(night("123456"), night("654321"));
    assert_eq!(night("123456")["ref"], "refs/heads/live/<run>/j4");
    // A number that only contains the run's digits is another number.
    assert_eq!(night("99")["other"], "live/9999/j4");
}

#[test]
fn the_runs_id_percent_encoded_in_a_link_headers_url_is_read_as_the_run() {
    // GitHub's commit list pages with `sha=<branch>` in its `Link` URLs, the `/`s spelled `%2F`
    // (#9316): the `F` of an escape is no letter of the run's word.
    let night = |run: &str| {
        let link = format!(
            "<https://api.github.com/repositories/777/commits?sha=live%2F{run}%2Fj4&page=2>; \
             rel=\"next\", <https://api.github.com/repositories/777/commits?sha=live%2f{run}%2fj4\
             &page=1>; rel=\"last\""
        );
        Normaliser::new("fixture-org", "api")
            .run(run)
            .headers(&pairs(&[("Link", link.as_str())]))
    };
    let got = night("4242");
    assert_eq!(got, night("8686"));
    assert!(!got["Link"].contains("4242"), "{got:?}");
    assert!(got["Link"].contains("sha=live%2F<run>%2Fj4"), "{got:?}");
    assert!(got["Link"].contains("sha=live%2f<run>%2fj4"), "{got:?}");
    // An escape still ends only the word before: digits that merely hold the run's are kept.
    let other = Normaliser::new("fixture-org", "api")
        .run("42")
        .headers(&pairs(&[(
            "Link",
            "<https://x/commits?sha=live%2F4242%2Fj4>; rel=\"next\"",
        )]));
    assert!(other["Link"].contains("live%2F4242%2Fj4"), "{other:?}");
}

#[test]
fn the_number_41_and_the_string_41_are_different_after_naming() {
    let number = real().body(&json!({"id": 41}), &[]).unwrap();
    let string = real().body(&json!({"id": "41"}), &[]).unwrap();
    assert_ne!(number, string, "{number} and {string}");
    assert_eq!(number, json!({"id": "<id:1>"}));
    assert_eq!(string, json!({"id": "<id-string:1>"}));
    let other = real().body(&json!({"repo_id": "41"}), &[]).unwrap();
    assert_eq!(other, json!({"repo_id": "<id-string:1>"}));
}

#[test]
fn ids_are_numbered_by_sorted_key_whatever_order_the_document_came_in() {
    // `from_str` keeps the order written when serde_json's `preserve_order` is on anywhere in the
    // build: the two documents hold the same object with its keys the other way round.
    let one: serde_json::Value =
        serde_json::from_str(r#"{"b": {"id": 2}, "a": {"id": 1}}"#).unwrap();
    let two: serde_json::Value =
        serde_json::from_str(r#"{"a": {"id": 9}, "b": {"id": 8}}"#).unwrap();
    assert_eq!(
        real().body(&one, &[]).unwrap(),
        real().body(&two, &[]).unwrap()
    );
    assert_eq!(
        real().body(&one, &[]).unwrap(),
        json!({"a": {"id": "<id:1>"}, "b": {"id": "<id:2>"}})
    );
}

#[test]
fn a_link_relation_the_pattern_does_not_read_keeps_the_whole_value() {
    let with_title = "<https://api.github.com/repositories/777/commits?page=2>; title=\"x\"; rel=\"next\", \
                      <https://api.github.com/repositories/777/commits?page=9>; rel=\"last\"";
    let kept = real().headers(&pairs(&[("Link", with_title)]));
    assert!(kept["Link"].contains("title=\"x\""), "{kept:?}");
    assert!(kept["Link"].contains("rel=\"next\""), "{kept:?}");
    let other =
        "<https://api.github.com/repositories/777/commits?page=2>; rel=\"next\", <https://x>";
    let kept = real().headers(&pairs(&[("Link", other)]));
    assert!(kept["Link"].contains("<https://x>"), "{kept:?}");
}
