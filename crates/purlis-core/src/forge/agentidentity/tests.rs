// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

#[cfg(not(feature = "forge-wiring"))]
use std::io::{Read as _, Write as _};
use std::sync::Mutex;

use super::*;
use crate::forge::oauth::Answer;
use crate::forge::transport::{Endpoint as Path_, NoAnswer};

/// Not a key: the shape [`mint::a_private_key`] looks for, written so nothing takes it for one.
fn pem() -> String {
    let kind = "RSA PRIVATE";
    format!(
        "-----BEGIN {kind} KEY-----
abc
-----END {kind} KEY-----
"
    )
}

fn acme() -> Wanted {
    Wanted {
        owner: Owner::Organisation("acme".to_owned()),
        workflows: false,
    }
}

fn app_answer(owner: &str, kind: &str) -> serde_json::Value {
    serde_json::json!({
        "client_id": "Iv23liExample",
        "slug": "acme-purlis-agent",
        "client_secret": "not-kept",
        "webhook_secret": "not-kept",
        "pem": pem(),
        "owner": { "login": owner, "type": kind },
        "permissions": {
            "contents": "write", "issues": "write", "metadata": "read", "pull_requests": "write"
        },
        "events": [],
    })
}

/// GitHub's conversion endpoint, as a test sets it, recording what was asked.
struct Conversions {
    answer: (u16, String),
    asked: Mutex<Vec<String>>,
}

impl Conversions {
    fn say(status: u16, body: &serde_json::Value) -> Conversions {
        Conversions {
            answer: (status, body.to_string()),
            asked: Mutex::new(Vec::new()),
        }
    }
}

impl Endpoint for Conversions {
    fn post(&self, url: &str, form: &[(&str, &str)]) -> Result<Answer, String> {
        assert!(form.is_empty(), "a conversion sends nothing but its code");
        self.asked.lock().unwrap().push(url.to_owned());
        Ok(Answer::of(self.answer.0, &self.answer.1))
    }
}

#[cfg(not(feature = "forge-wiring"))]
/// A request head to `port`, answered with status line and body.
fn get(port: u16, target: &str) -> String {
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).expect("connects");
    write!(
        stream,
        "GET {target} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"
    )
    .expect("sends");
    let mut answer = String::new();
    stream.read_to_string(&mut answer).expect("reads");
    answer
}

#[cfg(not(feature = "forge-wiring"))]
/// The value of `name=` in a page, up to its closing quote.
fn after<'a>(text: &'a str, name: &str) -> &'a str {
    let from = text.find(name).expect("in the page") + name.len();
    let rest = &text[from..];
    &rest[..rest.find('"').expect("closes")]
}

#[test]
fn the_manifest_asks_q5s_permissions_with_its_webhook_off() {
    let sent: serde_json::Value =
        serde_json::from_str(&manifest(&acme(), "http://127.0.0.1:1/back")).unwrap();
    assert_eq!(
        sent["default_permissions"],
        serde_json::json!({
            "contents": "write", "issues": "write", "metadata": "read", "pull_requests": "write"
        })
    );
    assert_eq!(sent["public"], false);
    assert_eq!(sent["hook_attributes"]["active"], false);
    assert_eq!(sent["default_events"], serde_json::json!([]));
    assert_eq!(sent["redirect_url"], "http://127.0.0.1:1/back");
    assert_eq!(sent["name"], "acme-purlis-agent");
}

#[test]
fn the_workflows_box_adds_workflows_and_nothing_else() {
    let wanted = Wanted {
        workflows: true,
        ..acme()
    };
    let sent: serde_json::Value = serde_json::from_str(&manifest(&wanted, "x")).unwrap();
    assert_eq!(sent["default_permissions"]["workflows"], "write");
    assert_eq!(sent["default_permissions"].as_object().unwrap().len(), 5);
}

#[test]
fn an_app_name_fits_what_github_takes() {
    let wanted = Wanted {
        owner: Owner::Organisation("a".repeat(39)),
        workflows: false,
    };
    assert!(wanted.app_name().len() <= 34, "{}", wanted.app_name());
}

#[test]
fn the_page_goes_to_the_owners_own_address_and_refuses_a_name_that_cant_be_one() {
    assert_eq!(
        new_app_page(&Owner::Organisation("acme".into()), "s").unwrap(),
        "https://github.com/organizations/acme/settings/apps/new?state=s"
    );
    assert_eq!(
        new_app_page(&Owner::Personal("me".into()), "s").unwrap(),
        "https://github.com/settings/apps/new?state=s"
    );
    assert!(new_app_page(&Owner::Organisation("a/../b".into()), "s").is_err());
}

