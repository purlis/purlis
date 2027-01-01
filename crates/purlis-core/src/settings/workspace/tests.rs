// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::fs;
use std::path::Path;

use super::*;
use crate::manifest::{self, Ownership};
use crate::settings::{Edit, Found, Step, Value};

/// A plane with the workspace `alpha`, whose `workspace.json` is `manifest` when there is one.
fn plane(manifest: Option<&str>) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("charter.toml"), "schema = 1\n").unwrap();
    let ws = dir.path().join("workspaces/alpha");
    fs::create_dir_all(&ws).unwrap();
    if let Some(text) = manifest {
        fs::write(ws.join("workspace.json"), text).unwrap();
    }
    dir
}

fn on_disk(root: &Path) -> String {
    fs::read_to_string(root.join("workspaces/alpha/workspace.json")).unwrap()
}

/// A manifest charter wrote: stamped with the digest of the rest.
fn charters(doc: serde_json::Value) -> String {
    let mut doc = doc;
    let digest = manifest::digest(&doc);
    doc["charter_generated"] = serde_json::Value::String(digest);
    crate::pyjson::dumps_indent2(&doc)
}

fn old() -> String {
    charters(serde_json::json!({
        "name": "alpha",
        "description": "",
        "repos": [{"name": "widget"}],
        "updated_at": "2026-09-17T14:01:35+00:00",
        "updated_by": "me",
    }))
}

fn at(path: &[&str], value: Option<Value>) -> Edit {
    Edit {
        path: path.iter().map(|s| Step::Key((*s).to_owned())).collect(),
        value,
    }
}

fn off() -> Edit {
    at(
        &["extensions", "stats", "enabled"],
        Some(Value::Bool(false)),
    )
}

#[test]
fn an_old_workspace_json_reads_with_no_settings_and_nothing_to_refuse() {
    let dir = plane(Some(&old()));
    let read = read_file(dir.path(), "alpha").unwrap();
    assert!(read.exists);
    assert_eq!(read.file, "workspaces/alpha/workspace.json");
    assert_eq!(read.text, old());
    assert!(read.fields.is_empty());
    assert!(read.refusals.is_empty(), "{:?}", read.refusals);
}

#[test]
fn a_saved_setting_lands_under_settings_and_keeps_every_other_key_where_it_was() {
    let dir = plane(Some(&old()));
    save(dir.path(), "alpha", Some(&old()), &[off()]).unwrap();
    let text = on_disk(dir.path());
    let doc: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        doc["settings"],
        serde_json::json!({"extensions": {"stats": {"enabled": false}}})
    );
    let keys: Vec<&str> = doc
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        keys,
        [
            "name",
            "description",
            "repos",
            "updated_at",
            "updated_by",
            "charter_generated",
            "settings"
        ]
    );
    assert_eq!(doc["updated_at"], "2026-09-17T14:01:35+00:00");
    // Charter wrote it before, so it is still charter's: the digest was taken again.
    assert_eq!(manifest::ownership(Some(&text)), Ownership::Charter);
    let read = read_file(dir.path(), "alpha").unwrap();
    assert_eq!(
        read.fields,
        vec![(
            vec![
                Step::Key("extensions".into()),
                Step::Key("stats".into()),
                Step::Key("enabled".into()),
            ],
            Found::Value(Value::Bool(false)),
        )]
    );
}

#[test]
fn a_hand_written_manifest_stays_the_operators_after_a_save() {
    // The automatic writers leave an operator's manifest alone; a settings save must not hand
    // it back to them by stamping it.
    let hand = "{\n  \"name\": \"alpha\",\n  \"repos\": []\n}\n";
    let dir = plane(Some(hand));
    save(dir.path(), "alpha", Some(hand), &[off()]).unwrap();
    let text = on_disk(dir.path());
    assert_eq!(manifest::ownership(Some(&text)), Ownership::Operator);
    assert!(!text.contains("_generated"), "{text}");
}

#[test]
fn removing_the_last_setting_leaves_the_manifest_as_it_was() {
    let dir = plane(Some(&old()));
    save(dir.path(), "alpha", Some(&old()), &[off()]).unwrap();
    let now = on_disk(dir.path());
    save(
        dir.path(),
        "alpha",
        Some(&now),
        &[at(&["extensions", "stats", "enabled"], None)],
    )
    .unwrap();
    assert_eq!(on_disk(dir.path()), old());
}

#[test]
fn a_manifest_changed_since_it_was_read_is_not_written_over() {
    let dir = plane(Some(&old()));
    let refused = save(dir.path(), "alpha", Some("{}"), &[off()]).unwrap_err();
    assert_eq!(
        refused,
        vec![
            "workspaces/alpha/workspace.json changed on disk since this tab read it, so nothing \
             was saved. Read it again, then make the change again."
                .to_owned()
        ]
    );
    assert_eq!(on_disk(dir.path()), old());
}

#[test]
fn a_value_the_reader_would_ignore_is_refused_in_its_words() {
    let dir = plane(Some(&old()));
    let refused = save(
        dir.path(),
        "alpha",
        Some(&old()),
        &[at(
            &["extensions", "stats", "enabled"],
            Some(Value::Text("no".into())),
        )],
    )
    .unwrap_err();
    assert_eq!(
        refused,
        vec![
            "settings.extensions.stats.enabled in workspaces/alpha/workspace.json is not true or \
             false"
                .to_owned()
        ]
    );
    assert_eq!(on_disk(dir.path()), old());
}

#[test]
fn a_settings_key_no_reader_reads_is_refused() {
    let text = r#"{"name": "alpha", "settings": {"extensions": {}, "colour": "red"}}"#;
    assert_eq!(
        refusals(text, "alpha"),
        vec![
            "settings.colour in workspaces/alpha/workspace.json is not read — a workspace's \
             settings hold extensions, harness_skills, theme, skills, runners, code \
             and nothing else"
                .to_owned()
        ]
    );
}

