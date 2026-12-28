// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The 1Password provider against a fake `op`: the argv it is given, the template it is fed on
//! stdin, and what each of its answers means to charter.
//!
//! The fake is a shell script first on a `PATH` this test builds, so the real `op` — and the
//! operator's 1Password — is never reached. Each subcommand answers from files in the fake's
//! directory (`<k>.out`, `<k>.err`, `<k>.code`, for `k` in `read`, `get`, `list`,
//! `listtagged`, `create`, `edit`), and every call is logged to `calls`.

use super::*;
use crate::secrets::{Ctx, Env, Kind};

const FAKE_OP: &str = r#"#!/bin/sh
d="$FAKE_OP_DIR"
printf '%s\n' "$*" >> "$d/calls"
printf '%s\n' "${OP_SERVICE_ACCOUNT_TOKEN-unset}" >> "$d/identity"
case "$1 $2" in
  "read "*) k=read ;;
  "item get") k=get ;;
  "item list") case "$*" in *--tags*) k=listtagged ;; *) k=list ;; esac ;;
  "item create") k=create ;;
  "item edit") k=edit ;;
  *) k=other ;;
esac
case $k in
  create|edit) cat > "$d/$k.stdin"; if [ -f "$d/vanish" ]; then rm -f "$d/bin/op"; fi ;;
esac
if [ -f "$d/$k.out" ]; then cat "$d/$k.out"; fi
if [ -f "$d/$k.err" ]; then cat "$d/$k.err" >&2; fi
exit "$(cat "$d/$k.code" 2>/dev/null || echo 0)"
"#;

/// A plane and a fake `op` in one temp directory: the plane in `plane/`, the `op` in `bin/`
/// beside it, since no provider's program is run from inside a project.
struct Fake {
    dir: tempfile::TempDir,
    ctx: Ctx,
}

impl Fake {
    fn new(extra_env: &[(&str, &str)]) -> Self {
        crate::secrets::program::stand_ins_live_in_temp_folders();
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("bin");
        std::fs::create_dir(&bin).unwrap();
        std::fs::create_dir(dir.path().join("plane")).unwrap();
        // Written by `stand_in`, never here: a descriptor this process held on the script would
        // be copied by any other test's fork, and Linux then refuses to run it (`ETXTBSY`).
        stand_in::program(&bin, "op", FAKE_OP);
        let path = format!("{}:/usr/bin:/bin", bin.display());
        let d = dir.path().to_string_lossy().into_owned();
        let mut vars = vec![("PATH", path.as_str()), ("FAKE_OP_DIR", d.as_str())];
        vars.extend_from_slice(extra_env);
        let ctx = Ctx::new(&dir.path().join("plane"), Env::of(&vars));
        Self { dir, ctx }
    }

    /// What `op <k>` prints on stdout from now on.
    fn answers(&self, k: &str, out: &str) -> &Self {
        std::fs::write(self.dir.path().join(format!("{k}.out")), out).unwrap();
        self
    }

    /// How `op <k>` exits from now on, and what it says on stderr.
    fn fails(&self, k: &str, code: i32, err: &str) -> &Self {
        std::fs::write(self.dir.path().join(format!("{k}.code")), code.to_string()).unwrap();
        std::fs::write(self.dir.path().join(format!("{k}.err")), err).unwrap();
        self
    }