#[test]
fn the_page_escapes_the_manifest_and_may_post_only_to_github() {
    let (page, policy) = post_page("https://github.com/x?a=1&b=2", r#"{"a":"<b>&"}"#);
    assert!(page.contains("action=\"https://github.com/x?a=1&amp;b=2\""));
    assert!(page.contains("value=\"{&quot;a&quot;:&quot;&lt;b&gt;&amp;&quot;}\""));
    assert!(
        policy.contains("form-action https://github.com;"),
        "{policy}"
    );
    assert!(policy.starts_with("default-src 'none'"), "{policy}");
    assert!(!policy.contains("unsafe-inline"), "{policy}");
}

#[cfg(not(feature = "forge-wiring"))]
#[test]
fn a_redirect_with_the_right_state_gets_the_app_and_any_other_request_gets_nothing() {
    let conversions = Conversions::say(201, &app_answer("acme", "Organization"));
    let cancelled = AtomicBool::new(false);
    let wanted = acme();
    std::thread::scope(|scope| {
        let (port_tx, port_rx) = std::sync::mpsc::channel();
        let open = |address: &str| {
            port_tx.send(address.to_owned()).unwrap();
            Ok(())
        };
        let browser = scope.spawn(move || {
            let address: String = port_rx.recv().expect("the browser is opened");
            let rest = address.strip_prefix("http://127.0.0.1:").unwrap();
            let (port, path) = rest.split_once('/').unwrap();
            let port: u16 = port.parse().unwrap();
            // Without the one-off address there is no page, so no state to find.
            assert!(get(port, "/purlis/agent-identity/start/guess").contains("404"));
            let page = get(port, &format!("/{path}"));
            assert!(page.contains("200 OK"), "{page}");
            assert!(page.contains("form-action https://github.com"), "{page}");
            let action = after(&page, "action=\"");
            let state = action.split("state=").nth(1).expect("a state").to_owned();
            // A request without a code is refused, and the flow goes on waiting. (One that
            // carries a code without this try's state ends the wait: ADR 0077, amended
            // 2026-11-17, and `github_coming_back_without_this_try_s_state_…` below.)
            assert!(get(port, "/purlis/agent-identity/back?state=wrong").contains("404"));
            assert!(get(port, "/purlis/agent-identity/back").contains("404"));
            assert!(get(port, "/purlis/agent-identity/elsewhere?code=evil").contains("404"));
            let back = get(
                port,
                &format!("/purlis/agent-identity/back?code=abc123&state={state}"),
            );
            assert!(back.contains("GitHub made the App"), "{back}");
            assert!(
                !back.contains("abc123"),
                "a page holds nothing of the request"
            );
            // One redirect: the listener is closed now.
            let closed = (0..100).any(|_| {
                std::thread::sleep(std::time::Duration::from_millis(20));
                std::net::TcpStream::connect(("127.0.0.1", port)).is_err()
            });
            assert!(closed, "the listener stays open after its one redirect");
        });
        let created = create_app(
            &wanted,
            &cancelled,
            &Ways {
                bind: &loopback::bind_any,
                open: &open,
                exchange: &conversions,
                clock: loopback::Clock::system(),
            },
        )
        .expect("made");
        browser.join().expect("the browser's part held");
        assert_eq!(created.app, "Iv23liExample");
        assert_eq!(
            created.install_page(),
            "https://github.com/apps/acme-purlis-agent/installations/new"
        );
    });
    assert_eq!(
        *conversions.asked.lock().unwrap(),
        ["https://api.github.com/app-manifests/abc123/conversions"]
    );
}

fn code(value: &str) -> Code {
    let state = State::for_a_test("s");
    match pkce::read_redirect_at("/b", &format!("/b?code={value}&state=s"), &state) {
        Redirected::Code(code) => code,
        _ => panic!("a code"),
    }
}

#[test]
fn a_code_that_could_leave_its_path_is_never_sent() {
    let conversions = Conversions::say(201, &app_answer("acme", "Organization"));
    let refused = convert(&conversions, &code("..%2f..%2fuser"), &acme());
    assert!(refused.is_err());
    assert!(conversions.asked.lock().unwrap().is_empty());
}

#[test]
fn an_app_of_another_owner_is_dropped_with_its_key() {
    for (login, kind) in [("evil", "Organization"), ("acme", "User")] {
        let refused = convert(
            &Conversions::say(201, &app_answer(login, kind)),
            &code("c"),
            &acme(),
        );
        assert!(refused.unwrap_err().contains("another account"));
    }
}

#[test]
fn an_app_that_can_do_more_than_was_asked_is_dropped() {
    let mut wider = app_answer("acme", "Organization");
    wider["permissions"]["administration"] = "write".into();
    let refused = convert(&Conversions::say(201, &wider), &code("c"), &acme());
    assert!(refused.unwrap_err().contains("more than purlis asked"));

    let mut raised = app_answer("acme", "Organization");
    raised["permissions"]["metadata"] = "write".into();
    assert!(convert(&Conversions::say(201, &raised), &code("c"), &acme()).is_err());

    let mut listens = app_answer("acme", "Organization");
    listens["events"] = serde_json::json!(["push"]);
    assert!(convert(&Conversions::say(201, &listens), &code("c"), &acme()).is_err());
}

#[test]
fn an_answer_that_does_not_say_what_the_app_can_do_is_dropped() {
    for key in ["permissions", "events"] {
        let mut silent = app_answer("acme", "Organization");
        silent.as_object_mut().unwrap().remove(key);
        assert!(convert(&Conversions::say(201, &silent), &code("c"), &acme()).is_err());
    }
}

#[test]
fn a_personal_app_is_held_to_the_named_account() {
    let mine = Wanted {
        owner: Owner::Personal("me".to_owned()),
        workflows: false,
    };
    let refused = convert(
        &Conversions::say(201, &app_answer("evil", "User")),
        &code("c"),
        &mine,
    );
    assert!(refused.unwrap_err().contains("another account"));
    assert!(
        convert(
            &Conversions::say(201, &app_answer("me", "User")),
            &code("c"),
            &mine
        )
        .is_ok()
    );
}

#[test]
fn an_exchange_that_gets_no_answer_is_tried_again_and_then_says_what_to_do() {
    struct Silent(Mutex<usize>);
    impl Endpoint for Silent {
        fn post(&self, _: &str, _: &[(&str, &str)]) -> Result<Answer, String> {
            *self.0.lock().unwrap() += 1;
            Err("nothing answered".to_owned())
        }
    }
    let silent = Silent(Mutex::new(0));
    let refused = convert(&silent, &code("c"), &acme()).unwrap_err();
    assert!(refused.contains("Delete that App on GitHub"), "{refused}");
    assert_eq!(*silent.0.lock().unwrap(), 3);
}

#[test]
fn what_github_refuses_and_what_is_not_a_key_keep_nothing() {
    let refused = convert(
        &Conversions::say(404, &serde_json::json!({})),
        &code("c"),
        &acme(),
    );
    let refused = refused.unwrap_err();
    assert!(refused.contains("HTTP 404"), "{refused}");
    assert!(
        refused.contains("Delete that App on GitHub, close the browser tab, and start over."),
        "{refused}"
    );
    let mut no_key = app_answer("acme", "Organization");
    no_key["pem"] = "hello".into();
    assert!(convert(&Conversions::say(201, &no_key), &code("c"), &acme()).is_err());
}

#[test]
fn a_created_app_never_prints_its_key() {
    let created = convert(
        &Conversions::say(201, &app_answer("acme", "Organization")),
        &code("c"),
        &acme(),
    )
    .unwrap();
    assert!(!format!("{created:?}").contains("PRIVATE KEY"));
}

fn a_ctx(root: &std::path::Path, shared: &str) -> Ctx {
    std::fs::write(root.join("vaults.json"), shared).unwrap();
    Ctx::new(root, crate::secrets::Env::of(&[]))
}

#[test]
fn a_vault_of_this_name_in_another_provider_is_never_used() {
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("stranger.json");
    std::fs::write(&file, format!("{{\"{}\": \"x\"}}", key_of("Stranger"))).unwrap();
    let ctx = a_ctx(
        root.path(),
        &serde_json::json!({ "vaults": { VAULT: {
            "provider": "plain-file", "config": { "file": file }
        }}})
        .to_string(),
    );
    assert_eq!(pending(&ctx, root.path()).unwrap(), Vec::<String>::new());
    assert!(ready_to_keep(&ctx).is_err());
    assert!(own_vault(&ctx).is_err());
}

#[test]
fn a_reserved_key_names_its_app_and_nothing_else_does() {
    assert_eq!(app_of(&key_of("Iv23li")), Some("Iv23li"));
    assert_eq!(app_of("agent-identity-other"), None);
    assert_eq!(app_of("github-Iv23li"), None);
}

#[test]
fn finish_writes_the_lines_it_shows_and_keeps_the_rest_of_the_file() {
    let before = "# mine\nschema = 1\n\n[sandbox.personas.dev]\nhosts = [\"a.example\"]\n";
    let after = with_lines(before, "Iv23li", &["dev".to_owned(), "qa".to_owned()]).unwrap();
    assert!(after.starts_with("# mine\nschema = 1\n"), "{after}");
    assert!(after.contains("hosts = [\"a.example\"]"), "{after}");
    let cfg: toml::Table = after.parse().unwrap();
    for persona in ["dev", "qa"] {
        let gh = &cfg["sandbox"]["personas"][persona]["tools"]["gh"];
        assert_eq!(gh["vault"].as_str(), Some("agent-identity"));
        assert_eq!(gh["mint"].as_str(), Some("github-app"));
        assert_eq!(gh["app"].as_str(), Some("Iv23li"));
        assert_eq!(gh["key"].as_str(), Some("agent-identity-github-Iv23li"));
    }
    let shown = lines_shown("Iv23li", &["dev".to_owned()]);
    assert_eq!(
        shown,
        "[sandbox.personas.dev.tools]\ngh = { vault = \"agent-identity\", mint = \"github-app\", \
         app = \"Iv23li\", key = \"agent-identity-github-Iv23li\" }"
    );
    assert_eq!(
        with_lines(&after, "Iv23li", &["dev".to_owned()]).unwrap(),
        after
    );
}

#[test]
fn finish_adds_to_a_tools_table_written_inline() {
    let before = "[sandbox.personas.dev]\ntools = { aws = { vault = \"v\", as = \"AWS env\", key = \"k\" } }\n";
    let after = with_lines(before, "Iv23li", &["dev".to_owned()]).unwrap();
    let cfg: toml::Table = after.parse().unwrap();
    assert_eq!(
        cfg["sandbox"]["personas"]["dev"]["tools"]["gh"]["app"].as_str(),
        Some("Iv23li")
    );
    assert!(
        cfg["sandbox"]["personas"]["dev"]["tools"]
            .get("aws")
            .is_some()
    );
}

#[test]
fn finish_replaces_no_gh_line_the_person_did_not_see() {
    let before = "[sandbox.personas.dev.tools]\ngh = { vault = \"v\", as = \"GH_TOKEN env\", key = \"k\" }\n";
    let refused = with_lines(before, "Iv23li", &["dev".to_owned()]).unwrap_err();
    assert!(refused.contains("dev"), "{refused}");
}

#[test]
fn removing_takes_out_only_that_apps_lines() {
    let text = with_lines("", "Iv23li", &["dev".to_owned(), "qa".to_owned()]).unwrap();
    let text = format!(
        "{text}\n[sandbox.personas.other.tools]\ngh = {{ vault = \"v\", mint = \"github-app\", \
         app = \"Other\", key = \"k\" }}\n"
    );
    let cfg: toml::Table = without_lines(&text, "Iv23li").unwrap().parse().unwrap();
    let personas = &cfg["sandbox"]["personas"];
    for persona in ["dev", "qa"] {
        assert!(
            personas
                .get(persona)
                .is_none_or(|p| p.get("tools").is_none())
        );
    }
    assert_eq!(
        cfg["sandbox"]["personas"]["other"]["tools"]["gh"]["app"].as_str(),
        Some("Other")
    );
}

#[test]
fn removing_leaves_a_line_this_flow_did_not_write_and_finds_it_is_not_ours() {
    let text = "[sandbox.personas.dev.tools]\ngh = { vault = \"prod\", mint = \"github-app\", \
                app = \"Iv23li\", key = \"db-password\" }\n";
    assert_eq!(without_lines(text, "Iv23li").unwrap(), text);
    let root = tempfile::tempdir().unwrap();
    std::fs::write(crate::names::manifest(root.path()), text).unwrap();
    let found = held(root.path()).unwrap();
    assert_eq!(found.len(), 1);
    assert!(!found[0].ours());
}

#[test]
fn two_lines_of_one_app_on_two_keys_are_two_entries() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(
        crate::names::manifest(root.path()),
        "[sandbox.personas.a.tools]\ngh = { vault = \"v\", mint = \"github-app\", app = \"X\", \
         key = \"k1\" }\n[sandbox.personas.b.tools]\ngh = { vault = \"v\", mint = \"github-app\", \
         app = \"X\", key = \"k2\" }\n",
    )
    .unwrap();
    assert_eq!(held(root.path()).unwrap().len(), 2);
}

