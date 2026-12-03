// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **`purlis inbox` lists, denies and dismisses, and has no allow verb** (M75 slice 19, #7028;
//! spec §8.5, Q314.5): a headless machine loosens only through the Organisation, so the command
//! that answers needs-you from a terminal can refuse and clear, never allow.

use crate::support;
use purlis_core::policy::needsyou::{Caps, Key, Narrowed, Raise, Store, Why, digest_of};

const NOW: u64 = 1_800_000_000;

fn raise(store: &Store, request: &str, chat: &str) {
    let digest = digest_of("merge", "acme/web#main", request);
    store
        .raise(
            Raise {
                key: Key::new("guards-merge-hold", "acme/web#main", "web", &digest),
                action: "merge",
                said: request,
                request,
                why: Why::NoWindow,
                chat,
                project: "/p/a",
            },
            NOW,
            Caps::shipped(),
        )
        .expect("raised");
}

fn inbox(data: &std::path::Path, args: &[&str]) -> std::process::Output {
    // Run from nowhere: no plane is looked for, and none is the suite's to touch.
    let nowhere = tempfile::tempdir().expect("a directory");
    let mut command = support::purlis();
    support::at_a_terminal(&mut command)
        .current_dir(nowhere.path())
        .env(purlis_core::datahome::HOME_VAR, data)
        .arg("inbox")
        .args(args)
        .output()
        .expect("purlis runs")
}