    fn calls(&self) -> Vec<String> {
        std::fs::read_to_string(self.dir.path().join("calls"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    /// The JSON template `op item <k>` was handed on stdin.
    fn template(&self, k: &str) -> Value {
        let text = std::fs::read_to_string(self.dir.path().join(format!("{k}.stdin")))
            .unwrap_or_else(|_| panic!("op item {k} was run"));
        serde_json::from_str(&text).unwrap()
    }
}

fn vault(config: Value) -> Vault {
    Vault {
        name: "team".into(),
        provider: "1password".into(),
        persona: None,
        config: config.as_object().unwrap().clone(),
    }
}

fn eng() -> Vault {
    vault(serde_json::json!({"op-vault": "Eng"}))
}

/// An item with two secrets, a field that holds none, one known only by its id, and one with
/// an empty id.
const ITEM: &str = r#"{"id": "item1", "title": "charter-team", "fields": [
    {"id": "a1", "type": "CONCEALED", "label": "B", "value": "bee"},
    {"id": "a2", "type": "CONCEALED", "label": "A", "value": "ay"},
    {"id": "notes", "type": "STRING", "label": "notesPlain"},
    {"id": "idonly", "type": "CONCEALED", "label": "", "value": "z"},
    {"id": "nulllabel", "type": "CONCEALED", "label": null, "value": "w"},
    {"id": "", "type": "CONCEALED", "label": "C", "value": "sea"}
]}"#;

/// `(label, id, value)` of every field of a template, in its order.
fn fields(template: &Value) -> Vec<(String, String, String)> {
    template["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            (
                f["label"].as_str().unwrap().to_owned(),
                f["id"].as_str().unwrap().to_owned(),
                f["value"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

#[test]
fn a_value_is_read_with_op_read_of_that_one_field_under_the_vaults_identity() {
    let fake = Fake::new(&[
        ("OP_TEAM", "team-token"),
        ("OP_SERVICE_ACCOUNT_TOKEN", "ambient"),
    ]);
    fake.answers("read", "s3cret\n\n");
    let v = vault(serde_json::json!({
        "op-vault": "Eng",
        "env": {"OP_SERVICE_ACCOUNT_TOKEN": "OP_TEAM"}
    }));
    // One trailing newline is `op`'s; the rest is the value's.
    assert_eq!(get(&fake.ctx, &v, "KEY").unwrap().as_str(), "s3cret\n");
    assert_eq!(
        fake.calls(),
        ["read --no-newline op://Eng/charter-team/KEY"]
    );
    assert_eq!(
        std::fs::read_to_string(fake.dir.path().join("identity")).unwrap(),
        "team-token\n"
    );
}

#[test]
fn a_read_op_refuses_is_a_missing_secret_named_by_field_item_and_vault() {
    let fake = Fake::new(&[]);
    fake.fails(
        "read",
        1,
        "[ERROR] could not read secret 'op://Eng/charter-team/KEY'",
    );
    let e = get(&fake.ctx, &eng(), "KEY").unwrap_err();
    assert_eq!(e.kind, Kind::NotFound);
    assert_eq!(
        e.message,
        "no secret 'KEY' in vault 'team' (field 'KEY' of 1Password item 'charter-team' in 'Eng')"
    );
}

#[test]
fn the_item_and_account_come_from_the_registry_stripped_and_an_empty_one_is_unset() {
    let fake = Fake::new(&[]);
    fake.answers("read", "v");
    let pinned = vault(serde_json::json!({
        "op-vault": " Eng ", "op-item": " Custom ", "account": " me.1password.com "
    }));
    get(&fake.ctx, &pinned, "K").unwrap();
    // An empty `op-item` falls back to the legacy spelling; a blank account pins nothing.
    let legacy = vault(serde_json::json!({
        "op-vault": "Eng", "op-item": "", "op_item": "Old", "account": "  "
    }));
    get(&fake.ctx, &legacy, "K").unwrap();
    assert_eq!(
        fake.calls(),
        [
            "read --no-newline op://Eng/Custom/K --account me.1password.com",
            "read --no-newline op://Eng/Old/K",
        ]
    );
}

#[test]
fn a_configured_value_op_would_read_as_a_flag_is_refused_before_op_runs() {
    let fake = Fake::new(&[]);
    for (field, config) in [
        ("op-vault", serde_json::json!({"op-vault": "-Eng"})),
        (
            "op-item",
            serde_json::json!({"op-vault": "Eng", "op-item": "--x"}),
        ),
        (
            "account",
            serde_json::json!({"op-vault": "Eng", "account": "--evil"}),
        ),
    ] {
        let e = get(&fake.ctx, &vault(config), "K").unwrap_err();
        assert!(
            e.message
                .starts_with(&format!("vault 'team' has an {field} that starts with '-'")),
            "{}",
            e.message
        );
    }
    let e = get(&fake.ctx, &vault(serde_json::json!({})), "K").unwrap_err();
    assert!(
        e.message.contains("has no 'op-vault' configured"),
        "{}",
        e.message
    );
    assert_eq!(fake.calls(), Vec::<String>::new(), "op never ran");
}

#[test]
fn the_keys_are_the_items_labelled_fields_that_hold_a_value_falling_back_to_the_id() {
    let fake = Fake::new(&[]);
    fake.answers("get", ITEM);
    assert_eq!(
        keys(&fake.ctx, &eng()).unwrap(),
        ["A", "B", "C", "idonly", "nulllabel"]
    );
    assert_eq!(
        fake.calls(),
        ["item get charter-team --vault Eng --format json"]
    );
}

#[test]
fn two_fields_with_one_label_is_an_error_never_a_silent_winner() {
    let fake = Fake::new(&[]);
    fake.answers(
        "get",
        r#"{"fields": [{"label": "A", "value": "1"}, {"label": "A", "value": "2"}]}"#,
    );
    let e = keys(&fake.ctx, &eng()).unwrap_err();
    assert!(
        e.message
            .starts_with("1Password item 'charter-team' has more than one field labelled 'A'"),
        "{}",
        e.message
    );
}

#[test]
fn an_item_op_cannot_get_is_absent_only_when_the_vaults_listing_lacks_it() {
    let fake = Fake::new(&[]);
    fake.fails("get", 1, "isn't an item");
    fake.answers("list", r#"[{"title": "something-else"}]"#);
    assert_eq!(keys(&fake.ctx, &eng()).unwrap(), Vec::<String>::new());
    assert_eq!(
        fake.calls().last().unwrap(),
        "item list --vault Eng --format json"
    );

    fake.answers("list", r#"[{"title": "charter-team"}]"#);
    let e = keys(&fake.ctx, &eng()).unwrap_err();
    assert!(
        e.message
            .starts_with("reading vault 'team' failed (op exit 1). purlis did not recognise"),
        "{}",
        e.message
    );
    assert!(
        !e.message.contains("isn't an item"),
        "op's own words are withheld"
    );
}

#[test]
fn a_failure_charter_recognises_is_explained_and_op_s_words_are_never_repeated() {
    let fake = Fake::new(&[]);
    fake.fails("get", 1, "");
    fake.fails(
        "list",
        1,
        "[ERROR] You do not have permission to list items in s3cret-echo",
    );
    let e = keys(&fake.ctx, &eng()).unwrap_err();
    assert!(
        e.message.starts_with(
            "listing vault 'team' failed (op exit 1). 1Password refused this as unauthorised: \
             the identity this vault reads as may not read it."
        ),
        "{}",
        e.message
    );
    assert!(!e.message.contains("s3cret-echo"));
}

#[test]
fn an_item_that_is_not_a_json_object_is_refused() {
    let fake = Fake::new(&[]);
    fake.answers("get", "[]");
    let e = keys(&fake.ctx, &eng()).unwrap_err();
    assert!(
        e.message.contains("did not return a JSON object"),
        "{}",
        e.message
    );
}

#[test]
fn setting_one_field_rewrites_the_item_with_its_siblings_and_their_ids_then_reads_it_back() {
    let fake = Fake::new(&[]);
    fake.answers("get", ITEM).answers("read", "new-ay");
    set(&fake.ctx, &eng(), "A", "new-ay").unwrap();
    assert_eq!(
        fake.calls(),
        [
            "item get charter-team --vault Eng --format json --reveal",
            "item edit charter-team --vault Eng",
            "read --no-newline op://Eng/charter-team/A",
        ]
    );
    let t = fake.template("edit");
    assert_eq!(t["title"], "charter-team");
    // Tagged with the purlis tag on every write (#1261); the item keeps its title.
    assert_eq!(t["tags"], serde_json::json!(["purlis", "purlis:team"]));
    // The item as `op` gave it, in its order, with the one value changed.
    let mut asked: Value = serde_json::from_str(ITEM).unwrap();
    asked["fields"][1]["value"] = "new-ay".into();
    assert_eq!(t["fields"], asked["fields"]);
}

/// An item a person made by hand in the 1Password app: not a Password item, with a section, an
/// empty built-in field and a tag of theirs.
const BY_HAND: &str = r#"{"id": "item9", "title": "charter-team", "version": 7,
  "vault": {"id": "v1", "name": "Eng"}, "category": "API_CREDENTIAL",
  "tags": ["infra", "charter", "charter:team"],
  "sections": [{"id": "s1", "label": "Alerts"}],
  "fields": [
    {"id": "notesPlain", "type": "STRING", "purpose": "NOTES", "label": "notesPlain"},
    {"id": "username", "type": "STRING", "label": "username", "value": "bot"},
    {"id": "credential", "type": "CONCEALED", "label": "credential", "value": "cr3d"},
    {"id": "f1", "section": {"id": "s1", "label": "Alerts"}, "type": "URL",
     "label": "HOOK", "value": "https://hook.example"}
]}"#;

#[test]
fn a_new_field_of_an_item_made_by_hand_leaves_everything_else_as_op_gave_it() {
    let fake = Fake::new(&[]);
    fake.answers("get", BY_HAND)
        .answers("read", "https://n.example/t0pic");
    set(&fake.ctx, &eng(), "ALERT_URL", "https://n.example/t0pic").unwrap();
    let mut asked: Value = serde_json::from_str(BY_HAND).unwrap();
    // The person's own tag stays; the tags of before the rename give way to purlis's.
    asked["tags"] = serde_json::json!(["infra", "purlis", "purlis:team"]);
    asked["fields"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({
            "id": "ALERT_URL", "label": "ALERT_URL", "type": "CONCEALED",
            "value": "https://n.example/t0pic"
        }));
    assert_eq!(fake.template("edit"), asked);
    assert!(
        fake.calls().iter().all(|c| !c.contains("t0pic")),
        "no value in an argument: {:?}",
        fake.calls()
    );
}

#[test]
fn a_new_field_never_takes_the_id_of_another() {
    let fake = Fake::new(&[]);
    fake.answers("get", ITEM).answers("read", "v");
    // `a1` is the id of the field labelled `B`, and an id is one field's alone.
    set(&fake.ctx, &eng(), "a1", "v").unwrap();
    let t = fake.template("edit");
    assert_eq!(
        t["fields"].as_array().unwrap().last().unwrap(),
        &serde_json::json!({"label": "a1", "type": "CONCEALED", "value": "v"})
    );
}

#[test]
fn an_empty_concealed_field_of_that_name_is_filled_in_its_place() {
    let item = r#"{"title": "charter-team", "category": "PASSWORD", "fields": [
        {"id": "password", "type": "CONCEALED", "purpose": "PASSWORD", "label": "password"},
        {"id": "K", "type": "CONCEALED", "label": "K", "value": "kay"}
    ]}"#;
    let fake = Fake::new(&[]);
    fake.answers("get", item).answers("read", "n3w-pass");
    set(&fake.ctx, &eng(), "password", "n3w-pass").unwrap();
    let mut asked: Value = serde_json::from_str(item).unwrap();
    asked["fields"][0]["value"] = "n3w-pass".into();
    assert_eq!(fake.template("edit")["fields"], asked["fields"]);
}

#[test]
fn a_secret_is_never_written_into_a_field_1password_shows_in_plain_text() {
    // A built-in text field, a URL a person added, and an empty note.
    for (key, kind) in [
        ("username", "STRING"),
        ("HOOK", "URL"),
        ("notesPlain", "STRING"),
    ] {
        let fake = Fake::new(&[]);
        fake.answers("get", BY_HAND).answers("read", "n3w-s3cret");
        let e = set(&fake.ctx, &eng(), key, "n3w-s3cret").unwrap_err();
        assert!(
            e.message.starts_with(&format!(
                "field '{key}' of 1Password item 'charter-team' is not a concealed one (its type \
                 is {kind})"
            )),
            "{}",
            e.message
        );
        assert!(e.message.contains("Nothing was changed"), "{}", e.message);
        assert!(!e.message.contains("n3w-s3cret"), "{}", e.message);
        assert_eq!(
            fake.calls(),
            ["item get charter-team --vault Eng --format json --reveal"],
            "nothing was written"
        );
    }
}

#[test]
fn deleting_a_built_in_field_empties_it_since_op_removes_none() {
    let item = r#"{"title": "charter-team", "category": "PASSWORD", "fields": [
        {"id": "password", "type": "CONCEALED", "purpose": "PASSWORD", "label": "password",
         "value": "pw"},
        {"id": "K", "type": "CONCEALED", "label": "K", "value": "kay"}
    ]}"#;
    let fake = Fake::new(&[]);
    fake.answers("get", item);
    delete(&fake.ctx, &eng(), "password").unwrap();
    let mut asked: Value = serde_json::from_str(item).unwrap();
    asked["fields"][0]["value"] = "".into();
    assert_eq!(fake.template("edit")["fields"], asked["fields"]);
}

/// Each line of `e` that says what `op` said, without its lead.
fn op_said(e: &VaultError) -> Vec<String> {
    e.message
        .lines()
        .filter_map(|line| line.trim_start().strip_prefix("op said: "))
        .map(str::to_owned)
        .collect()
}

#[test]
fn a_write_op_refuses_shows_what_op_said_on_stderr_alone() {
    let fake = Fake::new(&[]);
    fake.answers("get", ITEM)
        .answers("edit", "the item on stdout: st0ut")
        .fails(
            "edit",
            1,
            "[ERROR] 2026/12/27 20:01:02 a reason nobody listed\n",
        );
    let e = set(&fake.ctx, &eng(), "A", "new-ay").unwrap_err();
    assert_eq!(
        op_said(&e),
        ["[ERROR] 2026/12/27 20:01:02 a reason nobody listed"]
    );
    assert!(e.message.contains("did not recognise"), "{}", e.message);
    assert!(!e.message.contains("st0ut"), "{}", e.message);
    assert_eq!(e.cause, None);
}

#[test]
fn no_value_of_the_item_is_in_what_op_is_shown_to_have_said() {
    let item = r#"{"title": "charter-team", "category": "PASSWORD", "fields": [
        {"id": "k", "type": "CONCEALED", "label": "KEYFILE",
         "value": "-----BEGIN-----\nMIIabcdefgh\nq7\n-----END-----"},
        {"id": "s", "type": "CONCEALED", "label": "SIBLING", "value": "sib\"ling<&>value"},
        {"id": "p", "type": "CONCEALED", "label": "PIN", "value": "42"},
        {"id": "h", "type": "CONCEALED", "label": "OLD", "value": "current-one",
         "password_details": {"history": ["previous-one"]}}
    ]}"#;
    for (said, hidden) in [
        ("bad value https://n.example/fr3sh-topic here", "fr3sh"),
        // Cut short by `op`, and still not shown.
        ("bad value https://n.example/fr3sh… here", "fr3sh"),
        // As JSON writes it, and as Go's JSON writes it.
        (r#"near "sib\"ling<&>value" here"#, "ling"),
        (r#"near "sib\"ling\u003c\u0026\u003evalue" here"#, "ling"),
        ("line MIIabcdefgh of it, then q7 here", "MII"),
        ("line MIIabcdefgh of it, then q7 here", "q7"),
        ("pin=42 here", "42"),
        ("was previous-one here", "previous-one"),
    ] {
        let fake = Fake::new(&[]);
        fake.answers("get", item).fails("edit", 1, said);
        let e = set(&fake.ctx, &eng(), "NEW", "https://n.example/fr3sh-topic").unwrap_err();
        let shown = op_said(&e).join("\n");
        assert!(!shown.contains(hidden), "{hidden} in {shown}");
        assert!(shown.contains("***"), "{shown}");
        assert!(shown.ends_with("here"), "the rest is said: {shown}");
    }
}

#[test]
fn nothing_a_person_wrote_anywhere_in_the_item_is_in_what_op_is_shown_to_have_said() {
    let item = r#"{"id": "item9", "title": "payroll-bot", "version": 7, "category": "LOGIN",
      "tags": ["t4gged-thing"], "additional_information": "add3d-info",
      "urls": [{"label": "website", "primary": true, "href": "https://user:pw@host"}],
      "sections": [{"id": "s1", "label": "Prod alerts"}],
      "files": [{"id": "file1", "name": "id_rsa_prod.pem", "size": 7}],
      "fields": [
        {"id": "notesPlain", "type": "STRING", "purpose": "NOTES", "label": "notesPlain",
         "value": "call Dana\nmirror: https://bob:sw0rd@mirror\nask ops@corp"},
        {"id": "f1", "section": {"id": "s1", "label": "Prod alerts"}, "type": "CONCEALED",
         "label": "Hand label", "value": "cr3d"}
    ]}"#;
    for (said, hidden) in [
        ("bad url https://user:pw@host here", "pw"),
        // The password alone, as a parser may quote it, and one inside a note.
        ("bad password pw here", "pw"),
        ("bad password sw0rd here", "sw0rd"),
        ("bad user bob here", "bob"),
        ("item payroll-bot here", "payroll"),
        ("section Prod alerts here", "alerts"),
        ("file id_rsa_prod.pem here", "rsa"),
        ("note call Dana here", "Dana"),
        ("field Hand label here", "label"),
        ("tag t4gged-thing here", "t4gged"),
        ("info add3d-info here", "add3d"),
    ] {
        let fake = Fake::new(&[]);
        fake.answers("get", item).fails("edit", 1, said);
        let e = set(&fake.ctx, &eng(), "NEW", "fr3sh-topic").unwrap_err();
        let shown = op_said(&e).join("\n");
        assert!(!shown.contains(hidden), "{hidden} in {shown}");
        assert!(shown.contains("***"), "{shown}");
        assert!(shown.ends_with("here"), "the rest is said: {shown}");
    }
}

