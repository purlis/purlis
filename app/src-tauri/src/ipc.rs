// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! What the window may invoke, and from which window (ADR 0052, charter-app#276).
//!
//! The commands are one list, in `ipc_commands.rs`. `build.rs` turns it into Tauri's app
//! manifest: a permission per command and two permission sets, `value-free` and `vault-values`.
//! The capabilities in `capabilities/` grant those sets to windows by label, and Tauri refuses
//! any app command that no capability grants to the window asking. Nothing in this module runs
//! in the app; it is the tests that hold the list, the manifest and the capabilities together.

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::BTreeSet;
    use std::path::{Path, PathBuf};
    use std::rc::Rc;

    use tauri::test::{INVOKE_KEY, MockRuntime, mock_builder};
    use tauri::webview::InvokeRequest;

    use crate::lifecycle::WINDOW;
    use crate::windows::{SPLIT_GLOB, split_label};

    /// The permission set, and the capability granting it, for the commands that put a
    /// secret's value where the window can reach it. Spelled as `build.rs` spells it.
    const VAULT_VALUES: &str = "vault-values";

    /// `ipc_commands.rs`'s names: `(value_free, vault_values)`.
    fn listed() -> (&'static [&'static str], &'static [&'static str]) {
        app_commands!(command_names)
    }

    /// What only a scenario test asks: `ipc_commands.rs`'s `e2e_only`.
    fn e2e_only() -> &'static [&'static str] {
        app_commands!(e2e_command_names)
    }

    /// Every command this build registers and allows: the `e2e` build has `e2e_only` too.
    fn every_listed() -> BTreeSet<&'static str> {
        let (free, values) = listed();
        let e2e: &[&str] = if cfg!(feature = "e2e") {
            e2e_only()
        } else {
            &[]
        };
        free.iter().chain(values).chain(e2e).copied().collect()
    }

    /// The names `tauri-specta` registers in the invoke handler, read from what it hands an
    /// exporter: the same configuration the bindings and the handler are made from.
    fn registered() -> BTreeSet<String> {
        struct Names(Rc<RefCell<BTreeSet<String>>>);
        impl tauri_specta::LanguageExt for Names {
            type Error = std::io::Error;
            fn export(
                self,
                cfg: &tauri_specta::BuilderConfiguration,
                _: &Path,
            ) -> Result<(), Self::Error> {
                self.0
                    .borrow_mut()
                    .extend(cfg.commands.iter().map(|f| f.name().to_owned()));
                Ok(())
            }
        }
        let names = Rc::new(RefCell::new(BTreeSet::new()));
        crate::commands()
            .export(Names(Rc::clone(&names)), "unused")
            .expect("the names are read");
        names.take()
    }

    #[test]
    fn every_command_the_handler_registers_is_on_the_allow_list_and_nothing_else_is() {
        // One list feeds both, so this holds by construction. It is here for the day someone
        // registers a command the other way, or the IPC stops naming a command after its
        // function: either would be a command the window can reach that the list never named,
        // or a grant for a command that does not exist.
        let registered = registered();
        let listed: BTreeSet<String> = every_listed().into_iter().map(str::to_owned).collect();
        assert_eq!(registered, listed);
    }

    #[test]
    fn no_command_is_in_both_classes() {
        let (free, values) = listed();
        let both: Vec<_> = free.iter().filter(|name| values.contains(name)).collect();
        assert!(
            both.is_empty(),
            "listed as value-free and value-bearing: {both:?}"
        );
        // The `e2e` build lists `e2e_only` too (`every_listed`), so the count it must reach
        // has them in it.
        let e2e = if cfg!(feature = "e2e") {
            e2e_only().len()
        } else {
            0
        };
        assert_eq!(
            every_listed().len(),
            free.len() + values.len() + e2e,
            "a command is listed twice"
        );
    }

    #[test]
    fn a_vaults_reveal_and_copy_and_its_sign_in_set_up_are_the_value_bearing_commands() {
        // A command joining this class is a design decision (ADR 0052), not a list edit. The
        // set-up joined it on 2026-10-09 (#1527): it takes a credential from the window.
        let (_, values) = listed();
        assert_eq!(
            values,
            [
                "vault_secret_reveal",
                "vault_secret_copy",
                // One value of a kubeconfig's sign-in program (ADR 0052 amended 2026-12-31): it
                // may be a credential.
                "sign_in_program_value",
                "vault_setup_accounts",
                "vault_setup_begin",
                "vault_setup_test",
                "vault_setup_create",
                "vault_setup_change",
                "vault_setup_cancel",
                // A forge token pasted for a sign-in (#1814): it takes a credential from the
                // window, as the set-up does.
                "forge_sign_in_with_token",
                // A token pasted for a native SSH host (#10267): the same rule.
                "give_native_host_forge_token",
                // The clipboard's text, for a Paste the person pressed in a terminal's menu
                // (ADR 0052 amended 2026-10-14): it may be a vault's value.
                "clipboard_text",
            ]
        );
    }

    #[test]
    fn every_command_is_served_on_a_link_by_name_or_is_the_windows_alone() {
        // #1927, fail closed: a link is served a command only where the served list names it
        // (`SERVED_ON_A_LINK`), and every command of the app is on that list or is the
        // window's alone, never both and never neither. So a command added to
        // `ipc_commands.rs` fails this test until someone puts it on one list, and it reaches
        // a link only by a decision made where a review reads it.
        use purlis_session_protocol::ui;
        let on_neither: Vec<&str> = every_listed()
            .into_iter()
            .filter(|command| !ui::SERVED_ON_A_LINK.contains(command) && !ui::window_only(command))
            .collect();
        assert_eq!(
            on_neither,
            Vec::<&str>::new(),
            "list each in session-protocol's ui.rs: the window's alone, or served on a link"
        );
        let on_both: Vec<&str> = every_listed()
            .into_iter()
            .filter(|command| ui::SERVED_ON_A_LINK.contains(command) && ui::window_only(command))
            .collect();
        assert_eq!(on_both, Vec::<&str>::new());
        // And the served list names only commands this app has.
        for command in ui::SERVED_ON_A_LINK {
            assert!(every_listed().contains(command), "{command} is no command");
        }
    }

    #[test]
    fn a_vaults_sign_in_set_up_is_never_served_on_a_link() {
        // #1527 (ADR 0052, amended 2026-10-09): a credential the person gives a vault reaches
        // purlis through the window's own IPC, never the UI RPC a link serves.
        //
        // #1927: held by the class and not by a name. Every command of the value-bearing
        // class (`vault_values` in `ipc_commands.rs`) is the window's alone, whichever way the
        // value goes, so one that joins the class is never served on a link by omission.
        let (_, values) = listed();
        for command in values {
            assert!(
                purlis_session_protocol::ui::window_only(command),
                "{command} would be served on a link"
            );
        }
    }

    /// The app as `tauri.conf.json` and `capabilities/` build it, on Tauri's mock runtime, with
    /// a handler that answers every command it is handed. Whatever is refused was refused by
    /// the ACL before any handler saw it.
    fn app() -> tauri::App<MockRuntime> {
        mock_builder()
            .invoke_handler(|invoke| {
                invoke.resolver.resolve(true);
                true
            })
            .build(tauri_context!(test = true))
            .expect("the app builds with its real ACL")
    }

    fn window(app: &tauri::App<MockRuntime>, label: &str) -> tauri::WebviewWindow<MockRuntime> {
        tauri::WebviewWindowBuilder::new(app, label, tauri::WebviewUrl::default())
            .build()
            .expect("a window")
    }

    /// Invokes `command` from `window`, as the app's own page would.
    fn invoke(window: &tauri::WebviewWindow<MockRuntime>, command: &str) -> Result<(), String> {
        invoke_from(window, command)
    }

    /// A webview laid in a window beside its own, as an artifact's is (`artifacts.rs`).
    struct Child(tauri::Webview<MockRuntime>);

    impl AsRef<tauri::Webview<MockRuntime>> for Child {
        fn as_ref(&self) -> &tauri::Webview<MockRuntime> {
            &self.0
        }
    }

    /// Invokes `command` from any webview, a child webview laid in a window among them.
    fn invoke_from<W: AsRef<tauri::Webview<MockRuntime>>>(
        webview: &W,
        command: &str,
    ) -> Result<(), String> {
        tauri::test::get_ipc_response(
            webview,
            InvokeRequest {
                cmd: command.into(),
                callback: tauri::ipc::CallbackFn(0),
                error: tauri::ipc::CallbackFn(1),
                url: "tauri://localhost".parse().expect("a URL"),
                body: tauri::ipc::InvokeBody::default(),
                headers: tauri::http::HeaderMap::default(),
                invoke_key: INVOKE_KEY.to_owned(),
            },
        )
        .map(|_| ())
        .map_err(|why| why.to_string())
    }

    #[test]
    fn the_main_window_may_invoke_every_listed_command() {
        let app = app();
        let main = window(&app, WINDOW);
        let refused: Vec<_> = every_listed()
            .into_iter()
            .filter(|command| invoke(&main, command).is_err())
            .collect();
        assert!(
            refused.is_empty(),
            "listed but not granted to the main window: {refused:?}"
        );
    }

    #[test]
    fn the_window_s_native_read_back_is_a_scenario_test_s_and_on_no_class_of_the_window_s() {
        // #2836: nothing in the UI asks them, so they are in the `e2e` build only: the window's
        // native read-back, an artifact link's stand-ins for the page and the browser (#5956),
        // the device's RAM class stood in (#7635), and the core's answer summary taken over a
        // bench's phases (FS-G3, #7896).
        assert_eq!(
            e2e_only(),
            [
                "native_window_drawn",
                "artifact_link_follow",
                "artifact_links_opened",
                "ram_class_stand_in",
                "answer_summary_take"
            ]
        );
        let (free, values) = listed();
        for command in e2e_only() {
            assert!(!free.contains(command) && !values.contains(command));
            // Served to the `e2e` build's window alone, as the rest of its native chrome is.
            assert!(purlis_session_protocol::ui::window_only(command));
        }
    }

    /// The permission sets `build.rs` wrote for this build.
    #[cfg(not(feature = "e2e"))]
    const SETS: &str = include_str!(concat!(env!("OUT_DIR"), "/app-permissions/sets.toml"));

    #[cfg(not(feature = "e2e"))]
    #[test]
    fn a_build_without_the_e2e_feature_carries_no_scenario_test_command() {
        // #2836: what a release build is, as far as its commands go. No build anyone is given
        // turns the feature on (`tools/release-features.mjs`), so none carries these: not in
        // the invoke handler, not as a permission any capability could grant, not in the
        // TypeScript, and refused by the real ACL before any handler sees it.
        let registered = registered();
        let app = app();
        let main = window(&app, WINDOW);
        let bindings = std::fs::read_to_string(crate::BINDINGS).expect("the bindings");
        for command in e2e_only() {
            assert!(!registered.contains(*command), "{command} is registered");
            let permission = format!("\"allow-{}\"", command.replace('_', "-"));
            assert!(!SETS.contains(&permission), "{command} has a permission");
            assert!(
                !bindings.contains(&format!("(\"{command}\"")),
                "{command} is in the bindings"
            );
            assert!(invoke(&main, command).is_err(), "{command} is granted");
        }
    }

    #[test]
    fn a_command_nobody_listed_is_refused_even_from_the_main_window() {
        let app = app();
        let main = window(&app, WINDOW);
        assert!(invoke(&main, "a_command_nobody_listed").is_err());
    }

    #[test]
    fn a_second_window_may_invoke_the_allow_listed_commands() {
        // A project tab split into its own window (charter#126) runs the same page as the main
        // window, so it is granted the same commands: every listed one, the vault's reveal and
        // copy included, because a vault's tab can be in front there too (ADR 0052, amended
        // 2026-09-26). The same as the main window, and no more.
        let app = app();
        for label in [split_label(1), split_label(27)] {
            let split = window(&app, &label);
            let refused: Vec<_> = every_listed()
                .into_iter()
                .filter(|command| invoke(&split, command).is_err())
                .collect();
            assert!(
                refused.is_empty(),
                "listed but not granted to {label}: {refused:?}"
            );
            assert!(invoke(&split, "a_command_nobody_listed").is_err());
        }
    }

    #[test]
    fn the_windows_the_grant_reaches_are_the_windows_charter_calls_its_own() {
        // The capabilities grant a glob, and `windows.rs` decides which labels are charter's
        // windows. Two answers to one question would be a window with half the app, or a grant
        // reaching a window charter does not treat as its own.
        let app = app();
        for label in [
            "main",
            "window-1",
            "window-27",
            "window-1a",
            "window-",
            "window-x",
            "windows-1",
            "another-window",
            "mainly",
            "Main",
        ] {
            let there = window(&app, label);
            assert_eq!(
                invoke(&there, "open_planes").is_ok(),
                crate::windows::is_charter_window(label),
                "{label}"
            );
        }
    }

    #[test]
    fn no_window_but_charters_own_may_invoke_any_listed_command() {
        // A window charter did not make starts with nothing, and is granted what it needs by
        // name; above all it is never handed a vault's reveal or copy by default. The split
        // windows' grant is a pattern, so the labels nearest to it are tried too.
        let app = app();
        for label in [
            "another-window",
            "window-",
            "window-x",
            "windows-1",
            "mainly",
        ] {
            let other = window(&app, label);
            let allowed: Vec<_> = every_listed()
                .into_iter()
                .filter(|command| invoke(&other, command).is_ok())
                .collect();
            assert!(
                allowed.is_empty(),
                "{label}, which is not one of charter's windows, may invoke {allowed:?}"
            );
        }
    }

    #[test]
    fn the_theme_specimen_s_window_may_invoke_nothing() {
        // #2330: the specimen page is handed its theme before it runs and asks the core for
        // nothing, so its window is granted nothing: no app command, and none of Tauri's own.
        let app = app();
        for n in [0, 1, 27] {
            let label = crate::specimen::label(n);
            let specimen = window(&app, &label);
            let allowed: Vec<_> = every_listed()
                .into_iter()
                .filter(|command| invoke(&specimen, command).is_ok())
                .collect();
            assert!(allowed.is_empty(), "{label} may invoke {allowed:?}");
            for core in [
                "plugin:event|listen",
                "plugin:event|emit",
                "plugin:window|title",
                "plugin:webview|get_all_webviews",
            ] {
                assert!(
                    invoke(&specimen, core).is_err(),
                    "{label} may invoke {core}"
                );
            }
        }
    }

    #[test]
    fn an_artifact_s_webview_laid_in_a_charter_window_may_invoke_nothing() {
        // #5952, ADR 0122 §3 test 1: an artifact's page is a child webview of the window it is
        // drawn in, and a capability that named windows would reach it there. The capabilities
        // name charter's webviews, so it holds an empty grant: no app command, the vault's
        // values among them, and none of Tauri's own.
        let app = app();
        for host in [WINDOW.to_owned(), split_label(3)] {
            let held = window(&app, &host);
            // The window's own webview is still granted, with a child beside it.
            let child = held
                .as_ref()
                .window()
                .add_child(
                    tauri::webview::WebviewBuilder::new(
                        crate::artifacts::label(1 + host.len() as u64),
                        tauri::WebviewUrl::default(),
                    ),
                    tauri::LogicalPosition::new(0, 0),
                    tauri::LogicalSize::new(10, 10),
                )
                .expect("a child webview");
            let child = Child(child);
            assert!(invoke(&held, "open_planes").is_ok(), "{host}");
            let allowed: Vec<_> = every_listed()
                .into_iter()
                .filter(|command| invoke_from(&child, command).is_ok())
                .collect();
            assert!(
                allowed.is_empty(),
                "an artifact in {host} may invoke {allowed:?}"
            );
            // F2.1, R-319 (a): the person's Repos view commands, by the registry's flag, built
            // or not yet: no child webview reaches one.
            let person: Vec<_> = crate::personcommands::person_only()
                .into_iter()
                .filter(|command| invoke_from(&child, command).is_ok())
                .collect();
            assert!(
                person.is_empty(),
                "an artifact in {host} may invoke {person:?}"
            );
            for core in [
                "plugin:event|listen",
                "plugin:event|emit",
                "plugin:window|title",
                "plugin:webview|get_all_webviews",
                "plugin:window|start_dragging",
            ] {
                assert!(
                    invoke_from(&child, core).is_err(),
                    "an artifact in {host} may invoke {core}"
                );
            }
        }
    }

    #[test]
    fn every_capability_grants_the_main_window_and_the_split_windows_alike() {
        // The two capability files are one decision: a split window gets exactly what the main
        // window gets. One naming a window the other does not would be a window with half the
        // app, or a vault's values granted somewhere the ordinary commands are not.
        for capability in capability_files() {
            // By webview, never by window: a window's grant would reach the artifact webviews
            // laid in it (#5952).
            assert_eq!(
                capability["webviews"],
                serde_json::json!([WINDOW, SPLIT_GLOB]),
                "{}",
                capability["identifier"]
            );
            assert!(
                capability.get("windows").is_none(),
                "{} grants by window",
                capability["identifier"]
            );
        }
    }

    fn src_tauri() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    }

    fn json(path: &Path) -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string(path).expect("readable"))
            .unwrap_or_else(|why| panic!("{} is not JSON: {why}", path.display()))
    }

    /// Each capability file in `capabilities/`: the JSON ones, which are the only kind the app
    /// has, and not whatever else an editor or Finder leaves beside them.
    fn capability_files() -> Vec<serde_json::Value> {
        std::fs::read_dir(src_tauri().join("capabilities"))
            .expect("capabilities/")
            .map(|entry| entry.expect("an entry").path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
            .map(|path| json(&path))
            .collect()
    }

    /// Every capability the app is built with: each file in `capabilities/`, and each one
    /// `tauri.e2e.conf.json` writes inline.
    fn capabilities() -> Vec<serde_json::Value> {
        let mut all = capability_files();
        let e2e = json(&src_tauri().join("tauri.e2e.conf.json"));
        all.extend(
            e2e["app"]["security"]["capabilities"]
                .as_array()
                .expect("the e2e build names its capabilities")
                .iter()
                .filter(|entry| entry.is_object())
                .cloned(),
        );
        all
    }

    fn grants(capability: &serde_json::Value) -> Vec<String> {
        capability["permissions"]
            .as_array()
            .expect("permissions")
            .iter()
            .map(|entry| {
                entry
                    .as_str()
                    .or_else(|| entry["identifier"].as_str())
                    .expect("a permission names itself")
                    .to_owned()
            })
            .collect()
    }

    #[test]
    fn only_the_vault_values_capability_grants_the_value_bearing_commands_and_only_to_charters_windows()
     {
        let (_, values) = listed();
        let value_permissions: Vec<String> = values
            .iter()
            .map(|command| format!("allow-{}", command.replace('_', "-")))
            .collect();
        let mut granting = Vec::new();
        for capability in capabilities() {
            let grants = grants(&capability);
            if grants
                .iter()
                .any(|grant| grant == VAULT_VALUES || value_permissions.contains(grant))
            {
                granting.push(capability);
            }
        }
        assert_eq!(granting.len(), 1, "granted by: {granting:?}");
        let capability = &granting[0];
        assert_eq!(capability["identifier"], VAULT_VALUES);
        assert_eq!(
            capability["webviews"],
            serde_json::json!([WINDOW, SPLIT_GLOB])
        );
        assert!(
            capability.get("windows").is_none() && capability.get("remote").is_none(),
            "the vault-values capability reaches past charter's own windows: {capability}"
        );
        assert_eq!(grants(capability), [VAULT_VALUES]);
    }

    #[test]
    fn the_e2e_build_keeps_every_capability_the_app_ships() {
        // A config that names its capabilities gets only those: one the e2e build left out
        // would be a command the scenario tests could not reach, and a gap nobody saw.
        let e2e = json(&src_tauri().join("tauri.e2e.conf.json"));
        let named: BTreeSet<&str> = e2e["app"]["security"]["capabilities"]
            .as_array()
            .expect("the e2e build names its capabilities")
            .iter()
            .filter_map(serde_json::Value::as_str)
            .collect();
        for capability in capability_files() {
            let id = capability["identifier"].as_str().expect("an identifier");
            assert!(
                named.contains(id),
                "tauri.e2e.conf.json leaves out capability {id}"
            );
        }
    }

    #[test]
    fn no_webview_is_granted_a_notification_command() {
        // purlis sends its notifications from Rust, and the notification plugin is
        // registered without the `window.Notification` shim that would call these
        // (`scriptless.rs`, #6120), so no page has a use for one.
        let granted: Vec<String> = capabilities()
            .iter()
            .flat_map(grants)
            .filter(|grant| grant.starts_with("notification:"))
            .collect();
        assert_eq!(granted, Vec::<String>::new());
    }

    #[test]
    fn the_window_cannot_invoke_the_notification_plugin() {
        // The plugin registered as the app registers it, so a refusal is the ACL's and not a
        // plugin missing.
        let app = mock_builder()
            .plugin(crate::scriptless::notification())
            .build(tauri_context!(test = true))
            .expect("the app builds with its real ACL");
        let main = window(&app, WINDOW);
        for command in [
            "plugin:notification|notify",
            "plugin:notification|is_permission_granted",
            "plugin:notification|request_permission",
        ] {
            let refused = invoke(&main, command).expect_err(command);
            assert!(refused.contains("not allowed"), "{command}: {refused}");
        }
    }

    #[test]
    fn the_shipped_windows_cannot_bring_themselves_forward_from_the_page() {
        // `set_focus` is the window bench's alone (`tauri.e2e.conf.json`'s `e2e` capability,
        // #8283): a page that could raise its window could steal the person's focus. The app
        // raises its window from Rust where it means to (`lifecycle.rs`, `windows.rs`).
        let app = app();
        for label in [WINDOW, split_label(1).as_str()] {
            let refused = invoke(&window(&app, label), "plugin:window|set_focus")
                .expect_err("the page brought its window forward");
            assert!(refused.contains("not allowed"), "{label}: {refused}");
        }
    }

    #[test]
    fn rustc_is_told_of_every_input_tauris_context_reads_so_a_compile_cache_keys_on_the_acl() {
        // sccache keys a crate's compile on the files and variables its dep-info names (#7737).
        // `generate_context!` reads the config handed to `tauri build --config` (TAURI_CONFIG)
        // and the capabilities and permissions in OUT_DIR without telling rustc, so a cache
        // answered a build whose e2e capability had changed with the ACL before it (run
        // 46275248229: `set_focus not allowed by ACL`). `lib.rs` includes each of them with
        // `include_bytes!`, and rustc names every file a crate includes in its dep-info. The
        // test reads the source rather than the dep-info itself: a test run from a nextest
        // archive has no `.d` beside its binary (#8296's first CI run).
        let lib = std::fs::read_to_string(src_tauri().join("src/lib.rs")).expect("lib.rs");
        for include in [
            r#"include_bytes!("../tauri.conf.json")"#,
            r#"include_bytes!(concat!(env!("OUT_DIR"), "/tauri-config.json"))"#,
            r#"include_bytes!(concat!(env!("OUT_DIR"), "/capabilities.json"))"#,
            r#"include_bytes!(concat!(env!("OUT_DIR"), "/acl-manifests.json"))"#,
        ] {
            assert!(
                lib.contains(include),
                "lib.rs no longer has {include}, so rustc is not told of an input \
                 tauri::generate_context! reads"
            );
        }
        // And the merged config the second one includes is the one build.rs writes.
        let out = PathBuf::from(env!("OUT_DIR"));
        assert!(
            out.join("tauri-config.json").is_file(),
            "build.rs wrote no tauri-config.json to OUT_DIR"
        );
    }

    /// The directives of `tauri.conf.json`'s Content-Security-Policy, by name.
    fn csp() -> std::collections::BTreeMap<String, Vec<String>> {
        let conf = json(&src_tauri().join("tauri.conf.json"));
        conf["app"]["security"]["csp"]
            .as_str()
            .expect("a CSP")
            .split(';')
            .filter_map(|directive| {
                let mut words = directive.split_whitespace().map(str::to_owned);
                Some((words.next()?, words.collect()))
            })
            .collect()
    }

    #[test]
    fn the_csp_runs_only_the_apps_own_scripts_and_loads_no_plugins_frames_or_forms() {
        let csp = csp();
        let say = |name: &str| csp.get(name).cloned().unwrap_or_default();
        assert_eq!(say("default-src"), ["'self'"]);
        assert_eq!(say("script-src"), ["'self'"]);
        for directive in ["object-src", "base-uri", "form-action", "frame-src"] {
            assert_eq!(say(directive), ["'none'"], "{directive}");
        }
        assert!(
            !csp.values()
                .flatten()
                .any(|source| source == "'unsafe-eval'"),
            "the CSP allows eval"
        );
    }

    /// Why the scenario tests' WebDriver server is patched
    /// (`vendor/tauri-plugin-wdio-webdriver/PURLIS.md`): once an artifact's webview is laid in
    /// the main window, tauri no longer counts that window among its webview windows, so upstream
    /// 1.5.1, which finds every window that way, answers "No window could be found". The window's
    /// own webview, the one with its label, is still there, and that is what the patch finds it
    /// by. When this goes red after a tauri upgrade, the patch may no longer be needed.
    #[test]
    fn a_window_holding_an_artifact_is_no_webview_window_to_tauri_but_its_own_webview_is_found() {
        use tauri::Manager;
        let app = app();
        let main = window(&app, WINDOW);
        assert!(
            app.webview_windows().contains_key(WINDOW),
            "before the artifact"
        );
        main.as_ref()
            .window()
            .add_child(
                tauri::webview::WebviewBuilder::new(
                    crate::artifacts::label(1),
                    tauri::WebviewUrl::default(),
                ),
                tauri::LogicalPosition::new(0, 0),
                tauri::LogicalSize::new(10, 10),
            )
            .expect("an artifact's webview");

        assert!(!app.webview_windows().contains_key(WINDOW));
        assert!(app.get_webview_window(WINDOW).is_none());
        let own = app.get_webview(WINDOW).expect("the window's own webview");
        assert_eq!(own.window().label(), own.label());
    }
}