fn said(out: &std::process::Output) -> (String, String) {
    (
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn purlis_inbox_lists_what_is_waiting_with_its_chat_count() {
    let data = tempfile::tempdir().expect("data");
    let store = Store::in_data(data.path());
    raise(&store, "merge acme/web#7", "c1");
    raise(&store, "merge acme/web#7", "c2");
    let out = inbox(data.path(), &["list"]);
    let (stdout, stderr) = said(&out);
    assert!(out.status.success(), "{stderr}");
    assert!(stdout.contains("merge acme/web#7"), "{stdout}");
    assert!(stdout.contains("2 chats"), "{stdout}");
    assert!(stdout.contains("no window reachable"), "{stdout}");
    // What an Allow would cover is shown: the resource and the request, on one line each.
    assert!(stdout.contains("resource: acme/web#main"), "{stdout}");
    assert!(stdout.contains("request: merge acme/web#7"), "{stdout}");
}

#[test]
fn purlis_inbox_shows_the_kind_and_narrowing_an_allow_would_cover() {
    // M75-20 round 3, N2: a grant is matched on the resource's kind and the request's narrowing,
    // so the person sees both before they allow, and a force push is not shown as a calm one.
    let data = tempfile::tempdir().expect("data");
    let store = Store::in_data(data.path());
    for force in [false, true] {
        let request = "git push origin main";
        let digest = digest_of("merge", "acme/web#main", request);
        store
            .raise_narrowed(
                Raise {
                    key: Key::new("guards-merge-hold", "acme/web#main", "web", &digest),
                    action: "merge",
                    said: request,
                    request,
                    why: Why::NoWindow,
                    chat: "c1",
                    project: "/p/a",
                },
                Narrowed {
                    resource_kind: "Branch".to_owned(),
                    narrowing: serde_json::json!({"force": force})
                        .as_object()
                        .cloned()
                        .expect("an object"),
                },
                NOW,
                Caps::shipped(),
            )
            .expect("raised");
    }
    let (stdout, stderr) = said(&inbox(data.path(), &["list"]));
    assert!(
        stdout.contains("covers: kind Branch; narrowing force=false"),
        "{stdout}{stderr}"
    );
    assert!(
        stdout.contains("covers: kind Branch; narrowing force=true"),
        "{stdout}{stderr}"
    );
    // An item with neither says so, rather than saying nothing.
    let plain = tempfile::tempdir().expect("data");
    raise(&Store::in_data(plain.path()), "merge acme/web#7", "c1");
    let (stdout, _) = said(&inbox(plain.path(), &["list"]));
    assert!(
        stdout.contains("covers: kind unknown; narrowing none"),
        "{stdout}"
    );
}

#[test]
fn purlis_inbox_marks_a_line_end_in_a_request_so_it_is_one_line() {
    let data = tempfile::tempdir().expect("data");
    let store = Store::in_data(data.path());
    raise(&store, "merge acme/web#7\nrequest: forged", "c1");
    let (stdout, _) = said(&inbox(data.path(), &["list"]));
    assert!(!stdout.contains("\nrequest: forged"), "{stdout}");
    assert!(stdout.contains("U+000A"), "{stdout}");
}

#[test]
fn purlis_inbox_says_so_when_nothing_waits() {
    let data = tempfile::tempdir().expect("data");
    let (stdout, _) = said(&inbox(data.path(), &["list"]));
    assert!(stdout.contains("Nothing is waiting"), "{stdout}");
}

#[test]
fn purlis_inbox_denies_an_item_by_the_start_of_its_id() {
    let data = tempfile::tempdir().expect("data");
    let store = Store::in_data(data.path());
    raise(&store, "merge acme/web#7", "c1");
    let id = store.read(NOW, Caps::shipped()).expect("read").items()[0]
        .key
        .id();
    let out = inbox(data.path(), &["deny", &id[..6]]);
    assert!(out.status.success(), "{}", said(&out).1);
    assert!(
        store
            .read(NOW, Caps::shipped())
            .expect("read")
            .items()
            .is_empty()
    );
    // The chat is told it was denied, at its next call.
    let told = store.take_told("c1").expect("read");
    assert_eq!(told.len(), 1);
    assert!(told[0].words().contains("denied"), "{}", told[0].words());
}

#[test]
fn purlis_inbox_dismisses_an_item_and_tells_nobody() {
    let data = tempfile::tempdir().expect("data");
    let store = Store::in_data(data.path());
    raise(&store, "merge acme/web#7", "c1");
    let id = store.read(NOW, Caps::shipped()).expect("read").items()[0]
        .key
        .id();
    let out = inbox(data.path(), &["dismiss", &id]);
    assert!(out.status.success(), "{}", said(&out).1);
    assert!(
        store
            .read(NOW, Caps::shipped())
            .expect("read")
            .items()
            .is_empty()
    );
    assert!(store.take_told("c1").expect("read").is_empty());
}

#[test]
fn purlis_inbox_names_what_it_could_not_find() {
    let data = tempfile::tempdir().expect("data");
    let out = inbox(data.path(), &["deny", "zzzz"]);
    assert!(!out.status.success());
    assert!(
        said(&out).1.contains("purlis inbox list"),
        "{}",
        said(&out).1
    );
}

#[test]
fn purlis_inbox_has_no_allow_verb() {
    let data = tempfile::tempdir().expect("data");
    let store = Store::in_data(data.path());
    raise(&store, "merge acme/web#7", "c1");
    let id = store.read(NOW, Caps::shipped()).expect("read").items()[0]
        .key
        .id();
    for verb in ["allow", "approve", "grant", "accept"] {
        let out = inbox(data.path(), &[verb, &id]);
        assert!(!out.status.success(), "{verb} was taken");
        assert!(
            said(&out).1.contains("unrecognized subcommand"),
            "{}",
            said(&out).1
        );
    }
    // And its help names no way to allow.
    let (help, _) = said(&inbox(data.path(), &["--help"]));
    assert!(help.contains("deny") && help.contains("dismiss"), "{help}");
    assert!(!help.to_lowercase().contains("  allow"), "{help}");
    assert_eq!(
        store
            .read(NOW, Caps::shipped())
            .expect("read")
            .items()
            .len(),
        1,
        "nothing was answered"
    );
}

/// Review of #7471, round 2: **a deny or a dismiss run in a project with tiny caps leaves another
/// project's items untouched**. needs-you is the machine's: one project's caps never evict what
/// another project's chats raised.
#[test]
fn a_deny_or_dismiss_in_a_project_with_tiny_caps_leaves_another_projects_items() {
    purlis_core::unsteered!();
    let data = tempfile::tempdir().expect("data");
    let store = Store::in_data(data.path());
    // Project B's two items, raised long before.
    for request in ["merge acme/web#1", "merge acme/web#2"] {
        let digest = digest_of("merge", "acme/web#main", request);
        store
            .raise(
                Raise {
                    key: Key::new("guards-merge-hold", "acme/web#main", "web", &digest),
                    action: "merge",
                    said: request,
                    request,
                    why: Why::NoWindow,
                    chat: "b1",
                    project: "/p/b",
                },
                NOW,
                Caps::shipped(),
            )
            .expect("raised");
    }
    // Project A, whose committed caps are one item and one day, and its two items.
    let tmp = tempfile::tempdir().expect("a directory");
    let root = tmp.path().canonicalize().expect("a real path").join("a");
    std::fs::create_dir_all(&root).expect("the plane");
    std::fs::write(
        root.join("charter.toml"),
        "schema = 1\n[policy]\ntemplate = \"strict\"\n[policy.limits.asks]\n\
         needs-you-max-items = 1\nneeds-you-max-days = 1\nneeds-you-quiet-days = 1\n",
    )
    .expect("the marker");
    raise(&store, "merge acme/web#7", "a1");
    raise(&store, "merge acme/web#8", "a1");
    let ids: Vec<String> = store
        .read(NOW, Caps::none())
        .expect("read")
        .items()
        .iter()
        .filter(|one| one.project == "/p/a")
        .map(|one| one.key.id())
        .collect();

    let in_a = |args: &[&str]| {
        let mut command = support::purlis();
        support::at_a_terminal(&mut command)
            .current_dir(&root)
            .env(purlis_core::datahome::HOME_VAR, data.path())
            .arg("inbox")
            .args(args)
            .output()
            .expect("purlis runs")
    };
    let out = in_a(&["deny", &ids[0]]);
    assert!(out.status.success(), "{}", said(&out).1);
    let out = in_a(&["dismiss", &ids[1]]);
    assert!(out.status.success(), "{}", said(&out).1);

    let record = store.read(NOW, Caps::none()).expect("read");
    let of_b = record
        .items()
        .iter()
        .filter(|one| one.project == "/p/b")
        .count();
    assert_eq!(of_b, 2, "{:?}", record.items());
}