#[test]
fn what_op_itself_names_in_an_item_is_still_said() {
    let item = r#"{"id": "item9", "title": "charter-team", "version": 7, "category": "PASSWORD",
      "files": [{"id": "file1", "name": "a.pem", "size": 12}],
      "fields": [
        {"id": "password", "type": "CONCEALED", "purpose": "PASSWORD", "label": "password",
         "value": "cr3d"}
    ]}"#;
    let said = "[ERROR] 12:07 field password of a PASSWORD item, type CONCEALED";
    let fake = Fake::new(&[]);
    fake.answers("get", item).fails("edit", 1, said);
    let e = set(&fake.ctx, &eng(), "NEW", "fr3sh-topic").unwrap_err();
    assert_eq!(op_said(&e), [said]);
}

#[test]
fn a_value_the_write_replaces_or_removes_is_not_in_what_op_is_shown_to_have_said() {
    let item = r#"{"title": "charter-team", "category": "PASSWORD", "fields": [
        {"id": "k", "type": "CONCEALED", "label": "KEY", "value": "0ld-s3cret"}
    ]}"#;
    let refused = || {
        let fake = Fake::new(&[]);
        fake.answers("get", item)
            .fails("edit", 1, "was 0ld-s3cret here");
        fake
    };
    let fake = refused();
    let replaced = set(&fake.ctx, &eng(), "KEY", "fr3sh-topic").unwrap_err();
    assert_eq!(op_said(&replaced), ["was *** here"]);
    let fake = refused();
    let removed = delete(&fake.ctx, &eng(), "KEY").unwrap_err();
    assert_eq!(op_said(&removed), ["was *** here"]);
}