#[test]
fn finish_counts_only_its_own_line_as_already_written() {
    let text = "[sandbox.personas.dev.tools]\ngh = { vault = \"v\", mint = \"github-app\", app = \
                \"Iv23li\", key = \"k\" }\n";
    assert!(with_lines(text, "Iv23li", &["dev".to_owned()]).is_err());
}

/// A plane whose chats aren't sandboxed yet: `[sandbox]` names no mode.
fn a_new_plane(text: &str) -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(crate::names::manifest(root.path()), text).unwrap();
    root
}

#[cfg(not(feature = "forge-wiring"))]
#[test]
fn finish_allows_on_a_plane_not_sandboxed_yet() {
    let root = a_new_plane("[sandbox]\n\n[sandbox.personas.dev]\n");
    let mut allowed = Vec::new();
    let left = write_and_allow(root.path(), "Iv23li", &["dev".to_owned()], &mut |shown| {
        allowed.push(shown.persona.clone());
        Ok(())
    })
    .unwrap();
    assert_eq!(left, Vec::<String>::new());
    assert_eq!(allowed, ["dev"]);
}

#[cfg(not(feature = "forge-wiring"))]
#[test]
fn finish_leaves_a_persona_with_more_on_its_list_to_its_own_allow() {
    let root = a_new_plane("[sandbox]\n\n[sandbox.personas.dev]\nhosts = [\"a.example\"]\n");
    let left = write_and_allow(root.path(), "Iv23li", &["dev".to_owned()], &mut |_| {
        panic!("allowed more than was shown")
    })
    .unwrap();
    assert_eq!(left, ["dev"]);
}