#[test]
fn settings_that_is_not_an_object_is_refused() {
    assert_eq!(
        refusals(r#"{"settings": ["stats"]}"#, "alpha"),
        vec![
            "settings in workspaces/alpha/workspace.json is not an object — a workspace's \
             settings are {\"extensions\": {\"<id>\": {\"enabled\": …, \"settings\": {…}}}}"
                .to_owned()
        ]
    );
}

#[test]
fn a_manifest_that_is_not_json_has_no_form() {
    let dir = plane(Some("{\"name\": "));
    let read = read_file(dir.path(), "alpha").unwrap();
    assert!(!read.parsed);
    let whys: Vec<String> = read.refusals.iter().map(|one| one.why.clone()).collect();
    assert_eq!(
        whys,
        vec![
            "workspaces/alpha/workspace.json is not a JSON object, so purlis reads no settings \
             from it — mend it by hand"
                .to_owned()
        ]
    );
    assert_eq!(read.refusals[0].key, None);
    let refused = save(dir.path(), "alpha", Some("{\"name\": "), &[off()]).unwrap_err();
    assert_eq!(refused, whys);
}

#[test]
fn a_workspace_with_no_manifest_gets_one_at_its_first_save() {
    let dir = plane(None);
    let read = read_file(dir.path(), "alpha").unwrap();
    assert!(!read.exists);
    save(dir.path(), "alpha", None, &[off()]).unwrap();
    let text = on_disk(dir.path());
    let doc: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(doc["name"], "alpha");
    assert_eq!(doc["repos"], serde_json::json!([]));
    assert_eq!(doc["settings"]["extensions"]["stats"]["enabled"], false);
    assert_eq!(manifest::ownership(Some(&text)), Ownership::Charter);
}

#[test]
fn a_secret_shaped_value_is_refused_by_its_kind_and_never_quoted() {
    let dir = plane(Some(&old()));
    let token = "AKIAIOSFODNN7EXAMPLE";
    let refused = save(
        dir.path(),
        "alpha",
        Some(&old()),
        &[at(
            &["extensions", "stats", "settings", "token"],
            Some(Value::Text(token.into())),
        )],
    )
    .unwrap_err();
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(refused[0].contains("AWS access key"), "{refused:?}");
    assert!(!refused[0].contains(token));
    assert_eq!(on_disk(dir.path()), old());
}

#[test]
fn a_secret_typed_through_its_escapes_is_refused_as_the_manifest_reads_it() {
    let dir = plane(Some(&old()));
    let typed = format!("\\u0041{}", ["KIA", "IOSFODNN7EXAMPLE"].concat());
    let refused = save(
        dir.path(),
        "alpha",
        Some(&old()),
        &[at(
            &["extensions", "stats", "settings", "note"],
            Some(Value::Text(typed)),
        )],
    )
    .unwrap_err();
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(refused[0].contains("AWS access key"), "{refused:?}");
    assert_eq!(on_disk(dir.path()), old());
}

#[test]
fn a_workspace_that_is_gone_is_said_and_never_made_again_by_a_save() {
    // Settings left open at the Workspace level can name a workspace deleted since; its first save
    // must not bring the directory back with one file in it.
    let dir = plane(None);
    fs::remove_dir_all(dir.path().join("workspaces/alpha")).unwrap();
    let gone = "there is no workspace 'alpha' in this plane any more, so it has no settings";
    assert_eq!(read_file(dir.path(), "alpha").unwrap_err(), gone);
    assert_eq!(
        save(dir.path(), "alpha", None, &[off()]).unwrap_err(),
        vec![gone.to_owned()]
    );
    assert!(!dir.path().join("workspaces/alpha").exists());
}

#[test]
fn a_name_that_is_not_a_workspace_is_refused_before_it_is_joined_onto_a_path() {
    let dir = plane(None);
    assert!(read_file(dir.path(), "../x").is_err());
    assert!(save(dir.path(), "../x", None, &[off()]).is_err());
    assert_eq!(read(dir.path(), "../x"), None);
}

#[test]
fn what_a_save_writes_is_what_the_resolver_reads_in_that_workspace_and_nowhere_else() {
    use crate::extension::project::{Choices, Installed, Source, State, resolve};
    let dir = plane(Some(&old()));
    save(dir.path(), "alpha", Some(&old()), &[off()]).unwrap();
    let stats = Installed {
        id: "stats".into(),
        name: "Stats".into(),
        approved: true,
        settings: Vec::new(),
    };
    let state = |workspace: Option<&str>| {
        let got = resolve(
            std::slice::from_ref(&stats),
            &Choices::read_in(dir.path(), workspace),
        )
        .remove(0);
        (got.state, got.source)
    };
    assert_eq!(state(Some("alpha")), (State::Off, Source::Workspace));
    assert_eq!(state(None), (State::On, Source::Default));
    assert_eq!(state(Some("beta")), (State::On, Source::Default));
}

#[test]
fn a_saved_theme_and_colour_are_what_the_theme_resolver_reads_in_that_workspace() {
    // charter-app#281: `theme` is a table a workspace's settings may hold.
    use crate::extension::project::theme::{self, Colour, Pick};
    let dir = plane(Some(&old()));
    save(
        dir.path(),
        "alpha",
        Some(&old()),
        &[
            at(&["theme", "use"], Some(Value::Text("purlis-light".into()))),
            at(&["theme", "colour"], Some(Value::Text("teal".into()))),
        ],
    )
    .unwrap();
    let got = theme::resolve(&[], None, &theme::Said::read_in(dir.path(), Some("alpha")));
    assert_eq!(
        (got.draws, got.colour),
        (
            Some(Pick::BuiltIn("purlis-light")),
            Some(Colour::Palette("teal"))
        )
    );
    assert!(read_file(dir.path(), "alpha").unwrap().refusals.is_empty());
}

#[test]
fn a_colour_the_theme_reader_would_ignore_is_refused_in_its_words() {
    let dir = plane(Some(&old()));
    let refused = save(
        dir.path(),
        "alpha",
        Some(&old()),
        &[at(&["theme", "colour"], Some(Value::Text("mauve".into())))],
    )
    .unwrap_err();
    assert_eq!(
        refused,
        vec![
            "settings.theme.colour in workspaces/alpha/workspace.json is \"mauve\", which is not \
             red, orange, yellow, green, teal, blue, purple, pink or #rrggbb"
                .to_owned()
        ]
    );
    assert_eq!(on_disk(dir.path()), old());
}

#[test]
fn null_reads_as_not_set() {
    let table =
        table_in(r#"{"settings": {"extensions": {"stats": {"enabled": null}}}}"#).expect("a table");
    assert_eq!(
        table.to_string(),
        "[extensions.stats]\n",
        "the null was carried into the table"
    );
}

// -------------------------------------------------------------------------------------
// A workspace's old harness plugins (charter-app#282, ignored since #3467)
// -------------------------------------------------------------------------------------

#[test]
fn a_workspaces_old_harness_plugins_are_refused_nothing_and_a_save_keeps_them() {
    // #3467: ignored, said once by their own Notice, and never rewritten by another save.
    let text = r#"{"settings": {"harness_plugins": {"cursor": {"x@y": 3}}}}"#;
    assert_eq!(refusals(text, "alpha"), Vec::<String>::new());
    let dir = plane(Some(&old()));
    save(
        dir.path(),
        "alpha",
        Some(&old()),
        &[at(
            &["harness_plugins", "claude", "purlis@inline"],
            Some(Value::Bool(false)),
        )],
    )
    .expect("saved: the table is no longer read");
    assert!(read_file(dir.path(), "alpha").unwrap().refusals.is_empty());
}

#[test]
fn a_manifest_that_is_there_but_cannot_be_read_is_said_and_never_saved_over() {
    // A directory where `workspace.json` belongs: there, and nothing charter can read. Taking it
    // for an absent manifest would show an empty form and let a save make a new one.
    let dir = plane(None);
    fs::create_dir(dir.path().join("workspaces/alpha/workspace.json")).unwrap();

    let err = read_file(dir.path(), "alpha").unwrap_err();
    assert!(err.contains("could not be read"), "{err}");
    let err = save(dir.path(), "alpha", None, &[off()]).unwrap_err();
    assert!(err[0].contains("could not be read"), "{err:?}");
}

// ---------------------------------------------------------------------------------------
// Edit as JSON (NO-7, #1232): the whole manifest as text
// ---------------------------------------------------------------------------------------

#[test]
fn a_hand_written_manifest_saved_as_text_is_written_as_typed_and_stays_the_operators() {
    let hand = "{\n  \"name\": \"alpha\",\n  \"repos\": []\n}\n";
    let typed = "{\"name\": \"alpha\", \"repos\": [], \"description\": \"mended\"}\n";
    let dir = plane(Some(hand));
    save_text(dir.path(), "alpha", Some(hand), typed).unwrap();
    assert_eq!(on_disk(dir.path()), typed);
    assert_eq!(manifest::ownership(Some(typed)), Ownership::Operator);
}

#[test]
fn charters_manifest_saved_as_text_stays_charters_with_the_text_it_was_given() {
    let dir = plane(Some(&old()));
    let mut doc: serde_json::Value = serde_json::from_str(&old()).unwrap();
    doc["description"] = serde_json::json!("mended by hand");
    let typed = serde_json::to_string(&doc).unwrap();
    save_text(dir.path(), "alpha", Some(&old()), &typed).unwrap();
    let text = on_disk(dir.path());
    assert_eq!(
        manifest::ownership(Some(&text)),
        Ownership::Charter,
        "{text}"
    );
    let now: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(now["description"], "mended by hand");
    assert_eq!(now["repos"], serde_json::json!([{"name": "widget"}]));
}

#[test]
fn text_that_is_not_a_json_object_is_refused_and_nothing_is_written() {
    let dir = plane(Some(&old()));
    for typed in ["{\"name\": ", "[1, 2]", ""] {
        let refused = save_text(dir.path(), "alpha", Some(&old()), typed).unwrap_err();
        assert_eq!(refused.len(), 1, "{refused:?}");
        assert!(
            refused[0].starts_with(
                "workspaces/alpha/workspace.json would not be a JSON object, so nothing was saved"
            ),
            "{refused:?}"
        );
        assert_eq!(on_disk(dir.path()), old());
    }
}

#[test]
fn a_manifest_changed_since_its_text_was_read_is_not_written_over() {
    let dir = plane(Some(&old()));
    let refused = save_text(dir.path(), "alpha", Some("{}"), "{\"name\": \"alpha\"}").unwrap_err();
    assert_eq!(
        refused,
        vec![
            "workspaces/alpha/workspace.json changed on disk since this tab read it, so nothing \
             was saved. Read it again, then make the change again."
                .to_owned()
        ]
    );
    assert_eq!(on_disk(dir.path()), old());
}

#[test]
fn text_the_reader_would_refuse_is_refused_unless_the_file_already_held_it() {
    let held = r#"{"name": "alpha", "settings": {"colour": "red"}}"#;
    let dir = plane(Some(held));
    // What the file already holds is not this save's to answer for: the description is mended.
    let mended = r#"{"name": "alpha", "description": "x", "settings": {"colour": "red"}}"#;
    save_text(dir.path(), "alpha", Some(held), mended).unwrap();
    assert_eq!(on_disk(dir.path()), mended);
    // A new one is refused in the reader's words.
    let worse = r#"{"name": "alpha", "settings": {"colour": "red", "extensions": {"stats": {"enabled": "no"}}}}"#;
    let refused = save_text(dir.path(), "alpha", Some(mended), worse).unwrap_err();
    assert_eq!(
        refused,
        vec![
            "settings.extensions.stats.enabled in workspaces/alpha/workspace.json is not true or \
             false"
                .to_owned()
        ]
    );
    assert_eq!(on_disk(dir.path()), mended);
}

#[test]
fn a_secret_anywhere_in_the_text_is_refused_by_its_kind_and_never_quoted() {
    let dir = plane(Some(&old()));
    let token = "AKIAIOSFODNN7EXAMPLE";
    let typed = format!(r#"{{"name": "alpha", "description": "{token}"}}"#);
    let refused = save_text(dir.path(), "alpha", Some(&old()), &typed).unwrap_err();
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(refused[0].contains("AWS access key"), "{refused:?}");
    assert!(!refused[0].contains(token));
    assert_eq!(on_disk(dir.path()), old());
}

#[test]
fn a_manifest_that_is_not_json_is_mended_as_text() {
    let broken = "{\"name\": ";
    let dir = plane(Some(broken));
    let mended = "{\"name\": \"alpha\"}\n";
    save_text(dir.path(), "alpha", Some(broken), mended).unwrap();
    assert_eq!(on_disk(dir.path()), mended);
    assert!(read_file(dir.path(), "alpha").unwrap().parsed);
}

#[test]
fn a_workspace_with_no_manifest_gets_the_text_as_its_first_and_charters() {
    let dir = plane(None);
    save_text(
        dir.path(),
        "alpha",
        None,
        "{\"name\": \"alpha\", \"repos\": []}",
    )
    .unwrap();
    let text = on_disk(dir.path());
    assert_eq!(
        manifest::ownership(Some(&text)),
        Ownership::Charter,
        "{text}"
    );
}

#[test]
fn a_text_save_of_a_workspace_that_is_gone_never_makes_it_again() {
    let dir = plane(None);
    fs::remove_dir_all(dir.path().join("workspaces/alpha")).unwrap();
    assert!(save_text(dir.path(), "alpha", None, "{}").is_err());
    assert!(!dir.path().join("workspaces/alpha").exists());
}

#[test]
fn a_secret_is_refused_as_the_manifest_reads_it_not_only_as_typed() {
    // `\u0041` is `A`: what is read, and what charter's own writer puts on disk, is the secret.
    let typed = r#"{"name": "alpha", "description": "\u0041KIAIOSFODNN7EXAMPLE"}"#;
    let hand = "{\n  \"name\": \"alpha\",\n  \"repos\": []\n}\n";
    for (whose, before) in [("the operator's", hand.to_owned()), ("charter's", old())] {
        let dir = plane(Some(&before));
        let refused = save_text(dir.path(), "alpha", Some(&before), typed).unwrap_err();
        assert_eq!(refused.len(), 1, "{whose}: {refused:?}");
        assert!(
            refused[0].contains("AWS access key"),
            "{whose}: {refused:?}"
        );
        assert!(
            !refused[0].contains("KIAIOSFODNN7EXAMPLE"),
            "{whose}: {refused:?}"
        );
        assert_eq!(on_disk(dir.path()), before, "{whose}");
    }
}

#[test]
fn every_escaped_spelling_the_project_save_refuses_is_refused_here() {
    // The same answer as the project save (#1304): a text that parses is refused for the
    // secret it spells; one that does not is refused as no JSON object. Either way, untouched.
    let hand = "{\n  \"name\": \"alpha\",\n  \"repos\": []\n}\n";
    for shape in crate::secretshape::escaped::shapes() {
        let typed = &shape.text;
        for (whose, before) in [("the operator's", hand.to_owned()), ("charter's", old())] {
            let dir = plane(Some(&before));
            let refused = save_text(dir.path(), "alpha", Some(&before), typed).unwrap_err();
            if serde_json::from_str::<Json>(typed).is_ok_and(|doc| doc.is_object()) {
                assert!(
                    refused
                        .iter()
                        .any(|why| why.contains(&format!("holds a secret ({})", shape.kind))),
                    "{whose}: {typed}: {refused:?}"
                );
            }
            for value in ["KIAIOSFODNN7EXAMPLE", "0123456789abcdef", "hunter2"] {
                assert!(
                    !refused.iter().any(|why| why.contains(value)),
                    "{whose}: {typed}: {refused:?}"
                );
            }
            assert_eq!(on_disk(dir.path()), before, "{whose}: {typed}");
        }
    }
}

#[test]
fn a_manifest_with_escapes_and_no_secret_is_saved() {
    let (_, typed) = crate::secretshape::escaped::clean().remove(0);
    let before = old();
    let dir = plane(Some(&before));
    save_text(dir.path(), "alpha", Some(&before), &typed).unwrap();
}

// ---------------------------------------------------------------------------------------
// #1292: validators for `repos` and `name` in a raw edit, and the manifest's lock
// ---------------------------------------------------------------------------------------

#[test]
fn a_name_that_is_not_the_workspaces_folder_is_refused_in_the_readers_shape() {
    let dir = plane(Some(&old()));
    for typed in [
        r#"{"name": "beta", "repos": []}"#,
        r#"{"name": 7, "repos": []}"#,
    ] {
        let refused = save_text(dir.path(), "alpha", Some(&old()), typed).unwrap_err();
        assert_eq!(refused.len(), 1, "{typed}: {refused:?}");
        assert!(
            refused[0].starts_with("name in workspaces/alpha/workspace.json is not \"alpha\""),
            "{refused:?}"
        );
        assert_eq!(on_disk(dir.path()), old(), "{typed}");
    }
    // The folder's own name, and none at all, are written.
    save_text(dir.path(), "alpha", Some(&old()), r#"{"repos": []}"#).unwrap();
}

#[test]
fn repos_that_are_not_a_list_of_name_records_are_refused_in_the_readers_shape() {
    let dir = plane(Some(&old()));
    for (typed, starts) in [
        (
            r#"{"name": "alpha", "repos": {"widget": {}}}"#,
            "repos in workspaces/alpha/workspace.json is not a list",
        ),
        (
            r#"{"name": "alpha", "repos": ["widget"]}"#,
            "repos in workspaces/alpha/workspace.json has an entry (1)",
        ),
        (
            r#"{"name": "alpha", "repos": [{"name": "widget"}, {"branch": "main"}]}"#,
            "repos in workspaces/alpha/workspace.json has an entry (2)",
        ),
        (
            r#"{"name": "alpha", "repos": [{"name": "../escape"}]}"#,
            "repos in workspaces/alpha/workspace.json has an entry (1)",
        ),
        (
            r#"{"name": "alpha", "repos": [{"name": "widget", "branch": 3}]}"#,
            "repos in workspaces/alpha/workspace.json has an entry (1)",
        ),
    ] {
        let refused = save_text(dir.path(), "alpha", Some(&old()), typed).unwrap_err();
        assert_eq!(refused.len(), 1, "{typed}: {refused:?}");
        assert!(refused[0].starts_with(starts), "{typed}: {refused:?}");
        assert_eq!(on_disk(dir.path()), old(), "{typed}");
    }
    // Records with and without a branch are what the readers read.
    let typed =
        r#"{"name": "alpha", "repos": [{"name": "widget", "branch": "main"}, {"name": "gadget"}]}"#;
    save_text(dir.path(), "alpha", Some(&old()), typed).unwrap();
}

#[test]
fn a_manifest_already_holding_an_odd_name_or_repos_can_still_be_mended_elsewhere() {
    let held = r#"{"name": "beta", "repos": "widget"}"#;
    let dir = plane(Some(held));
    // Not this edit's to answer for: the description is what changed.
    let mended = r#"{"name": "beta", "repos": "widget", "description": "x"}"#;
    save_text(dir.path(), "alpha", Some(held), mended).unwrap();
    assert_eq!(on_disk(dir.path()), mended);
}

#[test]
fn a_save_waits_for_the_manifests_lock_and_keeps_what_was_written_while_it_waited() {
    let dir = plane(Some(&old()));
    let root = dir.path().to_path_buf();
    let ws = crate::workspaces::Plane::open(&root)
        .workspace("alpha")
        .unwrap();
    let held = ws.manifest_lock().unwrap();
    let saving = {
        let root = root.clone();
        let base = old();
        std::thread::spawn(move || save(&root, "alpha", Some(&base), &[off()]))
    };
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(
        on_disk(&root),
        old(),
        "the save wrote while the lock was held"
    );
    // A writer holding the lock changes the file: the waiting save must see it, not write
    // over it from what it read before.
    let mut doc: serde_json::Value = serde_json::from_str(&old()).unwrap();
    doc["repos"] = serde_json::json!([{"name": "widget"}, {"name": "gadget"}]);
    let written = charters(doc);
    fs::write(root.join("workspaces/alpha/workspace.json"), &written).unwrap();
    drop(held);
    let refused = saving.join().unwrap().unwrap_err();
    assert!(refused[0].contains("changed on disk"), "{refused:?}");
    assert_eq!(on_disk(&root), written);
}

/// #1292: a save that waited on the lock while the workspace was renamed refuses, and never
/// makes `workspaces/<old>` again.
#[test]
fn a_save_that_waited_while_the_workspace_was_renamed_refuses_and_makes_no_old_folder() {
    let dir = plane(Some(&old()));
    let root = dir.path().to_path_buf();
    let ws = crate::workspaces::Plane::open(&root)
        .workspace("alpha")
        .unwrap();
    let held = ws.manifest_lock().unwrap();
    let saving = {
        let root = root.clone();
        let base = old();
        std::thread::spawn(move || save_text(&root, "alpha", Some(&base), &old()))
    };
    std::thread::sleep(std::time::Duration::from_millis(300));
    fs::rename(root.join("workspaces/alpha"), root.join("workspaces/beta")).unwrap();
    drop(held);
    let refused = saving.join().unwrap().unwrap_err();
    assert!(
        refused[0].contains("was renamed or removed while this waited"),
        "{refused:?}"
    );
    assert!(!root.join("workspaces/alpha").exists());
}

/// #1292: a branch is held to what `git check-ref-format --branch` takes, unless the file
/// already held that exact record.
#[test]
fn a_branch_git_would_not_take_is_refused_unless_the_file_held_it() {
    let dir = plane(Some(&old()));
    for branch in [
        "-x",
        "a..b",
        "refs/heads/ok",
        "",
        "a b",
        "x.lock",
        "@",
        "a~1",
    ] {
        let typed =
            serde_json::json!({"name": "alpha", "repos": [{"name": "widget", "branch": branch}]})
                .to_string();
        let refused = save_text(dir.path(), "alpha", Some(&old()), &typed)
            .expect_err(&format!("{branch:?} was written"));
        assert_eq!(refused.len(), 1, "{branch:?}: {refused:?}");
        assert!(
            refused[0].starts_with("repos in workspaces/alpha/workspace.json has an entry (1)"),
            "{branch:?}: {refused:?}"
        );
        assert_eq!(on_disk(dir.path()), old(), "{branch:?}");
    }
    for branch in ["feature/x", "main", "HEAD"] {
        let typed =
            serde_json::json!({"name": "alpha", "repos": [{"name": "widget", "branch": branch}]})
                .to_string();
        let base = on_disk(dir.path());
        save_text(dir.path(), "alpha", Some(&base), &typed)
            .unwrap_or_else(|why| panic!("{branch:?}: {why:?}"));
    }
    let held = r#"{"name": "alpha", "repos": [{"name": "widget", "branch": "-x"}]}"#;
    let dir = plane(Some(held));
    let mended =
        r#"{"name": "alpha", "repos": [{"name": "widget", "branch": "-x"}], "description": "x"}"#;
    save_text(dir.path(), "alpha", Some(held), mended).unwrap();
}

#[test]
fn what_the_manifest_held_lets_through_only_that_value_never_a_new_one_in_its_place() {
    // The file held one odd entry (2) and an odd name. An edit that keeps them is written; one
    // that puts a NEW odd entry or name where they stood is refused, though its sentence would
    // read the same.
    let held = r#"{"name": "beta", "repos": [{"name": "widget"}, 5]}"#;
    let dir = plane(Some(held));
    for typed in [
        r#"{"name": "beta", "repos": [{"name": "widget"}, {"name": "../escape"}]}"#,
        r#"{"name": "gamma", "repos": [{"name": "widget"}, 5]}"#,
    ] {
        let refused = save_text(dir.path(), "alpha", Some(held), typed).unwrap_err();
        assert_eq!(refused.len(), 1, "{typed}: {refused:?}");
        assert_eq!(on_disk(dir.path()), held, "{typed}");
    }
    let kept = r#"{"name": "beta", "repos": [5, {"name": "widget"}], "description": "x"}"#;
    save_text(dir.path(), "alpha", Some(held), kept).unwrap();
    assert_eq!(on_disk(dir.path()), kept);
}

/// **A workspace's standing refusals say their key under `settings`** (#1292): the key a setting
/// at the Workspace level holds, with a dotted extension id as one step.
#[test]
fn a_workspace_refusal_carries_its_key_under_settings() {
    let manifest =
        r#"{"name": "alpha", "settings": {"extensions": {"my.ext": {"enabled": 1}}, "odd": 1}}"#;
    let refusals = standing(manifest, "alpha");
    let keys: Vec<_> = refusals.iter().map(|one| one.key.clone()).collect();
    assert!(keys.contains(&Some(vec!["odd".to_owned()])), "{refusals:?}");
    assert!(
        keys.contains(&Some(vec![
            "extensions".to_owned(),
            "my.ext".to_owned(),
            "enabled".to_owned()
        ])),
        "{refusals:?}"
    );
}

/// **The theme and harness-skill readers hand a workspace's keys over too** (#1292), each under
/// `settings`, with a skill name as one step.
#[test]
fn a_workspaces_theme_and_harness_skill_refusals_carry_their_keys() {
    let manifest = r#"{"name": "alpha", "settings": {
        "theme": {"use": 3, "shade": "x"},
        "harness_skills": {"nope": {}, "codex": {"a.b": 1}}
    }}"#;
    let refusals = standing(manifest, "alpha");
    let key_of = |said: &str| {
        let found: Vec<_> = refusals
            .iter()
            .filter(|one| one.why.contains(said))
            .collect();
        assert_eq!(found.len(), 1, "{said:?} in {refusals:#?}");
        found[0].key.clone()
    };
    let keys = |k: &[&str]| Some(k.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>());
    assert_eq!(key_of("settings.theme.use in"), keys(&["theme", "use"]));
    assert_eq!(key_of("settings.theme.shade in"), keys(&["theme", "shade"]));
    assert_eq!(
        key_of("[settings.harness_skills.nope]"),
        keys(&["harness_skills", "nope"])
    );
    assert_eq!(
        key_of("is not true or false"),
        keys(&["harness_skills", "codex", "a.b"])
    );
}

#[test]
fn a_workspaces_skill_turn_off_list_is_read_and_any_other_shape_is_refused() {
    // #2767: `settings.skills.off`, a list of names, and nothing else under `skills`.
    let ok = r#"{"settings": {"skills": {"off": ["deploy"]}}}"#;
    assert!(
        refusals(ok, "alpha").is_empty(),
        "{:?}",
        refusals(ok, "alpha")
    );

    let said = refusals(
        r#"{"settings": {"skills": {"off": "deploy", "on": ["x"]}}}"#,
        "alpha",
    );
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(said.iter().any(|why| why.starts_with(
        "settings.skills.off in workspaces/alpha/workspace.json is not a list of skill names"
    )));
    assert!(said.iter().any(|why| {
        why.starts_with("settings.skills.on in workspaces/alpha/workspace.json is not read")
    }));
    assert_eq!(
        refusals(r#"{"settings": {"skills": true}}"#, "alpha"),
        [
            "settings.skills in workspaces/alpha/workspace.json is not an object — a workspace's \
          skills are {\"off\": [\"<skill>\", …], \"pinned\": [\"<skill>\", …], \"router\": \
          \"<router>\", \"budget\": {…}}"
        ]
    );
    // Its router is one name (SK-15b), never a list.
    assert!(
        refusals(
            r#"{"settings": {"skills": {"router": "relevance"}}}"#,
            "alpha"
        )
        .is_empty()
    );
    let said = refusals(
        r#"{"settings": {"skills": {"router": ["relevance"]}}}"#,
        "alpha",
    );
    assert!(
        said.iter().any(|why| why.starts_with(
            "settings.skills.router in workspaces/alpha/workspace.json is not a router's name"
        )),
        "{said:?}"
    );
    // SK-15: `settings.skills.pinned`, a list of names, beside it.
    let pinned = r#"{"settings": {"skills": {"off": ["deploy"], "pinned": ["lint"]}}}"#;
    assert!(refusals(pinned, "alpha").is_empty());
    let said = refusals(r#"{"settings": {"skills": {"pinned": "lint"}}}"#, "alpha");
    assert!(
        said.iter().any(|why| why.starts_with(
            "settings.skills.pinned in workspaces/alpha/workspace.json is not a list of skill \
             names, so it pins nothing"
        )),
        "{said:?}"
    );
}

#[test]
fn what_a_workspace_leaves_out_of_its_sends_is_saved_and_read_back() {
    let dir = plane(Some(&old()));
    let saved = set_send_leaves_out(
        dir.path(),
        "alpha",
        &[
            " secrets/ ".to_owned(),
            String::new(),
            "config/local.yml".to_owned(),
            "secrets/".to_owned(),
        ],
    )
    .unwrap();
    assert_eq!(saved, vec!["secrets/", "config/local.yml"]);
    assert_eq!(send_leaves_out(dir.path(), "alpha"), Ok(saved.clone()));
    assert!(on_disk(dir.path()).contains("\"leave_out\""));
    // None left takes the key away.
    assert_eq!(
        set_send_leaves_out(dir.path(), "alpha", &[]).unwrap(),
        Vec::<String>::new()
    );
    assert!(!on_disk(dir.path()).contains("leave_out"));
}

#[test]
fn a_leave_out_entry_that_climbs_out_of_its_clone_is_refused_and_nothing_is_saved() {
    let dir = plane(Some(&old()));
    for entry in [
        "/etc/passwd",
        "../other",
        "a/../../b",
        "a//b",
        "./x",
        "tab\there",
    ] {
        assert!(
            set_send_leaves_out(dir.path(), "alpha", &[entry.to_owned()]).is_err(),
            "{entry}"
        );
    }
    assert!(!on_disk(dir.path()).contains("leave_out"));
    let many: Vec<String> = (0..=MOST_LEFT_OUT).map(|n| format!("f{n}")).collect();
    assert!(set_send_leaves_out(dir.path(), "alpha", &many).is_err());
}

#[test]
fn a_runners_table_the_reader_would_not_read_is_refused() {
    let text = serde_json::json!({
        "name": "alpha",
        "settings": {"runners": {"leave_out": ["../out"], "other": true}},
    })
    .to_string();
    let refused = refusals(&text, "alpha");
    assert_eq!(refused.len(), 2, "{refused:?}");
    assert!(
        refused
            .iter()
            .any(|why| why.contains("settings.runners.other"))
    );
    assert!(
        refused
            .iter()
            .any(|why| why.contains("settings.runners.leave_out"))
    );
}

#[test]
fn a_leave_out_list_with_one_bad_entry_never_reads_as_empty() {
    let text = serde_json::json!({
        "name": "alpha",
        "settings": {"runners": {"leave_out": ["secrets/", "../out"]}},
    })
    .to_string();
    let dir = plane(Some(&text));
    let refused = send_leaves_out(dir.path(), "alpha").expect_err("not read as nothing");
    assert!(refused.contains("settings.runners.leave_out"), "{refused}");
    let many: Vec<String> = (0..=MOST_LEFT_OUT).map(|n| format!("f{n}")).collect();
    let text = serde_json::json!({
        "name": "alpha",
        "settings": {"runners": {"leave_out": many}},
    })
    .to_string();
    let dir = plane(Some(&text));
    assert!(send_leaves_out(dir.path(), "alpha").is_err());
    // Nor does a file that is not JSON.
    let dir = plane(Some("{ not json"));
    assert!(send_leaves_out(dir.path(), "alpha").is_err());
    // And none at all names nothing.
    let dir = plane(None);
    assert_eq!(send_leaves_out(dir.path(), "alpha"), Ok(Vec::new()));
}

/// A manifest charter wrote, whose `settings` are `settings`.
fn with_settings(settings: serde_json::Value) -> String {
    charters(serde_json::json!({
        "name": "alpha",
        "repos": [{"name": "widget"}],
        "settings": settings,
    }))
}

/// R-096 (#9361): the `settings.code` reader ships with `from_forge`: none, `true` and a
/// `settings.code` with no `from_forge` let a pool's runners take history from the forge, and
/// `false` asks for the link.
#[test]
fn settings_code_is_read_with_from_forge() {
    let dir = plane(None);
    assert_eq!(code_from_forge(dir.path(), "alpha"), FromForge::Allowed);
    let dir = plane(Some(&old()));
    assert_eq!(code_from_forge(dir.path(), "alpha"), FromForge::Allowed);
    for (code, asked) in [
        (serde_json::json!({}), FromForge::Allowed),
        (serde_json::json!({"from_forge": true}), FromForge::Allowed),
        (serde_json::json!({"from_forge": false}), FromForge::AsksNot),
        (serde_json::json!({"from_forge": null}), FromForge::Allowed),
    ] {
        let text = with_settings(serde_json::json!({"code": code}));
        let dir = plane(Some(&text));
        assert_eq!(code_from_forge(dir.path(), "alpha"), asked, "{code}");
        assert_eq!(refusals(&text, "alpha"), Vec::<String>::new(), "{code}");
    }
    assert!(FromForge::Allowed.allows());
    assert!(!FromForge::AsksNot.allows());
}

/// R-096 (#9361): a `from_forge` that is not true or false is a standing line, and asks for
/// the link, as does a `settings.code` that is not an object and a manifest that cannot be read:
/// a workspace's ask for less is never lost for want of a reading.
#[test]
fn a_from_forge_that_cannot_be_read_asks_for_the_link_and_is_said() {
    let text = with_settings(serde_json::json!({"code": {"from_forge": "no"}}));
    let dir = plane(Some(&text));
    let FromForge::NotRead(why) = code_from_forge(dir.path(), "alpha") else {
        panic!("read as an answer");
    };
    assert!(
        why.starts_with(
            "settings.code.from_forge in workspaces/alpha/workspace.json is not true or false"
        ),
        "{why}"
    );
    assert_eq!(refusals(&text, "alpha"), vec![why]);
    assert!(!FromForge::NotRead(String::new()).allows());

    let text = with_settings(serde_json::json!({"code": ["from_forge"]}));
    let dir = plane(Some(&text));
    let FromForge::NotRead(why) = code_from_forge(dir.path(), "alpha") else {
        panic!("read as an answer");
    };
    assert!(
        why.starts_with("settings.code in workspaces/alpha/workspace.json is not an object"),
        "{why}"
    );
    assert_eq!(refusals(&text, "alpha"), vec![why]);

    let dir = plane(Some("{ not json"));
    assert!(matches!(
        code_from_forge(dir.path(), "alpha"),
        FromForge::NotRead(_)
    ));

    // JSON that is not an object, and `settings` that is neither an object nor null, hold no
    // reading either: they ask for the link, never read as nothing said.
    for text in [
        "[1]",
        "null",
        "\"alpha\"",
        r#"{"name": "alpha", "settings": 5}"#,
        r#"{"name": "alpha", "settings": ["code"]}"#,
    ] {
        let dir = plane(Some(text));
        assert!(
            matches!(code_from_forge(dir.path(), "alpha"), FromForge::NotRead(_)),
            "{text}"
        );
    }
    let dir = plane(Some(r#"{"name": "alpha", "settings": null}"#));
    assert_eq!(code_from_forge(dir.path(), "alpha"), FromForge::Allowed);
}

/// R-096 (#9361): a key of `settings.code` this build does not know (a `send_ahead` a later
/// purlis wrote) is a standing line for that key alone, and refuses nothing: `from_forge` is
/// still read, and a save of anything else goes through and keeps it.
#[test]
fn a_settings_code_key_this_build_does_not_know_is_a_standing_line_and_refuses_nothing() {
    let text = with_settings(serde_json::json!({
        "code": {"from_forge": false, "send_ahead": false},
    }));
    assert_eq!(
        refusals(&text, "alpha"),
        vec![
            "settings.code.send_ahead in workspaces/alpha/workspace.json is not read — a \
             workspace's code is {\"from_forge\": true or false}"
                .to_owned()
        ]
    );
    let dir = plane(Some(&text));
    assert_eq!(code_from_forge(dir.path(), "alpha"), FromForge::AsksNot);
    save(dir.path(), "alpha", Some(&text), &[off()]).unwrap();
    let after: serde_json::Value = serde_json::from_str(&on_disk(dir.path())).unwrap();
    assert_eq!(
        after["settings"]["code"],
        serde_json::json!({"from_forge": false, "send_ahead": false})
    );
}

/// R-096 (#9361): `from_forge` is saved by the Workspace level's own save, the path its switch
/// takes (G3b), and read back; taking it out leaves the manifest as it was.
#[test]
fn from_forge_is_saved_and_read_back() {
    let dir = plane(Some(&old()));
    save(
        dir.path(),
        "alpha",
        Some(&old()),
        &[at(&["code", "from_forge"], Some(Value::Bool(false)))],
    )
    .unwrap();
    assert_eq!(code_from_forge(dir.path(), "alpha"), FromForge::AsksNot);
    let now = on_disk(dir.path());
    save(
        dir.path(),
        "alpha",
        Some(&now),
        &[at(&["code", "from_forge"], None)],
    )
    .unwrap();
    assert_eq!(code_from_forge(dir.path(), "alpha"), FromForge::Allowed);
    assert_eq!(on_disk(dir.path()), old());
}

/// R-096 (#9361, D10 of r2 D): an older build's own write keeps a `settings.code` it does not
/// read: a purlis before the reader holds the whole table as a standing line, and its save of
/// another setting writes the table back as it was.
#[test]
fn an_older_builds_own_write_keeps_a_settings_code_it_does_not_read() {
    let code = serde_json::json!({"from_forge": false, "send_ahead": false, "later": {"x": 1}});
    let text = with_settings(serde_json::json!({"code": code}));
    let dir = plane(Some(&text));
    save(dir.path(), "alpha", Some(&text), &[off()]).unwrap();
    let after: serde_json::Value = serde_json::from_str(&on_disk(dir.path())).unwrap();
    assert_eq!(after["settings"]["code"], code);
    assert_eq!(after["settings"]["extensions"]["stats"]["enabled"], false);
}

/// R-117 (#9364): the workspace's switch writes `from_forge: false` and takes it out again, so
/// it only ever asks for less.
#[test]
fn the_forge_switch_writes_only_the_ask_for_less() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("charter.toml"), "").unwrap();
    std::fs::create_dir_all(dir.path().join("workspaces/alpha")).unwrap();
    assert!(!set_code_from_forge(dir.path(), "alpha", false).unwrap());
    assert_eq!(code_from_forge(dir.path(), "alpha"), FromForge::AsksNot);
    assert!(set_code_from_forge(dir.path(), "alpha", true).unwrap());
    let written =
        std::fs::read_to_string(dir.path().join("workspaces/alpha/workspace.json")).unwrap();
    assert!(!written.contains("from_forge"), "{written}");
}