#[test]
fn what_op_said_is_cut_to_a_few_short_lines() {
    let fake = Fake::new(&[]);
    let said = format!("{}\n\n{}", "x".repeat(5000), "another line\n".repeat(200));
    fake.answers("get", ITEM).fails("edit", 1, &said);
    let e = set(&fake.ctx, &eng(), "A", "new-ay").unwrap_err();
    let shown = op_said(&e);
    assert_eq!(shown.len(), 4, "{shown:?}");
    assert!(
        shown.iter().all(|line| line.chars().count() <= 202),
        "{shown:?}"
    );
}

#[test]
fn a_write_op_refuses_saying_nothing_says_so() {
    let fake = Fake::new(&[]);
    fake.answers("get", ITEM).fails("edit", 1, " \n");
    let e = set(&fake.ctx, &eng(), "A", "new-ay").unwrap_err();
    assert!(e.message.contains("`op` gave no reason"), "{}", e.message);
}

/// The words are `op` 2.34.0's own, read out of its program, but for the last, which people
/// report of an `op item edit` whose service account may only read.
#[test]
fn each_way_op_refuses_an_edit_has_its_sentence_and_its_cause() {
    use crate::secrets::Cause;
    for (stderr, cause, says) in [
        (
            "[ERROR] you do not have the right permissions to perform this action: not \
             sufficient permissions for the item update operation",
            Some(Cause::SignIn),
            "no WRITE access",
        ),
        (
            "[ERROR] you don't have the right permissions to access this resource",
            Some(Cause::SignIn),
            "no WRITE access",
        ),
        (
            "[ERROR] You are not currently signed in. Please run `op signin --help` for \
             instructions",
            Some(Cause::SignIn),
            "is not signed in",
        ),
        (
            "[ERROR] session expired",
            Some(Cause::SignIn),
            "is not signed in",
        ),
        (
            "[ERROR] a conflict occurred on the server. this usually happens due to a race \
             condition in requests",
            Some(Cause::TryAgain),
            "changed the item",
        ),
        (
            "[ERROR] conflict could not be resolved, please try again",
            Some(Cause::TryAgain),
            "changed the item",
        ),
        (
            "[ERROR] can't update the item's category",
            None,
            "another category",
        ),
        ("[ERROR] item is too big", None, "too big"),
        (
            "[ERROR] invalid JSON in piped input",
            None,
            "did not read the item",
        ),
        (
            "unable to process line 1: Couldn't update the item.",
            None,
            "without saying why",
        ),
    ] {
        let fake = Fake::new(&[]);
        fake.answers("get", ITEM).fails("edit", 1, stderr);
        let e = set(&fake.ctx, &eng(), "A", "new-ay").unwrap_err();
        assert_eq!(e.cause, cause, "{stderr}: {}", e.message);
        assert!(e.message.contains(says), "{stderr}: {}", e.message);
        assert!(!e.message.contains("did not recognise"), "{}", e.message);
    }
}