#[cfg(not(feature = "forge-wiring"))]
#[test]
fn finish_allows_what_it_wrote_and_never_a_line_on_disk_it_did_not_write() {
    let before = "[sandbox]\n\n[sandbox.personas.dev]\n";
    let written = with_lines(before, "Iv23li", &["dev".to_owned()]).unwrap();
    // The file on disk also holds a host another writer added meanwhile.
    let on_disk = written.replace(
        "[sandbox.personas.dev]\n",
        "[sandbox.personas.dev]\nhosts = [\"other.example\"]\n",
    );
    assert_ne!(on_disk, written);
    let root = a_new_plane(&on_disk);
    let mut allowed = Vec::new();
    let left = allow_as_written(
        root.path(),
        "gh",
        &["dev".to_owned()],
        before,
        &written,
        &mut |shown| {
            allowed.push(shown.clone());
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(left, Vec::<String>::new());
    let [shown] = allowed.as_slice() else {
        panic!("{allowed:?}")
    };
    assert!(shown.hosts.is_empty(), "{:?}", shown.hosts);
    assert!(shown.listed.is_empty(), "{:?}", shown.listed);
    assert_eq!(
        shown
            .tools
            .iter()
            .map(|tool| tool.name.as_str())
            .collect::<Vec<_>>(),
        ["gh"]
    );
    let locks = crate::sandbox::policy::Locks::of(root.path());
    assert_eq!(
        Some(shown.digest.clone()),
        crate::sandbox::persona::digest_in(root.path(), &written, "dev", &locks)
    );
}

#[cfg(not(feature = "forge-wiring"))]
#[test]
fn held_reads_each_app_with_its_personas() {
    let root = tempfile::tempdir().unwrap();
    add_lines(root.path(), "Iv23li", &["dev".to_owned(), "qa".to_owned()]).unwrap();
    assert_eq!(
        held(root.path()).unwrap(),
        [Held {
            app: "Iv23li".to_owned(),
            vault: VAULT.to_owned(),
            key: key_of("Iv23li"),
            personas: vec!["dev".to_owned(), "qa".to_owned()],
        }]
    );
    // What Finish wrote is what the mint mark and the tool reader take.
    assert_eq!(
        mint::marked(root.path()).unwrap(),
        [(VAULT.to_owned(), key_of("Iv23li"))]
    );
}

/// GitHub's API as a test sets it, by path, recording each request.
struct Api {
    answers: Vec<(&'static str, serde_json::Value)>,
    asked: Mutex<Vec<String>>,
}

impl Api {
    fn say(answers: Vec<(&'static str, serde_json::Value)>) -> Api {
        Api {
            answers,
            asked: Mutex::new(Vec::new()),
        }
    }
}

impl Transport for Api {
    fn send(&self, _: &Forge, call: &Call) -> Result<Reply, NoAnswer> {
        let Path_::Rest { path, .. } = &call.endpoint else {
            panic!("REST only");
        };
        self.asked.lock().unwrap().push(path.clone());
        let found = self.answers.iter().find(|(at, _)| at == path);
        Ok(Reply {
            code: i32::from(found.is_none()),
            out: found.map_or(String::new(), |(_, body)| body.to_string()),
            err: found.map_or("not found (HTTP 404)".to_owned(), |_| String::new()),
            status: Some(if found.is_some() { 200 } else { 404 }),
            headers: Vec::new(),
        })
    }

    fn check_auth(&self, _: &Forge) -> Result<(), crate::forge::ForgeError> {
        Ok(())
    }
}

fn the_app() -> (&'static str, serde_json::Value) {
    (
        "app",
        serde_json::json!({
            "slug": "acme-purlis-agent", "owner": { "login": "acme", "type": "Organization" }
        }),
    )
}

#[test]
fn an_app_that_may_change_workflows_says_so() {
    let mut app = the_app();
    app.1["permissions"] = serde_json::json!({ "workflows": "write" });
    let jwt = Api::say(vec![
        app,
        ("app/installations?per_page=100", serde_json::json!([])),
    ]);
    assert!(stand_over(&jwt).unwrap().workflows);
}

#[test]
fn an_app_not_installed_yet_is_said_so_and_mints_nothing() {
    let jwt = Api::say(vec![
        the_app(),
        ("app/installations?per_page=100", serde_json::json!([])),
    ]);
    let stood = stand_over(&jwt).unwrap();
    assert!(stood.installations.is_empty());
    let refused = prove_over(&jwt, &|_| panic!("no token")).unwrap_err();
    assert!(refused.contains("isn't installed"), "{refused}");
}

/// What removal asks to name the App's page (#8313): who it is and where it is installed, and no
/// access token, even for an App installed somewhere.
#[test]
fn the_stand_of_an_installed_app_asks_for_no_access_token() {
    let jwt = Api::say(vec![
        the_app(),
        (
            "app/installations?per_page=100",
            serde_json::json!([{ "id": 7 }]),
        ),
    ]);
    let stood = stand_over(&jwt).unwrap();
    assert_eq!(stood.installations, [7]);
    assert_eq!(
        *jwt.asked.lock().unwrap(),
        ["app", "app/installations?per_page=100"],
        "no POST to app/installations/7/access_tokens"
    );
}

#[test]
fn finish_proves_a_real_token_reads_with_it_and_revokes_it() {
    let jwt = Api::say(vec![
        the_app(),
        (
            "app/installations?per_page=100",
            serde_json::json!([{ "id": 7 }]),
        ),
        (
            "app/installations/7/access_tokens",
            serde_json::json!({ "token": "ghs_real" }),
        ),
    ]);
    let token = std::sync::Arc::new(Api::say(vec![
        (
            "installation/repositories?per_page=1",
            serde_json::json!({ "total_count": 12, "repositories": [{ "full_name": "acme/web" }] }),
        ),
        ("repos/acme/web", serde_json::json!({})),
        ("installation/token", serde_json::json!({})),
    ]));
    struct Shared(std::sync::Arc<Api>);
    impl Transport for Shared {
        fn send(&self, forge: &Forge, call: &Call) -> Result<Reply, NoAnswer> {
            self.0.send(forge, call)
        }
        fn check_auth(&self, forge: &Forge) -> Result<(), crate::forge::ForgeError> {
            self.0.check_auth(forge)
        }
    }
    let shared = token.clone();
    let proof = prove_over(&jwt, &move |given| {
        assert_eq!(given, "ghs_real");
        Ok(Box::new(Shared(shared.clone())) as Box<dyn Transport>)
    })
    .unwrap();
    assert_eq!(proof.repos, 12);
    assert_eq!(proof.read.as_deref(), Some("acme/web"));
    assert_eq!(proof.stand.acts_as(), "acme-purlis-agent");
    assert_eq!(
        proof.stand.settings_page(),
        "https://github.com/organizations/acme/settings/apps/acme-purlis-agent"
    );
    assert_eq!(
        token.asked.lock().unwrap().last().map(String::as_str),
        Some("installation/token"),
        "the proof's token is revoked last"
    );
}

/// A clone at `workspaces/alpha/<name>` of plane `root`, whose remotes are `urls`.
fn clone_with_remotes(root: &std::path::Path, name: &str, urls: &[&str]) {
    let clone = root.join("workspaces/alpha").join(name);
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
    for (at, url) in urls.iter().enumerate() {
        git(&["remote", "add", &format!("r{at}"), url]);
    }
}

#[test]
fn the_project_s_forge_hosts_are_read_from_its_clones_with_a_host_it_knows_no_forge_at_kept() {
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    std::fs::write(
        root.join("charter.toml"),
        "schema = 1\n[[forge]]\nkind = \"github\"\nhost = \"git.acme.internal\"\n",
    )
    .unwrap();
    for folder in ["personas", "inventory", "workspaces"] {
        std::fs::create_dir_all(root.join(folder)).unwrap();
    }
    clone_with_remotes(
        &root,
        "svc",
        &[
            "https://git.acme.internal/acme/svc.git",
            "git@bitbucket.org:acme/svc.git",
            "https://github.com/acme/svc.git",
        ],
    );
    clone_with_remotes(
        &root,
        "web",
        &["https://git.acme.internal/acme/web.git", "not a url"],
    );

    let found = hosts_of_the_project(&root);

    let said: Vec<(&str, Option<crate::forge::Kind>)> = found
        .iter()
        .map(|one| (one.host.as_str(), one.kind))
        .collect();
    assert_eq!(
        said,
        [
            ("bitbucket.org", None),
            ("git.acme.internal", Some(crate::forge::Kind::GitHub)),
            ("github.com", Some(crate::forge::Kind::GitHub)),
        ],
        "each host once, a forge purlis knows by its kind, and nothing that isn't a host"
    );
}

/// **The project's servers keep an HTTPS remote's port** (#8244, #1850): Forge sign-in matches an
/// account on its host and port, so a remote on another port is another server.
#[test]
fn the_project_s_servers_keep_an_https_remote_s_port_and_its_hosts_do_not() {
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    std::fs::write(root.join("charter.toml"), "schema = 1\n").unwrap();
    for folder in ["personas", "inventory", "workspaces"] {
        std::fs::create_dir_all(root.join(folder)).unwrap();
    }
    clone_with_remotes(
        &root,
        "svc",
        &[
            "https://ghe.acme.internal:8443/acme/svc.git",
            "git@bitbucket.org:acme/svc.git",
        ],
    );
    let hosts =
        |found: Vec<HostFound>| -> Vec<String> { found.into_iter().map(|one| one.host).collect() };
    assert_eq!(
        hosts(servers_of_the_project(&root)),
        ["bitbucket.org", "ghe.acme.internal:8443"]
    );
    assert_eq!(
        hosts(hosts_of_the_project(&root)),
        ["bitbucket.org", "ghe.acme.internal"],
        "the hosts, as the other readers take them, are unchanged"
    );
}

#[cfg(not(feature = "forge-wiring"))]
/// **A browser through the whole flow, with no socket** (the report of 2026-11-17): it loads the start
/// page, reads the `state` its form posts to GitHub, and comes back as `back` says, given that
/// state. The clock moves only while the listener rests, so a flow that keeps waiting runs out its
/// whole time at once. Answers what the flow said and the page the browser was shown.
fn through_a_browser(back: &dyn Fn(&str) -> String) -> (Result<Created, String>, String) {
    use crate::forge::loopback::standin::{Queue, Visit, get};
    use std::sync::Arc;
    const PORT: u16 = 59526;
    let queue = Arc::new(Mutex::new(Queue::default()));
    let start: Mutex<Option<Visit>> = Mutex::new(None);
    let came_back: Mutex<Option<Visit>> = Mutex::new(None);
    let started = std::time::Instant::now();
    let passed = Mutex::new(Duration::ZERO);
    let now = || started + *passed.lock().unwrap();
    let rest = |wait: Duration| {
        *passed.lock().unwrap() += wait;
        // GitHub's part: once the start page is answered, the browser comes back, once.
        let start = start.lock().unwrap();
        let mut came_back = came_back.lock().unwrap();
        if let (Some(page), None) = (start.as_ref(), came_back.as_ref()) {
            let page = page.answer();
            let state = after(&page, "action=\"")
                .split("state=")
                .nth(1)
                .expect("a state")
                .to_owned();
            *came_back = Some(queue.lock().unwrap().visit(&back(&state)));
        }
    };
    let open = |address: &str| {
        let path = address
            .strip_prefix(&format!("http://127.0.0.1:{PORT}"))
            .expect("the listener's own address");
        *start.lock().unwrap() = Some(queue.lock().unwrap().visit(&get(path, PORT)));
        Ok(())
    };
    let bind = || Ok(Listening::over(Box::new(queue.clone()), PORT));
    let conversions = Conversions::say(201, &app_answer("acme", "Organization"));
    let said = create_app(
        &acme(),
        &AtomicBool::new(false),
        &Ways {
            bind: &bind,
            open: &open,
            exchange: &conversions,
            clock: loopback::Clock {
                now: &now,
                rest: &rest,
            },
        },
    );
    let shown = came_back
        .lock()
        .unwrap()
        .as_ref()
        .map(Visit::answer)
        .unwrap_or_default();
    (said, shown)
}

#[cfg(not(feature = "forge-wiring"))]
/// A browser's `GET` of `target`, with `more` header lines, as Chromium sends it.
fn browser_get(target: &str, more: &str) -> String {
    format!(
        "GET {target} HTTP/1.1\r\nHost: 127.0.0.1:59526\r\nConnection: keep-alive\r\n\
         Upgrade-Insecure-Requests: 1\r\nUser-Agent: Mozilla/5.0 (Macintosh) Chrome/131\r\n\
         Accept: text/html\r\nSec-Fetch-Site: cross-site\r\nSec-Fetch-Mode: navigate\r\n\
         Referer: https://github.com/\r\n{more}\r\n"
    )
}

#[cfg(not(feature = "forge-wiring"))]
#[test]
fn github_s_redirect_with_this_try_s_state_makes_the_app() {
    let (made, shown) = through_a_browser(&|state| {
        browser_get(&format!("{BACK_PATH}?code=abc123&state={state}"), "")
    });
    assert_eq!(made.expect("made").app, "Iv23liExample");
    assert!(shown.contains("GitHub made the App"), "{shown}");
}

#[cfg(not(feature = "forge-wiring"))]
#[test]
fn a_browser_that_carries_many_cookies_for_this_machine_still_gets_through() {
    // Cookies are kept per host, not per port, so every local server a developer runs adds to
    // what the browser sends here.
    let cookies = format!("Cookie: {}\r\n", "session=x; ".repeat(1200));
    let (made, shown) = through_a_browser(&|state| {
        browser_get(&format!("{BACK_PATH}?code=abc123&state={state}"), &cookies)
    });
    assert!(made.is_ok(), "{made:?}");
    assert!(shown.contains("GitHub made the App"), "{shown}");
}

#[cfg(not(feature = "forge-wiring"))]
#[test]
fn github_coming_back_without_this_try_s_state_ends_the_wait_and_says_where_the_app_is() {
    for back in [
        format!("{BACK_PATH}?code=abc123&state=an-earlier-try"),
        format!("{BACK_PATH}?code=abc123"),
    ] {
        let (made, shown) = through_a_browser(&|_| browser_get(&back, ""));
        let why = made.expect_err("nothing is converted without the state");
        // Not the 15 minutes' time-out: the flow ends on the redirect itself.
        assert!(!why.contains("in time"), "{back}: {why}");
        assert!(why.contains("pressed Create"), "{back}: {why}");
        assert!(why.contains("couldn't match"), "{back}: {why}");
        assert!(
            why.contains("https://github.com/organizations/acme/settings/apps"),
            "{back}: {why}"
        );
        assert!(why.contains("paste"), "{back}: {why}");
        assert!(!why.contains("abc123"), "the code is never said");
        // And the browser is told to go back to purlis, not that there is nothing here.
        assert!(!shown.contains("Nothing to see here"), "{back}: {shown}");
        assert!(shown.contains("Return to purlis"), "{back}: {shown}");
        assert!(
            !shown.contains("abc123"),
            "a page holds nothing of the request"
        );
    }
}

#[test]
fn an_address_the_person_pasted_finishes_the_app_without_the_state() {
    let conversions = Conversions::say(201, &app_answer("acme", "Organization"));
    let made = create_from_address(
        &conversions,
        "  http://127.0.0.1:59526/purlis/agent-identity/back?code=abc123&state=an-earlier-try\n",
        &acme(),
    )
    .expect("made");
    assert_eq!(made.app, "Iv23liExample");
    assert_eq!(
        *conversions.asked.lock().unwrap(),
        ["https://api.github.com/app-manifests/abc123/conversions"]
    );
}

#[test]
fn a_pasted_address_is_still_held_to_the_owner_chosen() {
    let refused = create_from_address(
        &Conversions::say(201, &app_answer("evil", "Organization")),
        "http://127.0.0.1:59526/purlis/agent-identity/back?code=abc123",
        &acme(),
    );
    assert!(refused.unwrap_err().contains("another account"));
}

#[test]
fn a_pasted_address_that_is_not_github_s_redirect_sends_nothing_and_says_nothing_of_it() {
    let conversions = Conversions::say(201, &app_answer("acme", "Organization"));
    for pasted in [
        "",
        "abc123",
        "https://127.0.0.1:59526/purlis/agent-identity/back?code=abc123",
        "http://127.0.0.1.evil.example:1/purlis/agent-identity/back?code=abc123",
        "http://127.0.0.1:59526/purlis/signin?code=abc123",
        "http://127.0.0.1:59526/purlis/agent-identity/back?state=s",
        "http://127.0.0.1:59526/purlis/agent-identity/back?error=access_denied&code=abc123",
        "http://127.0.0.1:x/purlis/agent-identity/back?code=abc123",
    ] {
        let why = create_from_address(&conversions, pasted, &acme()).unwrap_err();
        assert!(why.contains("isn't the address"), "{pasted}: {why}");
        assert!(!why.contains("abc123"), "{pasted}: {why}");
    }
    assert!(conversions.asked.lock().unwrap().is_empty());
}

#[test]
fn the_apps_page_is_the_owner_s_own() {
    assert_eq!(
        apps_page(&Owner::Organisation("acme".into())),
        "https://github.com/organizations/acme/settings/apps"
    );
    assert_eq!(
        apps_page(&Owner::Personal("me".into())),
        "https://github.com/settings/apps"
    );
}

#[cfg(not(feature = "forge-wiring"))]
#[test]
fn a_wait_that_runs_out_says_so_and_where_the_app_may_be() {
    let (made, _) = through_a_browser(&|_| browser_get("/favicon.ico", ""));
    let why = made.unwrap_err();
    assert!(why.contains("within 15 minutes"), "{why}");
    assert!(
        why.contains("https://github.com/organizations/acme/settings/apps"),
        "{why}"
    );
}

/// #1349: a chat whose sandbox holds the person's own credentials, in a project with a GitHub
/// remote and no agent identity minting its token, is told so at its start, with both ways out.
#[cfg(not(feature = "forge-wiring"))]
#[test]
fn a_start_with_the_class_on_a_github_remote_and_no_identity_says_the_ways_out() {
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    std::fs::write(root.join("charter.toml"), "schema = 1\n").unwrap();
    for folder in ["personas", "inventory", "workspaces"] {
        std::fs::create_dir_all(root.join(folder)).unwrap();
    }
    clone_with_remotes(&root, "svc", &["https://github.com/acme/svc.git"]);
    let forges = hosts_of_the_project(&root);
    let said = credentials_note(true, &[], &forges, Some("dev")).expect("it says");
    assert!(said.contains("Settings › Agent identity"), "{said}");
    assert!(said.contains("credentials class is off"), "{said}");
}

#[cfg(not(feature = "forge-wiring"))]
#[test]
fn the_credentials_note_is_said_only_where_it_is_true() {
    let github = [HostFound {
        host: "github.com".into(),
        kind: Some(Kind::GitHub),
    }];
    let gitlab = [HostFound {
        host: "gitlab.com".into(),
        kind: Some(Kind::GitLab),
    }];
    let none = [HostFound {
        host: "bitbucket.org".into(),
        kind: None,
    }];
    let note = |holds, routes: &[(bool, String)], forges: &[HostFound]| {
        credentials_note(holds, routes, forges, Some("dev"))
    };
    let mint = [(false, "github.com".to_owned())];
    assert_eq!(note(false, &[], &github), None, "class off");
    assert_eq!(note(true, &mint, &github), None, "a mint holds");
    assert_eq!(note(true, &[], &[]), None, "no remote");
    assert_eq!(note(true, &[], &none), None, "no known forge");
    let gitlab_said = note(true, &[], &gitlab).expect("gitlab");
    assert!(!gitlab_said.contains("Agent identity"), "{gitlab_said}");
    assert!(
        gitlab_said.contains("credentials class is off"),
        "{gitlab_said}"
    );
    assert!(
        gitlab_said.contains("purlis gitlab access gitlab.com --persona dev"),
        "{gitlab_said}"
    );
}

/// #1349 part 2: a forge host is served by a route to that very host and kind, so a GitLab
/// remote is not served by a GitHub mint, a host is not served by a tool of another host, and
/// each forge is told its own way.
#[cfg(not(feature = "forge-wiring"))]
#[test]
fn a_gitlab_host_is_served_only_by_a_glab_route_to_that_host() {
    let both = [
        HostFound {
            host: "github.com".into(),
            kind: Some(Kind::GitHub),
        },
        HostFound {
            host: "git.acme.internal".into(),
            kind: Some(Kind::GitLab),
        },
    ];
    let note = |routes: &[(bool, String)]| credentials_note(true, routes, &both, Some("dev"));
    let mint = (false, "github.com".to_owned());
    let glab = (true, "git.acme.internal".to_owned());
    // A GitHub mint serves GitHub and says only the GitLab way.
    let said = note(std::slice::from_ref(&mint)).expect("gitlab is unserved");
    assert!(!said.contains("Agent identity"), "{said}");
    assert!(
        said.contains("purlis gitlab access git.acme.internal --persona dev"),
        "{said}"
    );
    // A glab tool on the right host serves GitLab and says only the GitHub way.
    let said = note(std::slice::from_ref(&glab)).expect("github is unserved");
    assert!(said.contains("Agent identity"), "{said}");
    assert!(!said.contains("gitlab access"), "{said}");
    // Both: nothing to say.
    assert_eq!(note(&[mint.clone(), glab]), None);
    // A glab tool on another host serves nothing here, and the sentence names the mismatch.
    let said = note(&[mint, (true, "gitlab.com".to_owned())]).expect("host mismatch");
    assert!(said.contains("gitlab.com, which is not where"), "{said}");
    assert!(said.contains("host must match"), "{said}");
    // The host is matched without regard to case.
    let upper = [
        (true, "GIT.ACME.INTERNAL".to_owned()),
        (false, "github.com".to_owned()),
    ];
    assert_eq!(note(&upper), None);
}

/// The operator does not link purlis-core, so its own list of what a token may ask for
/// (`MINTABLE`) is a copy of [`CHAT_PERMISSIONS`]' names: this pins them equal (#7249).
#[test]
fn the_operators_mintable_names_are_a_chats_permissions() {
    let source = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../operator/src/github.rs"),
    )
    .unwrap();
    let from = source.find("pub const MINTABLE").expect("MINTABLE");
    let list = &source[from..];
    let list = &list[list.find('=').unwrap()..];
    let list = &list[..list.find("];").unwrap()];
    let mut mintable: Vec<&str> = list.split('"').skip(1).step_by(2).collect();
    mintable.sort_unstable();
    let mut chat: Vec<&str> = CHAT_PERMISSIONS.iter().map(|(name, _)| *name).collect();
    chat.sort_unstable();
    assert_eq!(mintable, chat);
}

// With the one-login train no setup writes a line or stores a key for a chat (ADR 0128).

#[cfg(feature = "forge-wiring")]
const REFUSED: &str = crate::sandbox::tools::replaced::SETUP_REFUSED;

#[cfg(feature = "forge-wiring")]
#[test]
fn setting_up_an_apps_lines_is_refused_and_writes_nothing() {
    let text = "[sandbox]\n\n[sandbox.personas.dev]\n";
    let root = a_new_plane(text);
    assert_eq!(
        add_lines(root.path(), "Iv23li", &["dev".to_owned()]),
        Err(REFUSED.to_owned())
    );
    let said = write_and_allow(root.path(), "Iv23li", &["dev".to_owned()], &mut |_| {
        panic!("nothing was written, so nothing is allowed")
    });
    assert_eq!(said, Err(REFUSED.to_owned()));
    assert_eq!(
        std::fs::read_to_string(crate::names::manifest(root.path())).unwrap(),
        text
    );
}

#[cfg(feature = "forge-wiring")]
#[test]
fn making_an_app_is_refused_before_anything_is_listened_on_or_opened() {
    let conversions = Conversions::say(201, &serde_json::json!({}));
    let said = create_app(
        &acme(),
        &AtomicBool::new(false),
        &Ways {
            bind: &|| panic!("nothing is listened on"),
            open: &|_: &str| panic!("no page is opened"),
            exchange: &conversions,
            clock: loopback::Clock::system(),
        },
    );
    assert_eq!(said.err(), Some(REFUSED.to_owned()));
}

#[cfg(feature = "forge-wiring")]
#[test]
fn a_chat_that_cannot_use_the_persons_login_is_pointed_to_the_sign_in_and_no_flow() {
    let note = credentials_note(
        true,
        &[],
        &[HostFound {
            host: "github.com".to_owned(),
            kind: Some(Kind::GitHub),
        }],
        Some("dev"),
    )
    .expect("a note");
    assert!(note.contains("sign in under Settings › Accounts"), "{note}");
    assert!(!note.contains("Agent identity"), "{note}");
    assert!(!note.contains("purlis gitlab access"), "{note}");
}