/// The report this file's write path was mended for: a chat's Secret ask timed out, the person
/// pressed Fill, and `op` refused the write.
#[test]
fn a_fill_op_refuses_leaves_its_ask_open_and_the_same_ask_takes_the_next_fill() {
    use crate::harness::asks::{Admitted, Answerer};
    use crate::secrets::ask::{Answer, Asks, Need};
    let fake = Fake::new(&[]);
    let root = fake.dir.path().join("plane");
    std::fs::write(
        root.join("vaults.json"),
        serde_json::json!({"vaults": {"team": {
            "provider": "1password", "config": {"op-vault": "Eng"}, "persona": "devops"
        }}})
        .to_string(),
    )
    .unwrap();
    fake.answers("get", ITEM)
        .fails("edit", 1, "[ERROR] a reason nobody listed: fr3sh-topic");
    let asks = Asks::new(&root);
    let need = Need {
        chat: Some(7),
        persona: "devops".into(),
        vault: "team".into(),
        key: "ALERT_URL".into(),
        tool: None,
        purpose: None,
        declared: None,
        names_no_vault: false,
        reason: None,
        no_allow: None,
    };
    asks.hold(need, std::time::Duration::ZERO, &mut |_| {});
    let id = asks.open()[0].id;
    let window = || Answerer::admitted(Admitted::LocalUi).unwrap();
    let fill = || Answer::Fill("fr3sh-topic".to_owned().into());

    let refused = asks.answer(&fake.ctx, id, fill(), window()).unwrap_err();
    assert!(
        refused.contains("op said: [ERROR] a reason nobody listed: ***"),
        "{refused}"
    );
    assert!(!refused.contains("fr3sh"), "{refused}");
    assert_eq!(asks.open().len(), 1, "still open");
    assert_eq!(asks.open()[0].id, id, "the same ask");

    fake.fails("edit", 0, "").answers("read", "fr3sh-topic");
    let answered = asks.answer(&fake.ctx, id, fill(), window()).unwrap();
    assert!(answered.filled);
    assert_eq!(answered.nudge, [7], "the chat that stopped waiting is told");
    assert!(asks.open().is_empty());
}

#[test]
fn setting_a_field_of_an_item_that_is_not_there_creates_it() {
    let fake = Fake::new(&[]);
    fake.fails("get", 1, "")
        .answers("list", "[]")
        .answers("read", "v");
    set(&fake.ctx, &eng(), "NEW", "v").unwrap();
    assert!(
        fake.calls()
            .contains(&"item create - --vault Eng".to_string()),
        "{:?}",
        fake.calls()
    );
    assert_eq!(
        fields(&fake.template("create")),
        [("NEW".into(), "NEW".into(), "v".into())]
    );
    let t = fake.template("create");
    assert_eq!(t["tags"], serde_json::json!(["purlis", "purlis:team"]));
    assert_eq!(t["title"], "charter-team");
}

#[test]
fn a_read_back_that_differs_from_what_was_written_is_an_error() {
    let fake = Fake::new(&[]);
    fake.answers("get", ITEM).answers("read", "someone-elses");
    let e = set(&fake.ctx, &eng(), "A", "new-ay").unwrap_err();
    assert!(
        e.message
            .contains("reading it back did not return what was written"),
        "{}",
        e.message
    );
}

#[test]
fn a_read_back_that_fails_says_whether_op_read_merely_exited_non_zero() {
    let fake = Fake::new(&[]);
    fake.answers("get", ITEM).fails("read", 1, "");
    let e = set(&fake.ctx, &eng(), "A", "x").unwrap_err();
    assert!(
        e.message.contains("could not read it back"),
        "{}",
        e.message
    );
    assert!(
        e.message.contains("`op read` exited non-zero"),
        "{}",
        e.message
    );

    // `op` gone from PATH between the write and the read: that failure is named as it is.
    let fake = Fake::new(&[]);
    fake.answers("get", ITEM);
    std::fs::write(fake.dir.path().join("vanish"), "").unwrap();
    let e = set(&fake.ctx, &eng(), "A", "x").unwrap_err();
    assert!(
        e.message.contains("could not read it back"),
        "{}",
        e.message
    );
    assert!(
        e.message
            .contains("could not find the 1Password CLI ('op')"),
        "{}",
        e.message
    );
    assert!(!e.message.contains("exited non-zero"), "{}", e.message);
}

#[test]
fn a_write_op_refuses_is_an_error_with_its_recognised_cause() {
    let fake = Fake::new(&[]);
    fake.answers("get", ITEM)
        .answers("read", "x")
        .fails("edit", 1, "[ERROR] rate-limited");
    let e = set(&fake.ctx, &eng(), "A", "x").unwrap_err();
    assert!(
        e.message.starts_with(
            "updating 1Password item 'charter-team' failed (op exit 1). 1Password rate-limited"
        ),
        "{}",
        e.message
    );
    assert!(
        !fake.calls().iter().any(|c| c.starts_with("read")),
        "no read-back"
    );
}

#[test]
fn deleting_a_field_rewrites_the_item_without_it_and_a_missing_one_is_not_found() {
    let fake = Fake::new(&[]);
    fake.answers("get", ITEM);
    delete(&fake.ctx, &eng(), "A").unwrap();
    // The rest of the item goes back as `op` gave it.
    let mut asked: Value = serde_json::from_str(ITEM).unwrap();
    asked["fields"].as_array_mut().unwrap().remove(1);
    assert_eq!(fake.template("edit")["fields"], asked["fields"]);

    let fake = Fake::new(&[]);
    fake.answers("get", ITEM);
    let e = delete(&fake.ctx, &eng(), "Z").unwrap_err();
    assert_eq!(e.kind, Kind::NotFound);
    assert_eq!(e.message, "no secret 'Z' in vault 'team'");
    assert!(
        !fake.calls().iter().any(|c| c.contains("edit")),
        "nothing written"
    );
}

#[test]
fn a_delete_op_refuses_is_an_error() {
    let fake = Fake::new(&[]);
    fake.answers("get", ITEM).fails("edit", 1, "");
    let e = delete(&fake.ctx, &eng(), "A").unwrap_err();
    assert!(
        e.message
            .starts_with("updating 1Password item 'charter-team' failed (op exit 1)."),
        "{}",
        e.message
    );
}

#[test]
fn health_counts_the_secrets_and_never_reads_one() {
    let fake = Fake::new(&[]);
    fake.answers("get", ITEM);
    assert_eq!(
        health(&fake.ctx, &eng()),
        (true, "5 secrets in 1Password item 'charter-team'".into())
    );
    assert!(!fake.calls().iter().any(|c| c.starts_with("read")));
}

#[test]
fn health_without_op_anywhere_says_it_is_not_found() {
    let empty = tempfile::tempdir().unwrap();
    let ctx = Ctx::new(
        empty.path(),
        Env::of(&[("PATH", &empty.path().to_string_lossy())]),
    );
    assert_eq!(health(&ctx, &eng()), (false, "op CLI not found".into()));
}

#[test]
fn health_of_an_empty_vault_tells_old_one_item_per_key_items_apart() {
    let fake = Fake::new(&[]);
    fake.fails("get", 1, "").answers("list", "[]");
    fake.answers("listtagged", "[]");
    assert_eq!(
        health(&fake.ctx, &eng()),
        (true, "no secrets yet in item 'charter-team'".into())
    );
    assert!(
        fake.calls()
            .contains(&"item list --vault Eng --tags charter:team --format json".to_string()),
        "{:?}",
        fake.calls()
    );

    fake.answers(
        "listtagged",
        r#"[{"title": "charter-team-A"}, {"title": "charter-team-B"}, {"title": "other"}]"#,
    );
    let (ok, said) = health(&fake.ctx, &eng());
    assert!(!ok);
    assert!(
        said.starts_with("2 items from the old one-item-per-key layout"),
        "{said}"
    );
}

#[test]
fn health_of_an_unreadable_vault_is_the_first_sentence_of_why() {
    let fake = Fake::new(&[]);
    fake.fails("get", 1, "").fails("list", 1, "rate-limited");
    assert_eq!(
        health(&fake.ctx, &eng()),
        (false, "listing vault 'team' failed (op exit 1)".into())
    );
}

#[test]
fn a_recognised_failure_carries_its_cause_and_an_unrecognised_one_none() {
    // #1528: the window decides what to say beside a failure by this, never by its sentence.
    use crate::secrets::Cause;
    for (stderr, cause) in [
        ("[ERROR] 429: rate-limited", Some(Cause::TryAgain)),
        (
            "[ERROR] dial tcp: lookup my.1password.com: no such host",
            Some(Cause::TryAgain),
        ),
        ("[ERROR] network is unreachable", Some(Cause::TryAgain)),
        ("[ERROR] i/o timeout", Some(Cause::TryAgain)),
        (
            "[ERROR] You do not have permission to do this",
            Some(Cause::SignIn),
        ),
        ("[ERROR] no accounts configured", Some(Cause::SignIn)),
        ("[ERROR] please provide the item category", None),
        ("[ERROR] something else", None),
    ] {
        let fake = Fake::new(&[]);
        fake.fails("get", 1, "").fails("list", 1, stderr);
        let e = keys(&fake.ctx, &eng()).unwrap_err();
        assert_eq!(e.cause, cause, "{stderr}: {}", e.message);
    }
}

#[test]
fn a_failure_the_provider_did_not_diagnose_has_no_cause_whatever_its_names_say() {
    use crate::secrets::Cause;
    // The identity variable's name is the committed half's to choose, and lands in the sentence.
    let named = vault(serde_json::json!({
        "op-vault": "Eng",
        "env": {"OP_SERVICE_ACCOUNT_TOKEN": "rate-limited this client"},
    }));
    let fake = Fake::new(&[("rate-limited this client", "ops_fixture-named-1528")]);
    fake.fails("get", 1, "")
        .fails("list", 1, "[ERROR] something else");
    let e = keys(&fake.ctx, &named).unwrap_err();
    assert!(
        e.message.contains("rate-limited this client"),
        "{}",
        e.message
    );
    assert_eq!(e.cause, None::<Cause>, "{}", e.message);
}

// ---- where `op` is looked for (#1516) -----------------------------------------------------

/// A plane whose fake `op` is installed only in `<home>/.local/bin`, which a login shell has on
/// its `PATH`, read by a process whose own `PATH` is the one an app started from the Dock gets.
struct Elsewhere {
    plane: tempfile::TempDir,
    home: tempfile::TempDir,
    ctx: Ctx,
}

impl Elsewhere {
    fn new() -> Self {
        crate::secrets::program::stand_ins_live_in_temp_folders();
        let plane = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let bin = home.path().join(".local/bin");
        std::fs::create_dir_all(&bin).unwrap();
        stand_in::program(&bin, "op", FAKE_OP);
        let d = plane.path().to_string_lossy().into_owned();
        let h = home.path().to_string_lossy().into_owned();
        let ctx = Ctx::new(
            plane.path(),
            Env::of(&[
                ("PATH", "/usr/bin:/bin:/usr/sbin:/sbin"),
                ("HOME", h.as_str()),
                ("FAKE_OP_DIR", d.as_str()),
            ]),
        );
        Self { plane, home, ctx }
    }
}

#[test]
fn an_op_installed_only_where_a_login_shell_looks_is_found_and_run() {
    let at = Elsewhere::new();
    std::fs::write(at.plane.path().join("read.out"), "hunter2").unwrap();
    assert_eq!(get(&at.ctx, &eng(), "A").unwrap().as_str(), "hunter2");
    let (ok, said) = health(&at.ctx, &eng());
    assert_ne!((ok, said.as_str()), (false, "op CLI not found"));
}

#[test]
fn an_op_that_is_nowhere_is_refused_with_every_directory_that_was_searched() {
    let at = Elsewhere::new();
    std::fs::remove_file(at.home.path().join(".local/bin/op")).unwrap();
    let e = get(&at.ctx, &eng(), "A").unwrap_err();
    assert!(
        e.message
            .starts_with("purlis could not find the 1Password CLI ('op'). Install it and sign in"),
        "{}",
        e.message
    );
    let looked = e.message.split("It looked in: ").nth(1).expect(&e.message);
    assert!(
        looked.starts_with("/usr/bin, /bin, /usr/sbin, /sbin, "),
        "{looked}"
    );
    let local = at.home.path().join(".local/bin");
    assert!(looked.contains(&local.display().to_string()), "{looked}");
}

/// What `op` says when it finds no account (#8788): in a sandboxed chat, where the sandbox
/// denies `op`'s configuration folder, it says this however signed in the person is.
const NO_ACCOUNT: &str = "[ERROR] 2026/12/02 14:01:00 No accounts configured for use with \
                          1Password CLI.";

#[test]
fn in_a_sandboxed_chat_op_finding_no_account_names_the_sandbox_not_a_sign_in() {
    let fake = Fake::new(&[(crate::hookwire::SANDBOXED_ENV, "1")]);
    fake.fails("get", 1, "").fails("list", 1, NO_ACCOUNT);
    let e = keys(&fake.ctx, &eng()).unwrap_err();
    assert!(
        e.message.starts_with(
            "listing vault 'team' failed (op exit 1). This runs inside a sandboxed chat"
        ),
        "{}",
        e.message
    );
    // It says signing in changes nothing, and never tells the reader to sign in.
    assert!(
        !e.message.contains("Sign in (`op signin`)"),
        "{}",
        e.message
    );
}

#[test]
fn outside_a_sandboxed_chat_op_finding_no_account_still_says_to_sign_in() {
    let fake = Fake::new(&[]);
    fake.fails("get", 1, "").fails("list", 1, NO_ACCOUNT);
    let e = keys(&fake.ctx, &eng()).unwrap_err();
    assert!(e.message.contains("Sign in (`op signin`)"), "{}", e.message);
    assert!(!e.message.contains("sandboxed chat"), "{}", e.message);
}

#[test]
fn a_read_op_could_not_sign_in_for_is_never_reported_as_a_missing_secret() {
    use crate::secrets::Cause;
    for (env, says) in [
        (
            vec![(crate::hookwire::SANDBOXED_ENV, "1")],
            "sandboxed chat",
        ),
        (vec![], "Sign in (`op signin`)"),
    ] {
        let fake = Fake::new(&env);
        fake.fails("read", 1, NO_ACCOUNT);
        let e = get(&fake.ctx, &eng(), "KEY").unwrap_err();
        assert_ne!(e.kind, Kind::NotFound, "{}", e.message);
        assert_eq!(e.cause, Some(Cause::SignIn));
        assert!(
            e.message
                .starts_with("reading 'KEY' of vault 'team' failed (op exit 1)."),
            "{}",
            e.message
        );
        assert!(e.message.contains(says), "{}", e.message);
    }
}

#[test]
fn a_read_op_was_rate_limited_on_is_unknown_never_a_missing_secret() {
    let fake = Fake::new(&[]);
    fake.fails("read", 1, "[ERROR] you have been rate-limited");
    let e = get(&fake.ctx, &eng(), "KEY").unwrap_err();
    assert_ne!(e.kind, Kind::NotFound, "{}", e.message);
    assert!(e.message.contains("UNKNOWN"), "{}", e.message);
}

const UNAUTHORISED: &str = "[ERROR] You do not have permission to perform this action";

#[test]
fn a_read_op_refuses_as_unauthorised_says_so_in_words_for_a_read() {
    for env in [vec![], vec![(crate::hookwire::SANDBOXED_ENV, "1")]] {
        let fake = Fake::new(&env);
        fake.fails("read", 1, UNAUTHORISED);
        let e = get(&fake.ctx, &eng(), "KEY").unwrap_err();
        assert_ne!(e.kind, Kind::NotFound, "{}", e.message);
        assert!(e.message.contains("may not read it"), "{}", e.message);
        assert!(!e.message.contains("WRITE"), "{}", e.message);
    }
}

#[test]
fn a_write_op_refuses_as_unauthorised_still_names_write_access() {
    let fake = Fake::new(&[]);
    fake.answers("get", ITEM).fails("edit", 1, UNAUTHORISED);
    let e = set(&fake.ctx, &eng(), "A", "new-ay").unwrap_err();
    assert!(e.message.contains("no WRITE access"), "{}", e.message);
}

#[test]
fn a_read_op_fails_for_a_reason_it_does_not_name_is_still_a_missing_secret() {
    for env in [vec![], vec![(crate::hookwire::SANDBOXED_ENV, "1")]] {
        let fake = Fake::new(&env);
        fake.fails(
            "read",
            1,
            "[ERROR] \"KEY\" isn't a field in the \"charter-team\" item",
        );
        let e = get(&fake.ctx, &eng(), "KEY").unwrap_err();
        assert_eq!(e.kind, Kind::NotFound, "{}", e.message);
        assert!(e.message.starts_with("no secret 'KEY'"), "{}", e.message);
    }
}

#[test]
fn a_read_rate_limited_in_a_sandboxed_chat_is_unknown_never_a_missing_secret() {
    let fake = Fake::new(&[(crate::hookwire::SANDBOXED_ENV, "1")]);
    fake.fails("read", 1, "[ERROR] you have been rate-limited");
    let e = get(&fake.ctx, &eng(), "KEY").unwrap_err();
    assert_ne!(e.kind, Kind::NotFound, "{}", e.message);
    assert!(e.message.contains("UNKNOWN"), "{}", e.message);
}
