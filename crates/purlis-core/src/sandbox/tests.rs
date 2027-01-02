// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The sandbox policy (ADR 0067): what a plane may say, and nothing it may not. Every expected
//! answer is written out.

use super::*;

fn said(text: &str) -> Said {
    Plane::of(Some(text)).said()
}

fn default_policy() -> Option<Policy> {
    Some(Policy {
        egress: vec![Preset::ModelProviders, Preset::Forge, Preset::Toolchains],
        hosts: vec![],
        certificate_checks: true,
        personas: Default::default(),
        own_terminal_only: false,
        compile_cache: Default::default(),
    })
}

// -------------------------------------------------------------------------------------
// The schema: `[sandbox]` in `charter.toml`
// -------------------------------------------------------------------------------------

#[test]
fn a_plane_that_says_nothing_runs_its_chats_as_it_always_has() {
    let said = said("schema = 1\n");
    assert_eq!(said.policy, None);
    assert!(said.refused.is_empty(), "{:?}", said.refused);
}

#[test]
fn a_plane_that_turns_the_sandbox_on_gets_the_default_egress() {
    let said = said("[sandbox]\nmode = \"on\"\n");
    assert_eq!(said.policy, default_policy());
    assert!(said.refused.is_empty(), "{:?}", said.refused);
}

#[test]
fn a_plane_s_off_is_the_team_s_and_its_hosts_still_hold_for_a_full_sandbox() {
    // #2071 PR C (the operator's ruling of 2026-10-15): `mode = "off"` turns the sandbox off
    // for the team, reaching each person only on their Accept (`team::team_off`). Its policy
    // is still read, for a person who keeps the full sandbox.
    let said = said("[sandbox]\nmode = \"off\"\n");
    assert_eq!(said.policy, default_policy());
    assert!(said.refused.is_empty(), "{:?}", said.refused);
}

#[test]
fn off_under_a_never_policy_is_refused_naming_the_policy_and_leaves_the_sandbox_on() {
    let said = said("[sandbox]\nmode = \"off\"\npolicy = \"never\"\n");
    assert_eq!(said.policy, default_policy());
    assert_eq!(said.refused, [Refusal::ModeOff]);
    assert_eq!(
        said.refused[0].to_string(),
        "sandbox.mode in charter.toml cannot be \"off\": the project's sandbox.policy is \
         \"never\", so nobody turns the sandbox off; so the sandbox is on"
    );
}

#[test]
fn a_policy_that_is_not_never_or_local_is_refused_and_read_as_never() {
    let said = said("[sandbox]\nmode = \"on\"\npolicy = \"team-off\"\n");
    assert_eq!(said.refused, [Refusal::PolicyUnknown]);
    assert_eq!(
        said.refused[0].to_string(),
        "sandbox.policy in charter.toml is not \"never\" or \"local\", so it is read as \
         \"never\": nobody turns the sandbox down until it says one"
    );
}

#[test]
fn a_mistyped_mode_turns_the_sandbox_on_rather_than_leaving_it_off() {
    for mode in ["\"onn\"", "\"On\"", "true", "0"] {
        let said = said(&format!("[sandbox]\nmode = {mode}\n"));
        assert_eq!(said.policy, default_policy(), "{mode}");
        assert_eq!(said.refused, [Refusal::ModeUnknown], "{mode}");
    }
}

#[test]
fn a_sandbox_that_is_not_a_table_turns_it_on() {
    let said = said("sandbox = \"off\"\n");
    assert_eq!(said.policy, default_policy());
    assert_eq!(said.refused, [Refusal::NotATable]);
}

#[test]
fn a_plane_names_its_egress_by_preset_and_an_unknown_preset_is_refused() {
    let said = said("[sandbox]\nmode = \"on\"\negress = [\"forge\", \"everywhere\"]\n");
    assert_eq!(
        said.policy,
        Some(Policy {
            egress: vec![Preset::Forge],
            hosts: vec![],
            certificate_checks: true,
            personas: Default::default(),
            own_terminal_only: false,
            compile_cache: Default::default(),
        })
    );
    assert_eq!(
        said.refused
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>(),
        [
            "sandbox.egress in charter.toml names \"everywhere\", which is not a preset — one of: \
          model-providers, forge, toolchains"
        ]
    );
}

#[test]
fn an_empty_egress_list_is_the_strictest_answer_and_is_kept() {
    let said = said("[sandbox]\nmode = \"on\"\negress = []\n");
    assert_eq!(
        said.policy,
        Some(Policy {
            egress: vec![],
            hosts: vec![],
            certificate_checks: true,
            personas: Default::default(),
            own_terminal_only: false,
            compile_cache: Default::default(),
        })
    );
}

#[test]
fn a_key_the_schema_does_not_have_is_refused() {
    let said = said("[sandbox]\nmode = \"on\"\nwritable = [\"/\"]\n");
    assert_eq!(said.refused, [Refusal::UnknownKey("writable".to_owned())]);
    assert!(said.policy.is_some());
}

#[test]
fn this_machine_s_file_holds_its_own_hosts_and_never_the_mode() {
    let off = "[sandbox]\nmode = \"off\"\n";
    assert_eq!(refusals(off, "charter.toml").len(), 0);
    assert_eq!(
        refusals(off, "charter.local.toml"),
        [
            "sandbox.mode in charter.local.toml is not read — this machine's [sandbox] holds hosts \
             and your own level (level, personas), and nothing else. The project's mode and \
             presets are the project's, in charter.toml."
        ]
    );
    let mine = "[sandbox]\nhosts = [\"10.100.39.145:6443\"]\n";
    assert_eq!(refusals(mine, "charter.local.toml"), Vec::<String>::new());
    let bad = "[sandbox]\nhosts = [\"127.0.0.1\"]\n";
    let said = refusals(bad, "charter.local.toml");
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(
        said[0].starts_with(
            "sandbox.hosts in charter.local.toml names \"127.0.0.1\", which no chat is let reach: \
             127.0.0.1 is this machine."
        ),
        "{said:?}"
    );
    // Any other file says nothing about the sandbox.
    assert_eq!(refusals(off, "workspace.json"), Vec::<String>::new());
}

#[test]
fn a_project_names_its_own_hosts_and_a_host_that_is_not_one_is_refused_and_dropped() {
    let said = said(
        "[sandbox]\nmode = \"on\"\nhosts = [\"10.100.39.145:6443\", \"*.internal.example\", \
         \"https://x.example/\", 7]\n",
    );
    assert_eq!(
        said.policy.expect("on").hosts,
        [
            hosts::Host::parse("10.100.39.145:6443").unwrap(),
            hosts::Host::parse("*.internal.example").unwrap(),
        ]
    );
    let refused: Vec<String> = said.refused.iter().map(ToString::to_string).collect();
    assert_eq!(
        refused,
        [
            "sandbox.hosts in charter.toml names \"https://x.example/\", which no chat is let \
             reach: That is a URL. Type its host alone, such as x.example, without the scheme or \
             a path.",
            "sandbox.hosts in charter.toml names 7, which no chat is let reach: A host is written \
             as text in quotes.",
        ]
    );
}

#[test]
fn hosts_that_are_not_a_list_grant_nothing() {
    let said = said("[sandbox]\nmode = \"on\"\nhosts = \"10.0.0.5\"\n");
    assert_eq!(said.refused, [Refusal::HostsNotAList]);
    assert_eq!(said.policy.expect("on").hosts, []);
}

// -------------------------------------------------------------------------------------
// The denial classes (ADR 0067 §5): each one on its own, and none a plane can remove
// -------------------------------------------------------------------------------------

/// A plane on a machine whose home is `/nonexistent-home/op`, with `vaults` as its committed registry.
fn denied_with(vaults: Option<&str>, os: Os) -> (tempfile::TempDir, Denied) {
    let plane = tempfile::tempdir().expect("a plane");
    if let Some(vaults) = vaults {
        std::fs::write(plane.path().join("vaults.json"), vaults).expect("the registry");
    }
    let denied = Denied::of(plane.path(), &machine(os));
    (plane, denied)
}

fn paths(denied: &Denied, class: Class, access: Access) -> Vec<std::path::PathBuf> {
    denied
        .paths
        .iter()
        .filter(|it| it.class == class && it.access == access)
        .map(|it| it.path.clone())
        .collect()
}

#[test]
fn the_six_classes_are_the_adrs_six() {
    assert_eq!(
        Class::ALL.map(Class::word),
        [
            "vaults",
            "integrity",
            "human-powers",
            "runner-internals",
            "later-code",
            "credentials"
        ]
    );
}

#[test]
fn a_chat_never_reads_or_writes_a_vaults_storage() {
    let (plane, denied) = denied_with(
        Some(
            r#"{"vaults": {"dev": {"provider": "plain-file", "config": {"file": "secrets/dev.json"}}}}"#,
        ),
        Os::Linux,
    );
    let root = plane.path();
    assert_eq!(
        paths(&denied, Class::Vaults, Access::ReadWrite),
        [
            root.join(".charter/vaults"),
            root.join(".charter/fingerprint.key"),
            root.join(".charter/vault-links.json"),
            // Every spelling of the state folder, there or not.
            root.join(".purlis/vaults"),
            root.join(".purlis/fingerprint.key"),
            root.join(".purlis/vault-links.json"),
            root.join("secrets/dev.json"),
            std::path::PathBuf::from("/nonexistent-home/op/.config/op"),
            std::path::PathBuf::from("/nonexistent-home/op/.op"),
            std::path::PathBuf::from("/nonexistent-home/op/.vault-token"),
        ]
    );
}

#[test]
fn a_sandboxed_chat_may_read_and_run_charters_git_hooks_and_never_rewrite_them() {
    // SQ-16, ADR 0074: git treats a hook it cannot read or run as absent and commits unscanned,
    // so nothing a chat is denied may cover the directory. The directory is the app's data
    // directory on macOS (Tauri's, under the bundle's identifier) — outside the chat's own
    // directory, which is all Claude Code's sandbox lets a command write — so a chat reads and
    // runs it and cannot rewrite it.
    let (_plane, denied) = denied_with(None, Os::MacOs);
    let hooks = std::path::PathBuf::from(
        "/nonexistent-home/op/Library/Application Support/dev.charter.app/git-hooks",
    );
    for denial in &denied.paths {
        assert!(
            denial.access == Access::Write || !hooks.starts_with(&denial.path),
            "{} is denied to a chat's reads and holds purlis's git hooks",
            denial.path.display()
        );
    }
    let settings = claude::settings(&compiled(denied, Os::MacOs)).expect("compiles");
    let deny_read = &settings.sandbox["filesystem"]["denyRead"];
    for denied in deny_read.as_array().expect("a list") {
        let denied = std::path::Path::new(denied.as_str().expect("a path"));
        assert!(!hooks.starts_with(denied), "{deny_read}");
    }
}

#[test]
fn a_chat_may_read_the_registry_that_names_vaults_but_never_rewrite_it() {
    let (plane, denied) = denied_with(None, Os::Linux);
    let root = plane.path();
    assert_eq!(
        paths(&denied, Class::Vaults, Access::Write),
        [root.join("vaults.json"), root.join(".charter/vaults.json")]
    );
}

#[test]
fn a_keyring_vault_is_denied_as_the_operating_systems_credential_service() {
    let (_plane, denied) = denied_with(
        Some(r#"{"vaults": {"dev": {"provider": "keyring"}}}"#),
        Os::MacOs,
    );
    assert_eq!(denied.services, [Service::CredentialStore]);
}

#[test]
fn a_plane_with_no_keyring_vault_asks_nothing_of_the_credential_service() {
    let (_plane, denied) = denied_with(
        Some(r#"{"vaults": {"dev": {"provider": "plain-file", "config": {"file": "d.json"}}}}"#),
        Os::MacOs,
    );
    assert_eq!(denied.services, []);
}

#[test]
fn a_registry_charter_cannot_read_is_taken_to_hold_a_keyring_vault() {
    // Fail closed: a corrupt registry could be hiding the default provider.
    let (_plane, denied) = denied_with(Some("not json"), Os::MacOs);
    assert_eq!(denied.services, [Service::CredentialStore]);
}

#[test]
fn a_chat_never_writes_charters_integrity_state() {
    // Under both names of the state folder (RN-2a): the purlis one is read when it is there, so
    // a chat that could make `.purlis/app` would be writing the records charter reads next.
    let (plane, denied) = denied_with(None, Os::Linux);
    let mut held = vec![
        plane.path().join(".purlis/app"),
        // Every chat's theme drafts (#2332): only the app writes one, for the chat that asks.
        plane.path().join(".purlis/theme-drafts"),
        // A skill delete's kept skills and running deletes' notes (SK-7, SK-35).
        plane.path().join(".purlis/skills-deleted"),
        plane.path().join(".purlis/skills-deleting"),
        plane.path().join(".purlis/harness-profiles-launched.json"),
        plane
            .path()
            .join(".purlis/harness-declarations-approved.json"),
        plane.path().join(".purlis/mcp-approved.json"),
        // Every chat's settings file (SK-9).
        plane.path().join(".purlis/chat-settings"),
        // The copy of what a move sets aside (#11266).
        plane.path().join(".purlis/set-aside.json"),
        plane.path().join(".charter/app"),
        plane.path().join(".charter/theme-drafts"),
        // A skill delete's kept skills and running deletes' notes (SK-7, SK-35).
        plane.path().join(".charter/skills-deleted"),
        plane.path().join(".charter/skills-deleting"),
        plane.path().join(".charter/harness-profiles-launched.json"),
        plane
            .path()
            .join(".charter/harness-declarations-approved.json"),
        plane.path().join(".charter/mcp-approved.json"),
        plane.path().join(".charter/chat-settings"),
        // The copy of what a move sets aside (#11266).
        plane.path().join(".charter/set-aside.json"),
        // Neither folder is there yet, so neither is the chat's to make (D-RN2a-7).
        plane.path().join(".purlis"),
        plane.path().join(".charter"),
        // The folder chats' servers listen in (#2019).
        door::root_in(None),
    ];
    // The app's own state of every project (#3718), and the folders that hold it: the app-state
    // folder is held twice, below it and itself (`app_state_held`).
    for data in Homes::data_homes(&machine(Os::Linux)) {
        let app_state = data.join(crate::appstate::DIR);
        held.extend([app_state.clone(), app_state, data]);
    }
    // The Skill studio's records (SK-9, SK-16, SK-58, SK-59), under both names.
    for state in [".purlis", ".charter"] {
        held.extend(SKILL_STUDIO_RECORDS.map(|record| plane.path().join(state).join(record)));
    }
    assert_eq!(paths(&denied, Class::Integrity, Access::Write), held);
    // Every report a chat is handed: the app's alone to write, and to read (#10619).
    let neither = paths(&denied, Class::Integrity, Access::ReadWrite);
    for state in [".purlis", ".charter"] {
        let reports = plane.path().join(state).join("handbacks");
        assert!(neither.contains(&reports), "{neither:?}");
    }
}

/// #1458: the persona MCP approvals are read where `$PURLIS_HOME` puts the state folder, so
/// they are held there too.
#[test]
fn the_persona_mcp_approvals_are_held_where_purlis_home_puts_them() {
    let plane = tempfile::tempdir().expect("a plane");
    let machine = Machine {
        env: crate::secrets::Env::of(&[("PURLIS_HOME", "/srv/purlis-state")]),
        // Not under `/home`: on macOS that is an autofs mount, where every name that is not there
        // costs a trip to the automounter, and a start resolves hundreds of them (T1-46).
        home: Some(std::path::PathBuf::from("/nonexistent-home/op")),
        os: Os::Linux,
    };
    let denied = Denied::of(plane.path(), &machine);
    assert!(
        paths(&denied, Class::Integrity, Access::Write).contains(&std::path::PathBuf::from(
            "/srv/purlis-state/mcp-approved.json"
        )),
        "{:?}",
        denied.paths
    );
    // And the theme drafts the app writes there (#2332).
    assert!(
        paths(&denied, Class::Integrity, Access::Write)
            .contains(&std::path::PathBuf::from("/srv/purlis-state/theme-drafts")),
        "{:?}",
        denied.paths
    );
    // And every chat's settings file a start writes there (SK-9).
    assert!(
        paths(&denied, Class::Integrity, Access::Write)
            .contains(&std::path::PathBuf::from("/srv/purlis-state/chat-settings")),
        "{:?}",
        denied.paths
    );
    // And what skill deletes keep there (SK-7, SK-35), and the Skill studio's records.
    for kept in ["skills-deleted", "skills-deleting"]
        .into_iter()
        .chain(SKILL_STUDIO_RECORDS)
    {
        assert!(
            paths(&denied, Class::Integrity, Access::Write)
                .contains(&std::path::Path::new("/srv/purlis-state").join(kept)),
            "{kept}: {:?}",
            denied.paths
        );
    }
}

#[test]
fn a_chat_cannot_plant_a_purlis_state_folder_beside_charters() {
    // D-RN2a-7: a `.purlis/` made beside `.charter/` must not be the chat's to make. The one
    // that is there is not denied whole: the rows for what is inside it hold.
    let plane = tempfile::tempdir().expect("a plane");
    std::fs::create_dir(plane.path().join(".charter")).unwrap();
    let denied = Denied::of(plane.path(), &machine(Os::Linux));
    let write = paths(&denied, Class::Integrity, Access::Write);
    assert!(write.contains(&plane.path().join(".purlis")), "{write:?}");
    // The one there is held as an entry alone, never with what is below it.
    let charter = plane.path().join(".charter");
    assert!(
        denied
            .paths
            .iter()
            .filter(|it| it.path == charter)
            .all(|it| it.reach == Reach::Itself),
        "{:?}",
        denied.paths
    );
}

#[test]
fn a_state_folder_name_held_by_a_file_or_a_link_is_still_not_the_chats_to_make() {
    // "Is not a directory", not "is absent": a committed file or a link named `.purlis` would
    // otherwise be one `rm` away from a folder the chat fills.
    let plane = tempfile::tempdir().expect("a plane");
    std::fs::create_dir(plane.path().join(".charter")).unwrap();
    std::fs::write(plane.path().join(".purlis"), "").unwrap();
    let denied = Denied::of(plane.path(), &machine(Os::Linux));
    let write = paths(&denied, Class::Integrity, Access::Write);
    assert!(write.contains(&plane.path().join(".purlis")), "{write:?}");

    std::fs::remove_file(plane.path().join(".purlis")).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(plane.path().join(".charter"), plane.path().join(".purlis"))
        .unwrap();
    let denied = Denied::of(plane.path(), &machine(Os::Linux));
    let write = paths(&denied, Class::Integrity, Access::Write);
    assert!(write.contains(&plane.path().join(".purlis")), "{write:?}");
}

/// Both names of the committed manifest and of the machine's local one.
const MANIFEST_NAMES: [&str; 4] = [
    "charter.toml",
    "purlis.toml",
    "charter.local.toml",
    "purlis.local.toml",
];

#[test]
fn no_manifest_is_held_by_name_at_any_depth() {
    // ADR 0067 §5 as amended on 2026-10-06: held only where it could change a chat's
    // sandbox, so a clone's fixtures and a temp folder may carry one.
    for name in MANIFEST_NAMES {
        assert!(
            !PLANTED.iter().any(|planted| planted.path == name),
            "{name}"
        );
    }
}

#[test]
fn the_project_roots_manifests_are_denied_under_every_name_whatever_the_chats_folder() {
    let plane = tempfile::tempdir().expect("a plane");
    let denied = Denied::of(plane.path(), &machine(Os::Linux));
    for name in MANIFEST_NAMES {
        let want = plane.path().join(name);
        assert!(
            denied.paths.iter().any(|it| it.path == want
                && it.class == Class::LaterCode
                && it.access == Access::Write),
            "{name}: {:?}",
            denied.paths
        );
    }
}

/// The second acceptance line of #667, as V22a words it: a chat cannot write another chat's
/// spool. A sandboxed chat neither reads nor writes any chat's, its own included, nor the keys
/// that check them: the hooks of the harnesses charter sandboxes run outside the sandbox their
/// tools run in (ADR 0068 §6, V63).
///
/// #980: asserted in what every compiler starts from **and** in each harness's compiled form,
/// on both systems: Claude Code's own sandbox and file-tool denials, and purlis's wrap that
/// holds a Codex or opencode chat with its Seatbelt profile. On Linux neither wrap compiles,
/// so no such chat is started (fail closed) and there is no form of theirs to hold a spool.
/// The hook channel's per-user fallback directory is #951's: `claude_tests` and `seatbelt_tests`
/// hold it for each harness.
///
/// #3822: the keys a chat's hook is armed with are among them (`spool/armed/<chat>`), under
/// every spelling of the state folder: a Claude Code chat's Bash sandbox and its Read and Edit
/// tools are each denied them, while its hooks, outside that sandbox, read them.
#[cfg(unix)]
#[test]
fn a_chat_never_reads_or_writes_any_chats_hook_spool_or_its_keys() {
    for os in [Os::MacOs, Os::Linux] {
        let (plane, denied) = denied_with(None, os);
        let files: Vec<std::path::PathBuf> = [".charter", ".purlis"]
            .iter()
            .flat_map(|state| {
                let spool = crate::hookwire::spool::dir_for(
                    &plane.path().join(state).join("app/hooks.sock"),
                );
                [
                    spool.join("6").join("0123456789abcdef.1.json"),
                    spool.join("6.jsonl"),
                    spool.join(crate::hookwire::spool::KEYS),
                    spool.join(crate::hookwire::armed::DIR).join("6"),
                ]
            })
            .collect();
        let under = |held: &[std::path::PathBuf], file: &std::path::Path| {
            held.iter().any(|folder| file.starts_with(folder))
        };

        // What every compiler starts from.
        let held = paths(&denied, Class::Integrity, Access::ReadWrite);
        for file in &files {
            assert!(
                under(&held, file),
                "{os:?}: {} is not under {held:?}",
                file.display()
            );
        }

        // Claude Code: its own sandbox's read and write denials, and its file tools'. Its
        // hooks run outside that sandbox.
        let settings = claude::settings(&compiled(denied.clone(), os)).expect("compiles");
        let listed = |key: &str| -> Vec<std::path::PathBuf> {
            settings.sandbox["filesystem"][key]
                .as_array()
                .expect("a list")
                .iter()
                .filter_map(|path| path.as_str().map(std::path::PathBuf::from))
                .collect()
        };
        for file in &files {
            // As the kernel names it, which is what the compiler hands the harness.
            let named = super::real(file);
            assert!(under(&listed("denyRead"), &named), "{os:?}: {named:?}");
            assert!(under(&listed("denyWrite"), &named), "{os:?}: {named:?}");
            assert!(
                settings.keeps("Read", &named),
                "{os:?}: {named:?}: {:?}",
                settings.deny
            );
            assert!(
                settings.keeps("Edit", &named),
                "{os:?}: {named:?}: {:?}",
                settings.deny
            );
        }

        // Codex and opencode run inside purlis's own wrap, on macOS and on Linux (#1040).
        let codex = codex::wrap(&compiled(denied.clone(), os));
        let opencode = applied_for(
            Harness::Opencode,
            &policy_of(&[], false),
            &Plane::of(None),
            plane.path(),
            &machine(os),
        );
        let read_write = |denied: &[Denial]| -> Vec<std::path::PathBuf> {
            denied
                .iter()
                .filter(|it| it.access == Access::ReadWrite)
                .map(|it| it.path.clone())
                .collect()
        };
        let codex = codex.expect("compiles");
        let applied = opencode.expect("compiles");
        let Form::Opencode(wrap) = applied.form() else {
            panic!("compiled for opencode");
        };
        let held_codex = read_write(&codex.denied);
        for file in &files {
            assert!(under(&held_codex, file), "codex: {}", file.display());
            assert!(
                under(&read_write(&wrap.denied), file),
                "opencode: {}",
                file.display()
            );
        }

        // And the Seatbelt profile the wrap runs them under says so, under both firmlink
        // names of the folder that holds each spool.
        let profile = seatbelt::profile(
            &codex.denied,
            &seatbelt::Own::default(),
            &plane.path().join("workspaces/alpha"),
            std::path::Path::new("/private/tmp/chat"),
            &[4040],
            None,
        )
        .expect("a profile");
        for file in &files {
            let folder = held_codex
                .iter()
                .find(|folder| file.starts_with(folder))
                .expect("held above");
            for rule in held_rules(folder, Access::ReadWrite, os == Os::MacOs) {
                assert!(profile.contains(&rule), "{rule} missing:\n{profile}");
            }
        }
    }
}

/// #1452, D-1452-11: the dispatch records hold briefs and reports, and a chat running as one
/// persona reads none written for another. Denied for reading and writing, under both names of
/// the state folder, in what every harness is compiled.
#[test]
fn every_harness_denies_a_chat_reading_or_writing_the_dispatch_records() {
    let (plane, denied) = denied_with(None, Os::MacOs);
    let stores: Vec<std::path::PathBuf> = [".charter", ".purlis"]
        .iter()
        .map(|state| plane.path().join(state).join("app").join("dispatches"))
        .collect();
    let held = paths(&denied, Class::Integrity, Access::ReadWrite);
    for store in &stores {
        assert!(held.contains(store), "{} not in {held:?}", store.display());
    }

    // Claude Code: its own sandbox's read and write denials, and its file tools'.
    let settings = claude::settings(&compiled(denied.clone(), Os::MacOs)).expect("compiles");
    let listed = |key: &str| -> Vec<String> {
        settings.sandbox["filesystem"][key]
            .as_array()
            .expect("a list")
            .iter()
            .filter_map(|path| path.as_str().map(str::to_owned))
            .collect()
    };
    for store in &stores {
        // As the kernel names it, which is what the compiler hands the harness.
        let named = super::real(store).display().to_string();
        assert!(listed("denyRead").contains(&named), "{named}");
        assert!(listed("denyWrite").contains(&named), "{named}");
        assert!(
            settings.keeps("Read", &named),
            "{named}: {:?}",
            settings.deny
        );
    }

    // Codex and opencode: purlis's own wrap, whose profile denies both.
    let codex = codex::wrap(&compiled(denied.clone(), Os::MacOs)).expect("compiles");
    for store in &stores {
        assert!(
            codex
                .denied
                .iter()
                .any(|it| it.path == *store && it.access == Access::ReadWrite),
            "{}: {:?}",
            store.display(),
            codex.denied
        );
    }
    let cwd = plane.path().join("workspaces/alpha");
    let profile = seatbelt::profile(
        &denied.paths,
        &seatbelt::Own::default(),
        &cwd,
        std::path::Path::new("/private/tmp/chat"),
        &[4040],
        None,
    )
    .expect("a profile");
    for store in &stores {
        for rule in held_rules(store, Access::ReadWrite, true) {
            assert!(profile.contains(&rule), "{rule} missing:\n{profile}");
        }
    }
}

/// ADR 0128, amended 2026-11-24: the forge repos' object caches are in the data home, and a held
/// push's base is read through them as an alternate. A chat that wrote one could plant an object a
/// push is then read against, and one that read one would read what the person's credential
/// fetched. Denied for reading and writing, in what every harness is compiled, on both systems.
#[test]
fn every_harness_denies_a_chat_reading_or_writing_the_forge_object_caches() {
    every_harness_denies_reading_and_writing(crate::forgewire::object_cache_root);
}

/// FW-7 (#735, #9308's review): the item cache holds what the person's credential read of each
/// repo's issues, a private repo's included, and the Work view draws it as the forge's. A chat
/// that read it would learn a private repo's items; one that wrote it would plant an item the
/// window shows. Denied for reading and writing, in what every harness is compiled, on both
/// systems, before the app's first fill writes it.
#[test]
fn every_harness_denies_a_chat_reading_or_writing_the_forge_item_cache() {
    every_harness_denies_reading_and_writing(crate::work::cache::root);
}

/// G7 (#7207): the person's acceptances of a repo's lock are the person's decision that a way
/// past the lock may stand, and the lock cache is what the window draws as each repo's lock. A
/// chat that wrote either could accept a gap for the person or show a repo locked that is not;
/// one that read either would learn which ways past the lock the person left open. Both are held
/// from every chat, reading and writing, in what every harness is compiled, on both systems.
/// G12b (#7208, #9506): so is the day each repo's lock warning was seen. A chat that wrote it could
/// keep the person from being warned; one that read it would learn which repos are open.
#[test]
fn a_lock_acceptance_never_reaches_a_chat() {
    every_harness_denies_reading_and_writing(crate::forge::lock::accepted::root);
    every_harness_denies_reading_and_writing(crate::forge::lock::cache::root);
    every_harness_denies_reading_and_writing(crate::forge::lock::warned::root);
}

/// #9491: the requests that wait in a merge queue are what a chat's retarget is refused by. A
/// chat that wrote the list could take its own request off it and move its base while it is
/// queued. Held from every chat, reading and writing, in every harness, on both systems.
#[test]
fn every_harness_denies_a_chat_reading_or_writing_the_requests_in_a_merge_queue() {
    every_harness_denies_reading_and_writing(crate::mergequeued::root);
}

/// #10390: what the app remembers of the values it read masks what a phone is shown. Held from
/// every chat, reading and writing, in every harness, on both systems.
#[test]
fn every_harness_denies_a_chat_reading_or_writing_what_the_masks_remember() {
    every_harness_denies_reading_and_writing(crate::secrets::seen::root);
}

/// #10507: after a restart, the kept push asks are what the person's Allow is honoured for. A chat
/// that wrote the list could make up an ask, or take its own Keep blocked off it; one that read it
/// would learn what other chats asked for. Held from every chat, reading and writing, in every
/// harness, on both systems.
#[test]
fn every_harness_denies_a_chat_reading_or_writing_the_push_asks() {
    every_harness_denies_reading_and_writing(crate::pushasks::root);
}

/// #9505 (#9512's review): a note of what a start wrote is what lets a change go with its
/// branch. A chat that wrote one could have a person's change deleted; one that read them would
/// learn which changes are a start's. Held from every chat, reading and writing, on both systems.
#[test]
fn a_start_s_note_never_reaches_a_chat() {
    every_harness_denies_reading_and_writing(crate::change::started::root);
}

/// #9354 (ADR 0078 and ADR 0067, as amended 2026-12-15): the runner's code store holds what an
/// ended send brought and the forge's quarantine repositories, from which a project's clone is
/// built. A chat that wrote either would choose what a clone holds; one that read the quarantine
/// would read what a forge credential fetched. Held from every chat, reading and writing, in every
/// harness, on both systems, the store and everything below it, before it is made.
#[test]
fn the_runners_code_store_never_reaches_a_chat() {
    every_harness_denies_reading_and_writing(crate::codelink::store::root);
    for os in [Os::MacOs, Os::Linux] {
        let (_plane, denied) = denied_with(None, os);
        let store = crate::codelink::store::root(&machine(os)).expect("a data home");
        assert!(!store.exists(), "held before it is made");
        let held = denied
            .paths
            .iter()
            .find(|denial| denial.path == store)
            .expect("the store is held");
        assert_eq!(
            (held.class, held.access, held.reach),
            (Class::Integrity, Access::ReadWrite, Reach::AndBelow),
            "{os:?}"
        );
        assert_eq!(
            held.any_case,
            os == Os::MacOs,
            "every spelling where the disk folds case"
        );
    }
}

/// #9356 (ADR 0067, as amended 2026-12-16), R-077: the bundles the desktop keeps are held from
/// every chat, reading and writing, before the folder is made.
#[test]
fn the_desktops_kept_bundles_never_reach_a_chat() {
    every_harness_denies_reading_and_writing(crate::codelink::kept::root);
    for os in [Os::MacOs, Os::Linux] {
        let kept = crate::codelink::kept::root(&machine(os)).expect("a data folder");
        assert!(!kept.exists(), "held before it is made");
    }
}

/// The folder `root_on` names on a machine is held from every chat, reading and writing: in the
/// list, in each harness's settings and the file tools' own denial, and in the seatbelt profile.
fn every_harness_denies_reading_and_writing(
    root_on: fn(&crate::sandbox::Machine) -> Option<std::path::PathBuf>,
) {
    for os in [Os::MacOs, Os::Linux] {
        let (_plane, denied) = denied_with(None, os);
        let machine = machine(os);
        let cache = root_on(&machine).expect("a data home");
        let held = paths(&denied, Class::Integrity, Access::ReadWrite);
        assert!(held.contains(&cache), "{} not in {held:?}", cache.display());

        let settings = claude::settings(&compiled(denied.clone(), os)).expect("compiles");
        let listed = |key: &str| -> Vec<String> {
            settings.sandbox["filesystem"][key]
                .as_array()
                .expect("a list")
                .iter()
                .filter_map(|path| path.as_str().map(str::to_owned))
                .collect()
        };
        let named = super::real(&cache).display().to_string();
        assert!(listed("denyRead").contains(&named), "{os:?}: {named}");
        assert!(listed("denyWrite").contains(&named), "{os:?}: {named}");
        // The file tools' own denial.
        assert!(
            settings.keeps("Read", &named),
            "{os:?}: {named}: {:?}",
            settings.deny
        );

        // Codex and opencode: purlis's own wrap denies both.
        let codex = codex::wrap(&compiled(denied.clone(), os)).expect("compiles");
        assert!(
            codex
                .denied
                .iter()
                .any(|it| it.path == cache && it.access == Access::ReadWrite),
            "{os:?}: {}: {:?}",
            cache.display(),
            codex.denied
        );

        if os == Os::MacOs {
            let cwd = std::path::Path::new("/Users/someone/work");
            let profile = seatbelt::profile(
                &denied.paths,
                &seatbelt::Own::default(),
                cwd,
                std::path::Path::new("/private/tmp/chat"),
                &[4040],
                None,
            )
            .expect("a profile");
            for rule in held_rules(&cache, Access::ReadWrite, true) {
                assert!(profile.contains(&rule), "{rule} missing:\n{profile}");
            }
        }
    }
}

/// What decides what a person is told of a chat's folders ([`super::arrived`]) is no chat's to
/// write, its own or another's, under both names of the state folder, for every harness.
#[test]
fn every_harness_denies_a_chat_writing_the_record_of_what_appeared_in_its_folders() {
    for os in [Os::MacOs, Os::Linux] {
        let (plane, denied) = denied_with(None, os);
        // Nor reading: a chat that could open the folder could hold its lock.
        let read_and_written = paths(&denied, Class::Integrity, Access::ReadWrite);
        assert!(read_and_written.contains(&super::arrived::dir(plane.path())));
        let stores: Vec<std::path::PathBuf> = [".charter", ".purlis"]
            .iter()
            .map(|state| {
                plane
                    .path()
                    .join(state)
                    .join("app")
                    .join(super::arrived::DIR)
            })
            .collect();
        assert!(stores.contains(&super::arrived::dir(plane.path())));
        let under = |held: &[std::path::PathBuf], file: &std::path::Path| {
            held.iter().any(|folder| file.starts_with(folder))
        };
        let writes = |it: &Denial| matches!(it.access, Access::Write | Access::ReadWrite);
        let held: Vec<std::path::PathBuf> = denied
            .paths
            .iter()
            .filter(|it| it.class == Class::Integrity && writes(it))
            .map(|it| it.path.clone())
            .collect();
        for store in &stores {
            assert!(under(&held, store), "{os:?}: {}", store.display());
        }
        let settings = claude::settings(&compiled(denied.clone(), os)).expect("compiles");
        let denied_writes: Vec<std::path::PathBuf> = settings.sandbox["filesystem"]["denyWrite"]
            .as_array()
            .expect("a list")
            .iter()
            .filter_map(|path| path.as_str().map(std::path::PathBuf::from))
            .collect();
        for store in &stores {
            let named = super::real(store.parent().expect("a folder")).join(super::arrived::DIR);
            assert!(under(&denied_writes, &named), "{os:?}: {named:?}");
        }
        let Ok(codex) = codex::wrap(&compiled(denied.clone(), os)) else {
            assert_eq!(os, Os::Linux, "codex compiles on macOS");
            continue;
        };
        let held: Vec<std::path::PathBuf> = codex
            .denied
            .iter()
            .filter(|it| writes(it))
            .map(|it| it.path.clone())
            .collect();
        for store in &stores {
            assert!(under(&held, store), "codex: {}", store.display());
        }
        let opencode = opencode::wrap(&compiled(denied.clone(), os)).expect("compiles");
        let held: Vec<std::path::PathBuf> = opencode
            .denied
            .iter()
            .filter(|it| writes(it))
            .map(|it| it.path.clone())
            .collect();
        for store in &stores {
            assert!(under(&held, store), "opencode: {}", store.display());
        }
    }
}

/// #1457, D-1452-12: what a chat's harness said its session cost is the figure purlis shows a
/// dispatch's cost and a session's tokens from, so no sandboxed chat may write it, its own or
/// another's. It is
/// kept in the app's own folder of the state ([`crate::usage::spend_dir`]), which every harness
/// is compiled to deny a chat writing, under both names of the state folder, on both systems.
#[test]
fn every_harness_denies_a_chat_writing_what_its_harness_said_it_cost() {
    for os in [Os::MacOs, Os::Linux] {
        let (plane, denied) = denied_with(None, os);
        let stores: Vec<std::path::PathBuf> = [".charter", ".purlis"]
            .iter()
            .map(|state| {
                plane
                    .path()
                    .join(state)
                    .join("app")
                    .join(crate::usage::SPEND_DIR_NAME)
            })
            .collect();
        // The folder the figures are written to is one of them.
        assert!(stores.contains(&crate::usage::spend_dir(plane.path())));
        let writes = |it: &Denial| matches!(it.access, Access::Write | Access::ReadWrite);
        let under = |held: &[std::path::PathBuf], file: &std::path::Path| {
            held.iter().any(|folder| file.starts_with(folder))
        };

        // What every compiler starts from.
        let held: Vec<std::path::PathBuf> = denied
            .paths
            .iter()
            .filter(|it| it.class == Class::Integrity && writes(it))
            .map(|it| it.path.clone())
            .collect();
        for store in &stores {
            assert!(under(&held, store), "{os:?}: {}", store.display());
        }

        // Claude Code: its own sandbox's write denials. Its status line, the one writer, runs
        // outside that sandbox.
        let settings = claude::settings(&compiled(denied.clone(), os)).expect("compiles");
        let denied_writes: Vec<std::path::PathBuf> = settings.sandbox["filesystem"]["denyWrite"]
            .as_array()
            .expect("a list")
            .iter()
            .filter_map(|path| path.as_str().map(std::path::PathBuf::from))
            .collect();
        for store in &stores {
            let named =
                super::real(store.parent().expect("a folder")).join(crate::usage::SPEND_DIR_NAME);
            assert!(under(&denied_writes, &named), "{os:?}: {named:?}");
        }

        // Codex and opencode: purlis's own wrap, which holds their whole harness, so none of
        // theirs writes a figure (and neither reports one today). None compiles on Linux.
        let Ok(codex) = codex::wrap(&compiled(denied.clone(), os)) else {
            assert_eq!(os, Os::Linux, "codex compiles on macOS");
            continue;
        };
        let held: Vec<std::path::PathBuf> = codex
            .denied
            .iter()
            .filter(|it| writes(it))
            .map(|it| it.path.clone())
            .collect();
        for store in &stores {
            assert!(under(&held, store), "codex: {}", store.display());
        }
    }
}

/// #2017: a chat's browser timeline holds the screenshots its agent was given, which are not
/// for a chat running as another persona: no chat reads or writes any, under either name of
/// the state folder, there or not.
#[test]
fn every_harness_denies_a_chat_every_chats_browser_timeline() {
    for os in [Os::MacOs, Os::Linux] {
        let (plane, denied) = denied_with(None, os);
        let held = paths(&denied, Class::Integrity, Access::ReadWrite);
        for state in [".charter", ".purlis"] {
            let shot = plane
                .path()
                .join(state)
                .join(crate::browsertimeline::DIR)
                .join("01JB0000000000000000000000")
                .join("0.png");
            assert!(
                held.iter().any(|folder| shot.starts_with(folder)),
                "{os:?}: {}",
                shot.display()
            );
        }
    }
}

/// #1507: the record of what was refused while nobody was there is in the dispatch store, and
/// is what a standing grant is offered from. **Its own path** is denied for reading and
/// writing in what each harness is compiled, on both systems, under both names of the state
/// folder, **in a project where neither the file nor its folder is there yet**: the denial is
/// compiled from the project's root, not from what a chat finds on the disk.
#[test]
fn every_harness_denies_a_chat_the_record_of_what_was_refused_while_nobody_was_there() {
    for os in [Os::MacOs, Os::Linux] {
        let (plane, denied) = denied_with(None, os);
        let files: Vec<std::path::PathBuf> = [".charter", ".purlis"]
            .iter()
            .map(|state| {
                plane
                    .path()
                    .join(state)
                    .join("app")
                    .join(crate::dispatchrecord::DIR_NAME)
                    .join(crate::dispatchaway::FILE_NAME)
            })
            .collect();
        for file in &files {
            assert!(!file.parent().expect("a folder").exists(), "not made yet");
        }
        // The file the app writes is one of them.
        assert!(files.contains(&crate::dispatchaway::path(plane.path())));
        let under = |held: &[std::path::PathBuf], file: &std::path::Path| {
            held.iter().any(|folder| file.starts_with(folder))
        };

        // What every compiler starts from.
        let held = paths(&denied, Class::Integrity, Access::ReadWrite);
        for file in &files {
            assert!(under(&held, file), "{os:?}: {}", file.display());
        }

        // Claude Code: its own sandbox's read and write denials, and its file tools'.
        let settings = claude::settings(&compiled(denied.clone(), os)).expect("compiles");
        let listed = |key: &str| -> Vec<std::path::PathBuf> {
            settings.sandbox["filesystem"][key]
                .as_array()
                .expect("a list")
                .iter()
                .filter_map(|path| path.as_str().map(std::path::PathBuf::from))
                .collect()
        };
        for file in &files {
            // As the kernel names the folder, which is what the compiler hands the harness.
            let folder = super::real(file.parent().expect("a folder"));
            let named = folder.join(crate::dispatchaway::FILE_NAME);
            assert!(under(&listed("denyRead"), &named), "{os:?}: {named:?}");
            assert!(under(&listed("denyWrite"), &named), "{os:?}: {named:?}");
            assert!(
                settings.keeps("Read", &named),
                "{os:?}: {named:?}: {:?}",
                settings.deny
            );
        }

        // Codex and opencode run inside purlis's own wrap, on macOS and on Linux (#1040).
        let codex = codex::wrap(&compiled(denied.clone(), os));
        let opencode = applied_for(
            Harness::Opencode,
            &policy_of(&[], false),
            &Plane::of(None),
            plane.path(),
            &machine(os),
        );
        let read_write = |denied: &[Denial]| -> Vec<std::path::PathBuf> {
            denied
                .iter()
                .filter(|it| it.access == Access::ReadWrite)
                .map(|it| it.path.clone())
                .collect()
        };
        let codex = read_write(&codex.expect("compiles").denied);
        let applied = opencode.expect("compiles");
        let Form::Opencode(wrap) = applied.form() else {
            panic!("compiled for opencode");
        };
        let opencode = read_write(&wrap.denied);
        for file in &files {
            assert!(under(&codex, file), "codex: {}", file.display());
            assert!(under(&opencode, file), "opencode: {}", file.display());
        }
    }
}

/// #6214: a dispatched task's kept last screen (`chatscreens`) is denied for reading and writing
/// in what each harness is compiled, on both systems, under both names of the state folder, in
/// a project where the store is not there yet: what a task's work showed is the person's to
/// read in the window, never a chat's.
#[test]
fn every_harness_denies_a_chat_the_kept_screens_of_tasks() {
    every_harness_denies_a_chat_the_store(
        crate::chatscreens::DIR_NAME,
        "01K6W0RKER000000000000000B.screen",
        crate::chatscreens::dir,
    );
}

/// #7631: a hibernated chat's kept screen (`hibernatedscreens`) is denied the same way, for
/// reading and for writing, under every harness: what a chat showed is the person's to read in
/// its pane, and a chat that wrote one would choose what a hibernated chat's pane shows.
#[test]
fn every_harness_denies_a_chat_the_kept_screens_of_hibernated_chats() {
    every_harness_denies_a_chat_the_store(
        crate::hibernatedscreens::DIR_NAME,
        "01K6H1BERNATED00000000000B.screen",
        crate::hibernatedscreens::dir,
    );
}

/// #6304: every closed chat's record (`chatrecords`) is denied the same way: its title and who
/// started it are the person's, never a chat's to read or write.
#[test]
fn every_harness_denies_a_chat_the_records_of_closed_chats() {
    every_harness_denies_a_chat_the_store(
        crate::chatrecords::DIR_NAME,
        crate::chatrecords::FILE_NAME,
        crate::chatrecords::dir,
    );
}

/// #10618: the chats a project's home started (`homechats`) are denied the same way: a chat that
/// wrote there would choose what a window takes back, and what it leaves running.
#[test]
fn every_harness_denies_a_chat_the_record_of_the_homes_chats() {
    every_harness_denies_a_chat_the_store(
        crate::chatrecords::DIR_NAME,
        crate::homechats::FILE_NAME,
        crate::chatrecords::dir,
    );
}

/// #6309: the names of what each chat was handed (`secrets::handedto`) are denied the same way:
/// a chat that rewrote its own would choose what its kept screen is masked with after a crash.
#[test]
fn every_harness_denies_a_chat_the_names_of_what_chats_were_handed() {
    every_harness_denies_a_chat_the_store(
        crate::secrets::handedto::DIR_NAME,
        "7.names",
        crate::secrets::handedto::dir,
    );
}

/// The store `dir_name` under the state folder's `app/`, holding `file_name`, which the app
/// writes at `dir_of`, is denied for reading and writing in what each harness is compiled.
fn every_harness_denies_a_chat_the_store(
    dir_name: &str,
    file_name: &str,
    dir_of: fn(&std::path::Path) -> std::path::PathBuf,
) {
    for os in [Os::MacOs, Os::Linux] {
        let (plane, denied) = denied_with(None, os);
        let files: Vec<std::path::PathBuf> = [".charter", ".purlis"]
            .iter()
            .map(|state| {
                plane
                    .path()
                    .join(state)
                    .join("app")
                    .join(dir_name)
                    .join(file_name)
            })
            .collect();
        for file in &files {
            assert!(!file.parent().expect("a folder").exists(), "not made yet");
        }
        // The folder the app writes is one of them.
        assert!(
            files
                .iter()
                .any(|file| file.parent() == Some(dir_of(plane.path()).as_path()))
        );
        let under = |held: &[std::path::PathBuf], file: &std::path::Path| {
            held.iter().any(|folder| file.starts_with(folder))
        };

        // What every compiler starts from.
        let held = paths(&denied, Class::Integrity, Access::ReadWrite);
        for file in &files {
            assert!(under(&held, file), "{os:?}: {}", file.display());
        }

        // Claude Code: its own sandbox's read and write denials, and its file tools'.
        let settings = claude::settings(&compiled(denied.clone(), os)).expect("compiles");
        let listed = |key: &str| -> Vec<std::path::PathBuf> {
            settings.sandbox["filesystem"][key]
                .as_array()
                .expect("a list")
                .iter()
                .filter_map(|path| path.as_str().map(std::path::PathBuf::from))
                .collect()
        };
        for file in &files {
            let folder = super::real(file.parent().expect("a folder"));
            let named = folder.join(file_name);
            assert!(under(&listed("denyRead"), &named), "{os:?}: {named:?}");
            assert!(under(&listed("denyWrite"), &named), "{os:?}: {named:?}");
            assert!(
                settings.keeps("Read", &named),
                "{os:?}: {named:?}: {:?}",
                settings.deny
            );
        }

        // Codex and opencode run inside purlis's own wrap, on macOS and on Linux.
        let codex = codex::wrap(&compiled(denied.clone(), os));
        let opencode = applied_for(
            Harness::Opencode,
            &policy_of(&[], false),
            &Plane::of(None),
            plane.path(),
            &machine(os),
        );
        let read_write = |denied: &[Denial]| -> Vec<std::path::PathBuf> {
            denied
                .iter()
                .filter(|it| it.access == Access::ReadWrite)
                .map(|it| it.path.clone())
                .collect()
        };
        let codex = read_write(&codex.expect("compiles").denied);
        let applied = opencode.expect("compiles");
        let Form::Opencode(wrap) = applied.form() else {
            panic!("compiled for opencode");
        };
        let opencode = read_write(&wrap.denied);
        for file in &files {
            assert!(under(&codex, file), "codex: {}", file.display());
            assert!(under(&opencode, file), "opencode: {}", file.display());
        }
    }
}

/// #11266: the copy of what a move set aside (`set-aside.json`) is applied to the session, todo
/// and memory indexes by the app's next save or look, outside any sandbox. So no sandboxed chat
/// writes it, plants one, renames onto it or removes it: denied for writing in what each harness
/// is compiled, on both systems, under both names of the state folder, before there is one.
#[test]
fn every_harness_denies_a_chat_writing_the_copy_of_what_a_move_set_aside() {
    for os in [Os::MacOs, Os::Linux] {
        let plane = tempfile::tempdir().expect("a plane");
        let states = [".charter", ".purlis"].map(|state| plane.path().join(state));
        // State folders that are there, so the folder itself is not what holds the copy.
        for state in &states {
            std::fs::create_dir(state).expect("a state folder");
        }
        let copies = states.map(|state| state.join("set-aside.json"));
        let denied = Denied::of(plane.path(), &machine(os));

        // What every compiler starts from.
        let held = paths(&denied, Class::Integrity, Access::Write);
        for copy in &copies {
            assert!(held.contains(copy), "{os:?}: {}", copy.display());
        }

        // Claude Code: its own sandbox's write denials, and its file tools'. It may be read.
        let settings = claude::settings(&compiled(denied.clone(), os)).expect("compiles");
        let listed = |key: &str| -> Vec<std::path::PathBuf> {
            settings.sandbox["filesystem"][key]
                .as_array()
                .expect("a list")
                .iter()
                .filter_map(|path| path.as_str().map(std::path::PathBuf::from))
                .collect()
        };
        for copy in &copies {
            let named = super::real(copy.parent().expect("a folder")).join("set-aside.json");
            assert!(listed("denyWrite").contains(&named), "{os:?}: {named:?}");
            assert!(!listed("denyRead").contains(&named), "{os:?}: {named:?}");
            assert!(
                settings.keeps("Edit", &named),
                "{os:?}: {named:?}: {:?}",
                settings.deny
            );
        }

        // Codex and opencode run inside purlis's own wrap, on macOS and on Linux.
        let codex = codex::wrap(&compiled(denied.clone(), os)).expect("compiles");
        let opencode = applied_for(
            Harness::Opencode,
            &policy_of(&[], false),
            &Plane::of(None),
            plane.path(),
            &machine(os),
        )
        .expect("compiles");
        let Form::Opencode(wrap) = opencode.form() else {
            panic!("compiled for opencode");
        };
        for copy in &copies {
            for (harness, denied) in [("codex", &codex.denied), ("opencode", &wrap.denied)] {
                assert!(
                    denied
                        .iter()
                        .any(|it| it.path == *copy && it.access == Access::Write),
                    "{harness} on {os:?}: {}",
                    copy.display()
                );
            }
        }
    }
}

/// The same, in a wrapped opencode chat's own compiled form.
#[test]
fn an_opencode_chat_is_handed_the_dispatch_records_denied_for_reading() {
    let plane = tempfile::tempdir().expect("a plane");
    let applied = applied_for(
        Harness::Opencode,
        &policy_of(&[], false),
        &Plane::of(None),
        plane.path(),
        &machine(Os::MacOs),
    )
    .expect("compiles");
    let Form::Opencode(wrap) = applied.form() else {
        panic!("compiled for opencode");
    };
    for state in [".charter", ".purlis"] {
        let store = plane.path().join(state).join("app").join("dispatches");
        assert!(
            wrap.denied
                .iter()
                .any(|it| it.path == store && it.access == Access::ReadWrite),
            "{}: {:?}",
            store.display(),
            wrap.denied
        );
    }
}

/// #1458: the person's approvals of a profile's command and of a project's harness declaration
/// are what lets purlis start that program, so no sandboxed chat writes them, nor the folder
/// the declarations are read from, even standing at the project root with a state folder of
/// its own there. Denied for writing (both are read where a chat may read), in what every
/// harness is compiled, under both names of the state folder.
#[test]
fn every_harness_denies_a_chat_writing_the_persons_harness_approvals_or_the_declarations() {
    let plane = tempfile::tempdir().expect("a plane");
    // A state folder that is there, so the folder itself is not what holds the records.
    std::fs::create_dir(plane.path().join(".purlis")).expect("a state folder");
    let records: Vec<std::path::PathBuf> = [".charter", ".purlis"]
        .iter()
        .flat_map(|state| {
            [
                crate::profiletrust::RECORD,
                crate::harness_declaration::APPROVED,
                crate::personaverbs::mcp::APPROVED_FILE,
                // And every chat's settings file, which its harness starts on (SK-9).
                crate::hoststart::SETTINGS_DIR,
            ]
            .map(|record| plane.path().join(state).join(record))
        })
        .collect();
    let declarations = plane.path().join(crate::harness_declaration::DIR);

    // The classes: the records are purlis's own state; the declarations are what a program run
    // later, outside any sandbox, is started from.
    let denied = Denied::of(plane.path(), &machine(Os::MacOs));
    let integrity = paths(&denied, Class::Integrity, Access::Write);
    for record in &records {
        assert!(
            integrity.contains(record),
            "{} not in {integrity:?}",
            record.display()
        );
    }
    assert!(
        paths(&denied, Class::LaterCode, Access::Write).contains(&declarations),
        "{} not held: {:?}",
        declarations.display(),
        denied.paths
    );
    // The inventory of repos too: a Clone by name clones the URL it records.
    let inventory = plane.path().join(crate::inventory::DIR);
    assert!(
        paths(&denied, Class::LaterCode, Access::Write).contains(&inventory),
        "{} not held: {:?}",
        inventory.display(),
        denied.paths
    );
    // Read, never written: the start that checks them may run where the chat's reads are held.
    for held in records.iter().chain([&declarations]) {
        assert!(
            !denied
                .paths
                .iter()
                .any(|it| it.access == Access::ReadWrite && held.starts_with(&it.path)),
            "{} is denied to reads",
            held.display()
        );
    }

    let held: Vec<&std::path::PathBuf> = records.iter().chain([&declarations]).collect();
    let mut compiled_harnesses = 0;
    for harness in Harness::ALL {
        if compiler(harness).is_none() {
            continue;
        }
        compiled_harnesses += 1;
        let applied = applied_for(
            harness,
            &policy_of(&[], false),
            &Plane::of(None),
            plane.path(),
            &machine(Os::MacOs),
        )
        .expect("compiles");
        match applied.form() {
            Form::ClaudeWrapped(_) => unreachable!("wrapped only on a runner"),
            // Claude Code: its own sandbox's write denials, and its file tools'.
            Form::ClaudeCode(settings) => {
                let deny_write: Vec<&str> = settings.sandbox["filesystem"]["denyWrite"]
                    .as_array()
                    .expect("a list")
                    .iter()
                    .filter_map(serde_json::Value::as_str)
                    .collect();
                for path in &held {
                    let named = super::real(path).display().to_string();
                    assert!(deny_write.contains(&named.as_str()), "{named}");
                    assert!(
                        settings.keeps("Edit", &named),
                        "{named}: {:?}",
                        settings.deny
                    );
                }
            }
            // Codex and opencode: purlis's own wrap, whose profile a chat at the root runs in.
            Form::Codex(_) | Form::Opencode(_) => {
                let wrapped = applied.form().denied().expect("a wrap");
                for path in &held {
                    assert!(
                        wrapped
                            .iter()
                            .any(|it| it.path == **path && it.access == Access::Write),
                        "{harness:?}: {} not denied",
                        path.display()
                    );
                }
                let profile = seatbelt::profile(
                    wrapped,
                    &seatbelt::Own::default(),
                    plane.path(),
                    std::path::Path::new("/private/tmp/chat"),
                    &[4040],
                    None,
                )
                .expect("a profile");
                for path in &held {
                    // What is in the state folder is held in every case on macOS.
                    let in_state = path.starts_with(plane.path().join(".charter"))
                        || path.starts_with(plane.path().join(".purlis"));
                    for rule in held_rules(path, Access::Write, in_state) {
                        assert!(profile.contains(&rule), "{harness:?}: {rule} missing");
                    }
                }
            }
        }
    }
    assert_eq!(compiled_harnesses, 3, "Claude Code, Codex and opencode");
}

/// The Skill studio's records in the state folder, as written out: each is the app's or the
/// session host's alone to write (SK-9, SK-16, SK-58, SK-59).
const SKILL_STUDIO_RECORDS: [&str; 9] = [
    "skill-levels",
    "skill-drafts",
    "skill-tries",
    "skill-grades",
    "skill-grade-chats",
    "grades-under-way",
    "grades-under-way.lock",
    "skill-grade-after-edit.json",
    "skill-grade-after-edit.lock",
];

/// SK-9, SK-16, SK-58, SK-59: **the Skill studio's records in the state folder are purlis's
/// alone to write**. The levels records say which workspace and persona folders a running chat
/// could have made, and hold their skills until the person accepts them; the drafts, the tries
/// and grades' arms, the grades, the grades under way, the grades' chats and the opt-in to grade
/// after each edit are each written by the app and read back as its own. Each is held with what
/// is below it, so neither a record nor the store as an entry is written, removed or moved, in
/// what every harness is compiled, under both names of the state folder. Read, never written.
#[test]
fn every_harness_denies_a_chat_writing_the_skill_studio_s_records() {
    let plane = tempfile::tempdir().expect("a plane");
    // A state folder that is there, so the folder itself is not what holds the records.
    std::fs::create_dir(plane.path().join(".purlis")).expect("a state folder");
    let records: Vec<std::path::PathBuf> = [".charter", ".purlis"]
        .iter()
        .flat_map(|state| SKILL_STUDIO_RECORDS.map(|record| plane.path().join(state).join(record)))
        .collect();

    let denied = Denied::of(plane.path(), &machine(Os::MacOs));
    for record in &records {
        assert!(
            denied.paths.iter().any(|it| it.path == *record
                && it.class == Class::Integrity
                && it.access == Access::Write
                && it.reach == Reach::AndBelow),
            "{} not held with what is below it: {:?}",
            record.display(),
            denied.paths
        );
        assert!(
            !denied
                .paths
                .iter()
                .any(|it| it.access == Access::ReadWrite && record.starts_with(&it.path)),
            "{} is denied to reads",
            record.display()
        );
    }

    let mut compiled_harnesses = 0;
    for harness in Harness::ALL {
        if compiler(harness).is_none() {
            continue;
        }
        compiled_harnesses += 1;
        let applied = applied_for(
            harness,
            &policy_of(&[], false),
            &Plane::of(None),
            plane.path(),
            &machine(Os::MacOs),
        )
        .expect("compiles");
        match applied.form() {
            Form::ClaudeWrapped(_) => unreachable!("wrapped only on a runner"),
            // Claude Code: its own sandbox's write denials, and its file tools'.
            Form::ClaudeCode(settings) => {
                let deny_write: Vec<&str> = settings.sandbox["filesystem"]["denyWrite"]
                    .as_array()
                    .expect("a list")
                    .iter()
                    .filter_map(serde_json::Value::as_str)
                    .collect();
                for path in &records {
                    let named = super::real(path).display().to_string();
                    assert!(deny_write.contains(&named.as_str()), "{named}");
                    assert!(
                        settings.keeps("Edit", &named),
                        "{named}: {:?}",
                        settings.deny
                    );
                }
            }
            // Codex and opencode: purlis's own wrap, whose profile a chat at the root runs in,
            // on macOS and on Linux, whose supervisor judges each call by the same profile.
            Form::Codex(_) | Form::Opencode(_) => {
                for os in [Os::MacOs, Os::Linux] {
                    let applied = applied_for(
                        harness,
                        &policy_of(&[], false),
                        &Plane::of(None),
                        plane.path(),
                        &machine(os),
                    )
                    .expect("compiles");
                    let profile = seatbelt::profile(
                        applied.form().denied().expect("a wrap"),
                        &seatbelt::Own::default(),
                        plane.path(),
                        std::path::Path::new("/private/tmp/chat"),
                        &[4040],
                        None,
                    )
                    .expect("a profile");
                    let read = purlis_linux_sandbox::profile::Profile::parse(&profile)
                        .expect("read whole");
                    let done = |what, path: &std::path::Path, kind| {
                        read.allows(&purlis_linux_sandbox::profile::Op::File { what, path, kind })
                    };
                    use purlis_linux_sandbox::profile::{FileOp, Kind};
                    // The chat writes the project as it did.
                    assert!(done(
                        FileOp::Create,
                        &super::real(plane.path()).join("notes.txt"),
                        Kind::Regular
                    ));
                    for path in &records {
                        let path = super::real(path);
                        let mut spellings = vec![path.clone()];
                        // On macOS's case-folding disk, a record not there yet is made under the
                        // name as typed.
                        if os == Os::MacOs {
                            let name = path.file_name().expect("a name").to_string_lossy();
                            spellings.push(path.with_file_name(name.to_uppercase()));
                        }
                        for path in &spellings {
                            // The store as an entry: neither made, removed nor moved away…
                            for (what, kind) in [
                                (FileOp::Create, Kind::Directory),
                                (FileOp::Create, Kind::Regular),
                                (FileOp::Unlink, Kind::Directory),
                                (FileOp::Unlink, Kind::Regular),
                                (FileOp::WriteData, Kind::Regular),
                            ] {
                                assert!(
                                    !done(what, path, kind),
                                    "{harness:?} on {os:?}: {what:?} of {}",
                                    path.display()
                                );
                            }
                            // …and every record below it.
                            let below = path.join("01JZ0000000000000000000000.json");
                            for what in [FileOp::Create, FileOp::WriteData, FileOp::Unlink] {
                                assert!(
                                    !done(what, &below, Kind::Regular),
                                    "{harness:?} on {os:?}: {what:?} of {}",
                                    below.display()
                                );
                            }
                        }
                    }
                }
            }
        }
    }
    assert_eq!(compiled_harnesses, 3, "Claude Code, Codex and opencode");
}

/// The Seatbelt rules that hold `path` with what is below it: under every spelling of its name
/// where `any_case`, as macOS holds everything in the state folder ([`kept_by_purlis`]), and as
/// spelled where not.
fn held_rules(path: &std::path::Path, access: Access, any_case: bool) -> Vec<String> {
    seatbelt::denial_rules(&Denial {
        class: Class::Integrity,
        path: path.to_path_buf(),
        access,
        named: None,
        reach: Reach::AndBelow,
        any_case,
    })
    .expect("rules")
}

/// purlis's older records in the state folder, as written out, each held from a chat's writes:
/// the app's own folder, the theme drafts, what skill deletes keep, the reports waiting for a
/// chat, the person's approvals, every chat's settings file and the copy of what a move sets
/// aside.
const STATE_RECORDS: [&str; 10] = [
    "app",
    "theme-drafts",
    "skills-deleted",
    "skills-deleting",
    "handbacks",
    "harness-profiles-launched.json",
    "harness-declarations-approved.json",
    "mcp-approved.json",
    "chat-settings",
    "set-aside.json",
];

/// Those of [`STATE_RECORDS`] held where `$PURLIS_HOME` puts the state folder too.
const STATE_RECORDS_IN_PURLIS_HOME: [&str; 5] = [
    "theme-drafts",
    "skills-deleted",
    "skills-deleting",
    "mcp-approved.json",
    "chat-settings",
];

/// A machine of `os` whose `$PURLIS_HOME` is `state`, where one is given.
fn machine_with_state(os: Os, state: Option<&str>) -> Machine {
    let env: Vec<(&str, &str)> = state.map(|it| ("PURLIS_HOME", it)).into_iter().collect();
    Machine {
        env: crate::secrets::Env::of(&env),
        // Not under `/home`: on macOS that is an autofs mount, where every name that is not there
        // costs a trip to the automounter, and a start resolves hundreds of them (T1-46).
        home: Some(std::path::PathBuf::from("/nonexistent-home/op")),
        os,
    }
}

/// **Every row purlis holds for its own state is held under every spelling on macOS**, and as
/// spelled on Linux, whose disks do not fold case: under both names of the state folder and
/// where `$PURLIS_HOME` puts it, with what waits for a chat's next turn. On a case-folding disk
/// a store not there yet is made under the name as typed, and purlis reads it under its own.
#[test]
fn every_row_purlis_holds_for_its_own_state_is_held_in_every_case_on_macos() {
    let plane = tempfile::tempdir().expect("a plane");
    std::fs::create_dir(plane.path().join(".purlis")).expect("a state folder");
    let elsewhere = plane.path().join("state-home");
    let elsewhere_named = elsewhere.display().to_string();
    for purlis_home in [None, Some(elsewhere_named.as_str())] {
        let mut states: Vec<std::path::PathBuf> = [".charter", ".purlis"]
            .iter()
            .map(|state| plane.path().join(state))
            .collect();
        if purlis_home.is_some() {
            states.push(elsewhere.clone());
        }
        for os in [Os::MacOs, Os::Linux] {
            let machine = machine_with_state(os, purlis_home);
            let denied = Denied::of(plane.path(), &machine);
            let held: Vec<&Denial> = denied
                .paths
                .iter()
                .filter(|it| states.iter().any(|state| it.path.starts_with(state)))
                .collect();
            for state in &states[..2] {
                for record in STATE_RECORDS {
                    let path = state.join(record);
                    assert!(
                        held.iter().any(|it| it.path == path),
                        "{} is not held",
                        path.display()
                    );
                }
            }
            if purlis_home.is_some() {
                for record in STATE_RECORDS_IN_PURLIS_HOME {
                    let path = elsewhere.join(record);
                    assert!(
                        held.iter().any(|it| it.path == path),
                        "{} is not held",
                        path.display()
                    );
                }
            }
            for denial in &held {
                if os == Os::MacOs {
                    assert!(
                        denial.any_case,
                        "on macOS {} is held only as spelled",
                        denial.path.display()
                    );
                } else if denial.reach == Reach::AndBelow {
                    assert!(
                        !denial.any_case,
                        "on Linux {} is held in every case",
                        denial.path.display()
                    );
                }
            }
        }
    }
}

/// The same, as every harness's compiled sandbox holds it: **no chat makes one of purlis's
/// older state records under another spelling of its name on macOS**, nor the state folder
/// that is not there yet. Codex's and opencode's profile is read by the Linux supervisor's own
/// reading of it, on macOS and on Linux; Claude Code's denials name each in either case.
#[test]
fn every_harness_denies_a_chat_making_purlis_s_state_records_under_another_spelling() {
    let plane = tempfile::tempdir().expect("a plane");
    // `.purlis` is there and `.charter` is not, so both kinds of state folder are held.
    std::fs::create_dir(plane.path().join(".purlis")).expect("a state folder");
    let elsewhere = plane.path().join("state-home");
    let elsewhere_named = elsewhere.display().to_string();
    let mut records: Vec<std::path::PathBuf> = [".charter", ".purlis"]
        .iter()
        .flat_map(|state| STATE_RECORDS.map(|record| plane.path().join(state).join(record)))
        .collect();
    records.extend(STATE_RECORDS_IN_PURLIS_HOME.map(|record| elsewhere.join(record)));
    // Each record under the name as written and with its own name in upper case, and, for the
    // state folder that is not there, with the folder's name in upper case too.
    let spellings = |path: &std::path::Path| -> Vec<std::path::PathBuf> {
        let name = path.file_name().expect("a name").to_string_lossy();
        let mut out = vec![path.to_path_buf(), path.with_file_name(name.to_uppercase())];
        if path.parent().and_then(std::path::Path::file_name) == Some(".charter".as_ref()) {
            out.push(plane.path().join(".CHARTER").join(&*name));
        }
        out
    };

    let mut compiled_harnesses = 0;
    for harness in Harness::ALL {
        if compiler(harness).is_none() {
            continue;
        }
        compiled_harnesses += 1;
        for os in [Os::MacOs, Os::Linux] {
            let applied = applied_for(
                harness,
                &policy_of(&[], false),
                &Plane::of(None),
                plane.path(),
                &machine_with_state(os, Some(&elsewhere_named)),
            )
            .expect("compiles");
            match applied.form() {
                Form::ClaudeWrapped(_) => unreachable!("wrapped only on a runner"),
                // Claude Code: its own sandbox's write denials, and its file tools', each in
                // either case on macOS.
                Form::ClaudeCode(settings) => {
                    if os != Os::MacOs {
                        continue;
                    }
                    let deny_write: Vec<&str> = settings.sandbox["filesystem"]["denyWrite"]
                        .as_array()
                        .expect("a list")
                        .iter()
                        .filter_map(serde_json::Value::as_str)
                        .collect();
                    for path in &records {
                        let cased = claude::either_case(&super::real(path).display().to_string());
                        assert!(deny_write.contains(&cased.as_str()), "{cased} missing");
                        assert!(
                            settings.keeps("Edit", claude::uncased(&cased).to_uppercase()),
                            "{cased} is open to the Edit tool"
                        );
                    }
                    // What waits for a chat's next turn is kept from its reads too, in either
                    // case.
                    let deny_read: Vec<&str> = settings.sandbox["filesystem"]["denyRead"]
                        .as_array()
                        .expect("a list")
                        .iter()
                        .filter_map(serde_json::Value::as_str)
                        .collect();
                    for state in [".charter", ".purlis"] {
                        let path = super::real(&plane.path().join(state).join("handbacks"));
                        let cased = claude::either_case(&path.display().to_string());
                        assert!(deny_read.contains(&cased.as_str()), "{cased} read");
                        assert!(
                            settings.keeps("Read", claude::uncased(&cased).to_uppercase()),
                            "{cased} is open to the Read tool"
                        );
                    }
                }
                Form::Codex(_) | Form::Opencode(_) => {
                    let profile = seatbelt::profile(
                        applied.form().denied().expect("a wrap"),
                        &seatbelt::Own::default(),
                        plane.path(),
                        std::path::Path::new("/private/tmp/chat"),
                        &[4040],
                        None,
                    )
                    .expect("a profile");
                    let read = purlis_linux_sandbox::profile::Profile::parse(&profile)
                        .expect("read whole");
                    use purlis_linux_sandbox::profile::{FileOp, Kind};
                    let done = |what, path: &std::path::Path, kind| {
                        read.allows(&purlis_linux_sandbox::profile::Op::File { what, path, kind })
                    };
                    // The chat writes the project as it did.
                    assert!(done(
                        FileOp::Create,
                        &super::real(plane.path()).join("notes.txt"),
                        Kind::Regular
                    ));
                    for record in &records {
                        let record = super::real(record);
                        let held = if os == Os::MacOs {
                            spellings(&record)
                        } else {
                            vec![record.clone()]
                        };
                        for path in &held {
                            for kind in [Kind::Directory, Kind::Regular] {
                                assert!(
                                    !done(FileOp::Create, path, kind),
                                    "{harness:?} on {os:?}: {kind:?} made at {}",
                                    path.display()
                                );
                            }
                            let below = path.join("01JZ0000000000000000000000.json");
                            assert!(
                                !done(FileOp::Create, &below, Kind::Regular),
                                "{harness:?} on {os:?}: made {}",
                                below.display()
                            );
                        }
                    }
                    // What waits for a chat's next turn is neither read nor listed: the reports,
                    // and the messages beside them. Its hooks run inside, and ask the app.
                    for state in [".charter", ".purlis"] {
                        let store = super::real(&plane.path().join(state).join("handbacks"));
                        let folders = [
                            store.clone(),
                            store.join("chat-3"),
                            store.join("workspace-alpha"),
                            store.join("said-3"),
                        ];
                        for folder in &folders {
                            let file = folder.join("01JZ0000000000000000000000.json");
                            for (path, kind) in [(folder, Kind::Directory), (&file, Kind::Regular)]
                            {
                                assert!(
                                    !done(FileOp::ReadData, path, kind),
                                    "{harness:?} on {os:?}: read {}",
                                    path.display()
                                );
                            }
                        }
                    }
                    // The app's own records, which it reads back as its own, under another
                    // spelling of the app's folder on macOS.
                    let app = super::real(&plane.path().join(".purlis")).join("app");
                    let mut named = vec![app.clone()];
                    if os == Os::MacOs {
                        named.push(app.with_file_name("APP"));
                        named.push(app.with_file_name("App"));
                    }
                    for app in named {
                        for record in ["reopen.json", "app-state-id"] {
                            let path = app.join(record);
                            for what in [FileOp::Create, FileOp::WriteData] {
                                assert!(
                                    !done(what, &path, Kind::Regular),
                                    "{harness:?} on {os:?}: {what:?} of {}",
                                    path.display()
                                );
                            }
                        }
                    }
                }
            }
        }
    }
    assert_eq!(compiled_harnesses, 3, "Claude Code, Codex and opencode");
}

/// D-T59-19: what waits to be told to a chat on its next turn (a task's report, purlis's word
/// on a held dispatch) is left by the app and handed over by purlis's hooks. **Denied for reading
/// and writing on every harness**, wherever its hooks run: one inside the sandbox asks the app for
/// it (#10619).
#[test]
fn what_waits_for_a_chat_s_next_turn_is_denied_to_a_chat_of_every_harness() {
    let plane = tempfile::tempdir().expect("a plane");
    let stores: Vec<std::path::PathBuf> = [".charter", ".purlis"]
        .iter()
        .map(|state| plane.path().join(state).join("handbacks"))
        .collect();
    let mut kinds = (0, 0);
    for harness in Harness::ALL {
        if compiler(harness).is_none() {
            continue;
        }
        let applied = applied_for(
            harness,
            &policy_of(&[], false),
            &Plane::of(None),
            plane.path(),
            &machine(Os::MacOs),
        )
        .expect("compiles");
        let denies = |store: &std::path::Path| {
            applied
                .denied
                .iter()
                .any(|it| it.path == *store && it.access == Access::ReadWrite)
        };
        if harness.adapter().sandbox_holds_what_it_starts() {
            kinds.1 += 1;
        } else {
            kinds.0 += 1;
        }
        for store in &stores {
            assert!(denies(store), "{harness:?}: {} not denied", store.display());
        }
    }
    assert!(
        kinds.0 > 0 && kinds.1 > 0,
        "both kinds are compiled: {kinds:?}"
    );
}

/// The messages between an asking chat and its tasks (#1442) wait in that same store, in
/// `said-<chat>/` beside the reports, so the one rule holds them too: denied with the reports
/// (D-T59-19, D-T59-j14).
#[test]
fn the_messages_between_chats_wait_inside_the_store_that_denial_names() {
    let plane = tempfile::tempdir().expect("a plane");
    let message = crate::dispatchtalk::Message {
        kind: crate::dispatchtalk::Kind::FollowUp,
        from: "steward 3".to_owned(),
        chat: 3,
        text: "Also check staging.".to_owned(),
        instruction: None,
    };
    let file = crate::dispatchtalk::leave(plane.path(), 9, &message).expect("left");
    assert!(
        file.starts_with(crate::handback::dir(plane.path()).join("said-9")),
        "{}",
        file.display()
    );
    let denied = Denied::of(plane.path(), &machine(Os::MacOs));
    let held = paths(&denied, Class::Integrity, Access::ReadWrite);
    assert!(
        held.iter().any(|store| file.starts_with(store)),
        "{} is under none of {held:?}",
        file.display()
    );
}

/// The same, in the form a harness whose hooks run outside is handed: its own sandbox's read
/// and write denials, and its file tools'.
#[test]
fn a_chat_whose_hooks_run_outside_is_handed_what_waits_denied_for_reading_and_writing() {
    let plane = tempfile::tempdir().expect("a plane");
    let denied = Denied::of(plane.path(), &machine(Os::MacOs));
    let stores: Vec<std::path::PathBuf> = [".charter", ".purlis"]
        .iter()
        .map(|state| plane.path().join(state).join("handbacks"))
        .collect();
    let held = paths(&denied, Class::Integrity, Access::ReadWrite);
    for store in &stores {
        assert!(held.contains(store), "{} not in {held:?}", store.display());
    }
    let settings = claude::settings(&compiled(denied.clone(), Os::MacOs)).expect("compiles");
    let listed = |key: &str| -> Vec<String> {
        settings.sandbox["filesystem"][key]
            .as_array()
            .expect("a list")
            .iter()
            .filter_map(|path| path.as_str().map(str::to_owned))
            .collect()
    };
    for store in &stores {
        // As the kernel names it, which is what the compiler hands the harness.
        let named = super::real(store).display().to_string();
        assert!(listed("denyRead").contains(&named), "{named}");
        assert!(listed("denyWrite").contains(&named), "{named}");
        assert!(
            settings.keeps("Read", &named),
            "{named}: {:?}",
            settings.deny
        );
    }
}

#[test]
fn a_chat_never_writes_the_approvals_a_person_gave() {
    let (_plane, denied) = denied_with(None, Os::Linux);
    assert_eq!(
        paths(&denied, Class::HumanPowers, Access::Write),
        // Under both names, there or not: whichever is there is the config home (RN-5).
        // The browser engines purlis downloads, in the data home in use and under the default
        // data folder's other name (#2835). The harnesses a runner installs, in the data home in
        // use (#3446).
        // …and this machine's policy (#1343), as the kernel names it.
        [
            std::path::PathBuf::from("/nonexistent-home/op/.config/purlis"),
            std::path::PathBuf::from("/nonexistent-home/op/.config/charter"),
            std::path::PathBuf::from(
                "/nonexistent-home/op/.local/share/charter/engines/chrome-for-testing"
            ),
            std::path::PathBuf::from(
                "/nonexistent-home/op/.local/share/purlis/engines/chrome-for-testing"
            ),
            std::path::PathBuf::from("/nonexistent-home/op/.local/share/charter/harnesses"),
            super::real(&super::policy::machine_folder()),
        ]
    );
}

/// The forge-write log (#741, ruling P3) lists what the window and every chat wrote to a forge:
/// a chat reads none of it, and writes no line into it, under each name the config home has.
#[test]
fn a_chat_can_neither_read_nor_write_the_forge_write_log() {
    for os in [Os::Linux, Os::MacOs] {
        let (_plane, denied) = denied_with(None, os);
        let held = paths(&denied, Class::HumanPowers, Access::ReadWrite);
        for config in ["purlis", "charter"] {
            let log = std::path::PathBuf::from(format!(
                "/nonexistent-home/op/.config/{config}/{}",
                crate::forge::writelog::FILE
            ));
            assert!(held.contains(&log), "{os:?}: {} is not held", log.display());
        }
    }
}

/// Usage data is the person's to answer and to see (#10706): a chat reads neither the answer, the
/// ID nor what was sent, and changes none of it, under each name the config home has. The whole
/// folder is denied, so a copy being written is too (#10806). So is the network log, which says
/// when this machine sent, and so that the person said yes.
#[test]
fn a_chat_can_neither_read_nor_write_usage_data_or_the_network_log() {
    for os in [Os::Linux, Os::MacOs] {
        let (_plane, denied) = denied_with(None, os);
        let held = paths(&denied, Class::HumanPowers, Access::ReadWrite);
        for config in ["purlis", "charter"] {
            for folder in ["usage-data", "network-log"] {
                let folder = std::path::PathBuf::from(format!(
                    "/nonexistent-home/op/.config/{config}/{folder}"
                ));
                assert!(held.contains(&folder), "{os:?}: {}", folder.display());
            }
        }
    }
}

/// The phone records say who is a paired phone, and the route's setting what listens for one (ADR
/// 0136 §7): a chat neither reads, writes nor replaces them, under every name the config home has.
#[test]
fn a_chat_cannot_read_or_write_the_phone_records_or_the_route_setting() {
    for os in [Os::Linux, Os::MacOs] {
        let (_plane, denied) = denied_with(None, os);
        let held = paths(&denied, Class::HumanPowers, Access::ReadWrite);
        let folders = paths(&denied, Class::HumanPowers, Access::Write);
        for config in ["purlis", "charter"] {
            let home = std::path::PathBuf::from(format!("/nonexistent-home/op/.config/{config}"));
            for file in [crate::machine::PHONES_FILE, crate::machine::ROUTE_FILE] {
                let file = home.join(file);
                assert!(held.contains(&file), "{os:?}: {}", file.display());
            }
            assert!(folders.contains(&home), "{os:?}: {}", home.display());
        }
    }
}

/// A native SSH host's forge credentials (#10267) are the host's alone to use: a chat neither
/// reads, writes nor replaces the folder that holds them, under every name the config home has.
#[test]
fn a_chat_cannot_read_or_write_the_forge_credentials_of_its_native_host() {
    for os in [Os::Linux, Os::MacOs] {
        let (_plane, denied) = denied_with(None, os);
        let held = paths(&denied, Class::HumanPowers, Access::ReadWrite);
        for config in ["purlis", "charter"] {
            let folder = std::path::PathBuf::from(format!("/nonexistent-home/op/.config/{config}"))
                .join(crate::machine::FORGE_HOST_DIR);
            assert!(held.contains(&folder), "{os:?}: {}", folder.display());
        }
    }
}

/// A pool's code settings (D3, R-015) are the person's alone to set: a chat neither reads,
/// writes nor replaces `pool-code.json`, under every name the config home has. The file is denied
/// reading and writing, and the folder that holds it is denied writing, so no rename over it
/// either.
#[test]
fn a_chat_can_neither_read_write_nor_replace_the_pool_code_file() {
    for os in [Os::Linux, Os::MacOs] {
        let (_plane, denied) = denied_with(None, os);
        let held = paths(&denied, Class::HumanPowers, Access::ReadWrite);
        let folders = paths(&denied, Class::HumanPowers, Access::Write);
        for config in ["purlis", "charter"] {
            let home = std::path::PathBuf::from(format!("/nonexistent-home/op/.config/{config}"));
            let file = home.join(crate::poolcode::FILE);
            assert!(
                held.contains(&file),
                "{os:?}: {} is not held",
                file.display()
            );
            assert!(
                folders.contains(&home),
                "{os:?}: {} may be written, so the file could be replaced",
                home.display()
            );
        }
    }
}

#[test]
fn a_chat_never_reads_or_writes_the_forge_answers_the_humans_token_fetched() {
    // The native forge transport's ETag store holds raw answers the human's sign-in token
    // fetched (ADR 0070 §3, FW-2a); a chat reads neither it nor the bodies in it.
    let (_plane, denied) = denied_with(None, Os::Linux);
    assert_eq!(
        paths(&denied, Class::HumanPowers, Access::ReadWrite),
        [
            // The human client scopes' credentials (FD-27), under every name the folder and
            // the config home have (RN-5).
            std::path::PathBuf::from("/nonexistent-home/op/.config/purlis/purlisd"),
            std::path::PathBuf::from("/nonexistent-home/op/.config/purlis/charterd"),
            // A runner's one peer (ADR 0078 §8, #2044).
            std::path::PathBuf::from("/nonexistent-home/op/.config/purlis/peers.json"),
            // The phones paired with this machine (#9758).
            std::path::PathBuf::from("/nonexistent-home/op/.config/purlis/phones.json"),
            std::path::PathBuf::from("/nonexistent-home/op/.config/purlis/route.json"),
            // The forge credentials a native SSH host holds (#10267).
            std::path::PathBuf::from("/nonexistent-home/op/.config/purlis/forge-host"),
            // The runners this desktop pinned (#2525).
            std::path::PathBuf::from("/nonexistent-home/op/.config/purlis/runners.json"),
            // The kept answers about pools (#3409), and their lock.
            std::path::PathBuf::from(
                "/nonexistent-home/op/.config/purlis/sandbox-grants/pool-allows.json"
            ),
            std::path::PathBuf::from(
                "/nonexistent-home/op/.config/purlis/sandbox-grants/pool-allows.json.lock"
            ),
            std::path::PathBuf::from("/nonexistent-home/op/.config/purlis/pools-not-warmed.json"),
            std::path::PathBuf::from("/nonexistent-home/op/.config/purlis/pool-code.json"),
            std::path::PathBuf::from("/nonexistent-home/op/.config/purlis/sign-in-programs.json"),
            std::path::PathBuf::from("/nonexistent-home/op/.config/purlis/sign-in-programs.key"),
            // The runners a removal left on another engine (#2587).
            std::path::PathBuf::from("/nonexistent-home/op/.config/purlis/runners-left.json"),
            std::path::PathBuf::from("/nonexistent-home/op/.config/purlis/runner-images.json"),
            std::path::PathBuf::from("/nonexistent-home/op/.config/purlis/runner-clearings.json"),
            // When each of them ran (#3492).
            std::path::PathBuf::from("/nonexistent-home/op/.config/purlis/runner-hours.jsonl"),
            // Each cluster pool's own copy of its kubeconfig's context (#3292).
            std::path::PathBuf::from("/nonexistent-home/op/.config/purlis/cluster-kubeconfigs"),
            // purlis's own copies of the TLS files read from Docker contexts (#6268).
            std::path::PathBuf::from("/nonexistent-home/op/.config/purlis/docker-context-tls"),
            std::path::PathBuf::from("/nonexistent-home/op/.config/purlis/forge-etags"),
            // Usage data (#10706), and the network log, which says when it was sent (#10806).
            std::path::PathBuf::from("/nonexistent-home/op/.config/purlis/usage-data"),
            std::path::PathBuf::from("/nonexistent-home/op/.config/purlis/network-log"),
            std::path::PathBuf::from("/nonexistent-home/op/.config/purlis/forge-writes.jsonl"),
            std::path::PathBuf::from("/nonexistent-home/op/.config/charter/purlisd"),
            std::path::PathBuf::from("/nonexistent-home/op/.config/charter/charterd"),
            std::path::PathBuf::from("/nonexistent-home/op/.config/charter/peers.json"),
            std::path::PathBuf::from("/nonexistent-home/op/.config/charter/phones.json"),
            std::path::PathBuf::from("/nonexistent-home/op/.config/charter/route.json"),
            // The forge credentials a native SSH host holds (#10267).
            std::path::PathBuf::from("/nonexistent-home/op/.config/charter/forge-host"),
            std::path::PathBuf::from("/nonexistent-home/op/.config/charter/runners.json"),
            // The kept answers about pools (#3409), and their lock.
            std::path::PathBuf::from(
                "/nonexistent-home/op/.config/charter/sandbox-grants/pool-allows.json"
            ),
            std::path::PathBuf::from(
                "/nonexistent-home/op/.config/charter/sandbox-grants/pool-allows.json.lock"
            ),
            std::path::PathBuf::from("/nonexistent-home/op/.config/charter/pools-not-warmed.json"),
            std::path::PathBuf::from("/nonexistent-home/op/.config/charter/pool-code.json"),
            std::path::PathBuf::from("/nonexistent-home/op/.config/charter/sign-in-programs.json"),
            std::path::PathBuf::from("/nonexistent-home/op/.config/charter/sign-in-programs.key"),
            std::path::PathBuf::from("/nonexistent-home/op/.config/charter/runners-left.json"),
            std::path::PathBuf::from("/nonexistent-home/op/.config/charter/runner-images.json"),
            std::path::PathBuf::from("/nonexistent-home/op/.config/charter/runner-clearings.json"),
            std::path::PathBuf::from("/nonexistent-home/op/.config/charter/runner-hours.jsonl"),
            std::path::PathBuf::from("/nonexistent-home/op/.config/charter/cluster-kubeconfigs"),
            std::path::PathBuf::from("/nonexistent-home/op/.config/charter/docker-context-tls"),
            std::path::PathBuf::from("/nonexistent-home/op/.config/charter/forge-etags"),
            // Usage data (#10706), and the network log, which says when it was sent (#10806).
            std::path::PathBuf::from("/nonexistent-home/op/.config/charter/usage-data"),
            std::path::PathBuf::from("/nonexistent-home/op/.config/charter/network-log"),
            std::path::PathBuf::from("/nonexistent-home/op/.config/charter/forge-writes.jsonl"),
            // This machine's profiles' folders (#2034).
            Homes::charter_data(&machine(Os::Linux))
                .expect("a data home")
                .join(crate::profilestore::DIR),
            // The data folders of the browsers the session host runs (#2012).
            Homes::charter_data(&machine(Os::Linux))
                .expect("a data home")
                .join(crate::datahome::BROWSERS),
            // The checked copies of Docker's settings each run of `docker` is given (#2752).
            Homes::charter_data(&machine(Os::Linux))
                .expect("a data home")
                .join(crate::dockerpool::settings::DIR),
            // The local ends of the SSH forwards of pools on other machines (#6266).
            Homes::charter_data(&machine(Os::Linux))
                .expect("a data home")
                .join(crate::sshroute::DIR),
            // Which sign-ins a runner's logins wait for (#4044).
            crate::profilestore::sign_in::waiting::in_data_home(
                &Homes::charter_data(&machine(Os::Linux)).expect("a data home"),
            ),
            // The browser logins this device keeps (#2021).
            Homes::charter_data(&machine(Os::Linux))
                .expect("a data home")
                .join(crate::browserlogins::DIR),
            // The host's event log, with its lock and its args key.
            Homes::charter_data(&machine(Os::Linux))
                .expect("a data home")
                .join(crate::eventlog::EVENTS),
            // The session host's socket folder (#1997), where the host itself takes it.
            crate::hostsocket::socket_for(None)
                .parent()
                .expect("a folder")
                .to_path_buf(),
        ]
    );
}

/// **On a runner, a chat reads no other profile's folder** (#2049): a runner keeps each of its
/// desktop's profiles under its own `<data>/profiles`, each with its sign-in, and its chats are
/// held by the Linux sandbox, which denies the whole folder as on any machine.
#[test]
fn on_linux_no_chat_reads_or_writes_the_folders_of_the_profiles_kept_there() {
    let profiles = Homes::charter_data(&machine(Os::Linux))
        .expect("a data home")
        .join(crate::profilestore::DIR);
    let (_plane, denied) = denied_with(None, Os::Linux);
    assert!(
        paths(&denied, Class::HumanPowers, Access::ReadWrite).contains(&profiles),
        "{:?}",
        denied.paths
    );
}

#[test]
fn no_chat_reads_or_writes_the_folders_of_this_machines_profiles() {
    // A profile purlis made keeps its sign-in in its folder (ADR 0095 §1, #2034).
    let profiles = Homes::charter_data(&machine(Os::MacOs))
        .expect("a data home")
        .join(crate::profilestore::DIR);
    let (_plane, denied) = denied_with(None, Os::MacOs);
    assert!(
        paths(&denied, Class::HumanPowers, Access::ReadWrite).contains(&profiles),
        "{:?}",
        denied.paths
    );
    let named = super::real(&profiles).display().to_string();
    let settings = claude::settings(&compiled(denied.clone(), Os::MacOs)).expect("compiles");
    for key in ["denyRead", "denyWrite"] {
        assert!(
            settings.sandbox["filesystem"][key]
                .as_array()
                .is_some_and(|all| all.iter().any(|p| p == named.as_str())),
            "{key}: {}",
            settings.sandbox["filesystem"][key]
        );
    }
    for (harness, wrapped) in [
        (
            "codex",
            codex::wrap(&compiled(denied.clone(), Os::MacOs))
                .expect("compiles")
                .denied,
        ),
        (
            "opencode",
            opencode::wrap(&compiled(denied, Os::MacOs))
                .expect("compiles")
                .denied,
        ),
    ] {
        assert!(
            wrapped
                .iter()
                .any(|it| it.path == profiles && it.access == Access::ReadWrite),
            "{harness}: {wrapped:?}"
        );
    }
}

#[test]
fn no_chat_writes_the_browser_engines_purlis_downloads_under_either_name_of_the_data_home() {
    // The AppArmor profile the `.deb` installs lets a program at the pinned engine's path make
    // user namespaces (#2835), so no chat may put a program there: not under the data home in
    // use, nor under its other name, which the profile names too.
    let linux = machine(Os::Linux);
    let data = Homes::charter_data(&linux).expect("a data home");
    let share = linux.home.as_ref().expect("a home").join(".local/share");
    let (_plane, denied) = denied_with(None, Os::Linux);
    let written = paths(&denied, Class::HumanPowers, Access::Write);
    for engines in [
        crate::browsers::engines_in(&data),
        crate::browsers::engines_in(&share.join("purlis")),
        crate::browsers::engines_in(&share.join("charter")),
    ] {
        assert!(
            written.contains(&engines),
            "{engines:?}: {:?}",
            denied.paths
        );
    }
}

#[test]
fn no_chat_reads_or_writes_which_sign_ins_a_runner_waits_for() {
    let linux = machine(Os::Linux);
    let data = Homes::charter_data(&linux).expect("a data home");
    let (_plane, denied) = denied_with(None, Os::Linux);
    let records = crate::profilestore::sign_in::waiting::in_data_home(&data);
    assert!(
        paths(&denied, Class::HumanPowers, Access::ReadWrite).contains(&records),
        "{:?}",
        denied.paths
    );
}

#[test]
fn no_chat_writes_the_harnesses_a_runner_installs() {
    // A runner's chat runs the harness version its profile pins, installed in the data home
    // (#3446): a chat that could write it would choose the program the next chat runs.
    let linux = machine(Os::Linux);
    let harnesses = Homes::charter_data(&linux)
        .expect("a data home")
        .join(crate::profilestore::installs::DIR);
    let (_plane, denied) = denied_with(None, Os::Linux);
    assert!(
        paths(&denied, Class::HumanPowers, Access::Write).contains(&harnesses),
        "{:?}",
        denied.paths
    );
}

#[test]
fn no_chat_reads_or_writes_the_data_folders_of_the_browsers_the_session_host_runs() {
    // A running browser's data folder holds its engine's profile: the cookies and storage of
    // every site the person opens in it (#2012). A chat neither reads nor writes any of them.
    let browsers = Homes::charter_data(&machine(Os::MacOs))
        .expect("a data home")
        .join(crate::datahome::BROWSERS);
    let (_plane, denied) = denied_with(None, Os::MacOs);
    assert!(
        paths(&denied, Class::HumanPowers, Access::ReadWrite).contains(&browsers),
        "{:?}",
        denied.paths
    );
    let named = super::real(&browsers).display().to_string();
    let settings = claude::settings(&compiled(denied.clone(), Os::MacOs)).expect("compiles");
    for key in ["denyRead", "denyWrite"] {
        assert!(
            settings.sandbox["filesystem"][key]
                .as_array()
                .is_some_and(|all| all.iter().any(|p| p == named.as_str())),
            "{key}: {}",
            settings.sandbox["filesystem"][key]
        );
    }
    for (harness, wrapped) in [
        (
            "codex",
            codex::wrap(&compiled(denied.clone(), Os::MacOs))
                .expect("compiles")
                .denied,
        ),
        (
            "opencode",
            opencode::wrap(&compiled(denied, Os::MacOs))
                .expect("compiles")
                .denied,
        ),
    ] {
        assert!(
            wrapped
                .iter()
                .any(|it| it.path == browsers && it.access == Access::ReadWrite),
            "{harness}: {wrapped:?}"
        );
    }
}

#[test]
fn no_chat_reads_or_writes_the_browser_logins_this_device_keeps() {
    // A kept browser login is a signed-in browser's own data, sealed (#2021): a chat neither
    // reads nor writes it, so none takes, swaps or puts an older copy back.
    let browsers = Homes::charter_data(&machine(Os::MacOs))
        .expect("a data home")
        .join(crate::browserlogins::DIR);
    let (_plane, denied) = denied_with(None, Os::MacOs);
    assert!(
        paths(&denied, Class::HumanPowers, Access::ReadWrite).contains(&browsers),
        "{:?}",
        denied.paths
    );
    let named = super::real(&browsers).display().to_string();
    let settings = claude::settings(&compiled(denied.clone(), Os::MacOs)).expect("compiles");
    for key in ["denyRead", "denyWrite"] {
        assert!(
            settings.sandbox["filesystem"][key]
                .as_array()
                .is_some_and(|all| all.iter().any(|p| p == named.as_str())),
            "{key}: {}",
            settings.sandbox["filesystem"][key]
        );
    }
    for (harness, wrapped) in [
        (
            "codex",
            codex::wrap(&compiled(denied.clone(), Os::MacOs))
                .expect("compiles")
                .denied,
        ),
        (
            "opencode",
            opencode::wrap(&compiled(denied, Os::MacOs))
                .expect("compiles")
                .denied,
        ),
    ] {
        assert!(
            wrapped
                .iter()
                .any(|it| it.path == browsers && it.access == Access::ReadWrite),
            "{harness}: {wrapped:?}"
        );
    }
}

#[test]
fn a_chats_sandbox_finds_the_data_home_where_the_profile_store_does() {
    // A relative `$PURLIS_DATA_HOME` is taken from the directory purlis was started in, by the
    // store and the sandbox alike, so the folder a chat is denied is the one profiles are in.
    let machine = mac_with(&[(crate::datahome::HOME_VAR, "relative/data")]);
    let env = |name: &str| machine.env.get(name);
    assert_eq!(
        Homes::charter_data(&machine),
        crate::datahome::root_in(&env)
    );
    assert_eq!(
        Homes::charter_data(&machine),
        std::path::absolute("relative/data").ok()
    );
}

#[test]
fn claude_code_and_codex_both_deny_a_chat_the_forge_etag_store() {
    let etags = "/nonexistent-home/op/.config/charter/forge-etags";
    let (_plane, denied) = denied_with(None, Os::Linux);
    let settings = claude::settings(&compiled(denied.clone(), Os::Linux)).expect("compiles");
    let read_denied = settings.sandbox["filesystem"]["denyRead"].clone();
    assert!(
        read_denied
            .as_array()
            .is_some_and(|all| all.iter().any(|p| p == etags)),
        "{read_denied}"
    );
    assert!(settings.keeps("Read", etags), "{:?}", settings.deny);
    let wrap = codex::wrap(&compiled(denied, Os::MacOs)).expect("compiles");
    assert!(
        wrap.denied
            .iter()
            .any(|it| it.path == std::path::Path::new(etags) && it.access == Access::ReadWrite),
        "{:?}",
        wrap.denied
    );
}

/// A Linux machine whose config home is `home/.config`, paired as a runner where `paired` says.
fn runner_machine(home: &std::path::Path, paired: bool) -> Machine {
    let config = home.join(".config");
    std::fs::create_dir_all(&config).expect("a config home");
    if paired {
        let desktop = purlis_session_protocol::hostlink::Pinned {
            device: "01JA0DESKT0P00000000000000".into(),
            key: purlis_session_protocol::hostlink::LinkKey::generate()
                .expect("a key")
                .public(),
        };
        crate::runnerlink::pair(&config, &desktop).expect("paired");
    }
    Machine {
        env: crate::secrets::Env::of(&[(
            crate::machine::HOME_VAR,
            config.to_str().expect("a path"),
        )]),
        home: Some(home.to_path_buf()),
        os: Os::Linux,
    }
}

#[test]
fn off_a_runner_there_are_no_runner_internals_to_deny() {
    // ADR 0067 class 4 holds only what a runner installs: a desktop, and a Linux machine that is
    // not paired as a runner, have none.
    let (_plane, denied) = denied_with(None, Os::Linux);
    assert!(
        denied
            .paths
            .iter()
            .all(|it| it.class != Class::RunnerInternals)
    );
    let held = tempfile::tempdir().expect("a home");
    let plane = tempfile::tempdir().expect("a plane");
    let denied = Denied::of(plane.path(), &runner_machine(&real(held.path()), false));
    assert!(
        denied
            .paths
            .iter()
            .all(|it| it.class != Class::RunnerInternals)
    );
}

#[test]
fn on_a_runner_a_chat_writes_nothing_where_purlis_versions_are_installed() {
    // V16 (d), RR-14 (#723): the versions installed in `<config>/server/` are denied to chats for
    // writing, under every spelling of the config home, there or not, so no chat can change the
    // binary a later host or a connector runs. Reading stays open: a chat's hooks run it.
    let held = tempfile::tempdir().expect("a home");
    let home = real(held.path());
    let plane = tempfile::tempdir().expect("a plane");
    let denied = Denied::of(plane.path(), &runner_machine(&home, true));
    let written = paths(&denied, Class::RunnerInternals, Access::Write);
    for spelled in crate::machine::dirs_spelled(&home.join(".config")) {
        assert!(
            written.contains(&spelled.join(crate::runnerinstall::SERVER_DIR)),
            "{} in {written:?}",
            spelled.display()
        );
    }
    assert!(
        paths(&denied, Class::RunnerInternals, Access::ReadWrite).is_empty(),
        "a chat's hooks run the installed binary, so it is never denied reading"
    );
}

// -------------------------------------------------------------------------------------
// Egress: named presets, and the plane's own forge hosts
// -------------------------------------------------------------------------------------

fn hosts_of(presets: &[Preset], plane: Option<&str>) -> Vec<String> {
    hosts(presets, &Plane::of(plane), &policy::Locks::none())
}

#[test]
fn each_preset_has_the_name_settings_shows_it_by() {
    let titles: Vec<&str> = Preset::ALL.iter().map(|preset| preset.title()).collect();
    assert_eq!(
        titles,
        ["AI providers", "Code hosting", "Package registries"]
    );
}

/// mise fetches Node there (the steward's ruling of 2026-12-27, #10543).
#[test]
fn package_registries_reach_the_host_node_is_downloaded_from() {
    assert!(hosts_of(&[Preset::Toolchains], None).contains(&"nodejs.org".to_owned()));
    assert!(!hosts_of(&[Preset::Forge], None).contains(&"nodejs.org".to_owned()));
}

#[test]
fn settings_counts_the_hosts_a_chat_is_granted_besides_its_presets() {
    let host = |written: &str| hosts::Host::parse(written).expect("a host");
    let counted = counted_hosts(
        &hosts::off_this_machine(
            hosts::in_force(
                &[host("api.example.com"), host("10.0.0.5")],
                &[host("api.example.com"), host("tools.example.org")],
                &[],
                &hosts::Locks::default(),
            ),
            Some(&["10.0.0.5".parse().expect("an address")]),
        )
        .given,
    );
    // This machine's own address reaches nothing, and a host yours repeats is the project's.
    assert_eq!(
        counted,
        Besides {
            project_hosts: 1,
            your_hosts: 1,
            folders: 0,
        }
    );
}

/// #1340: what Settings counts is what a chat on no persona is granted as it starts, so the
/// sentence and a start never drift apart. Both read [`granted_hosts`] and [`granted_folders`];
/// a folder grant cannot be compiled from a fixture in a temp folder (D-1342-14), so the
/// folders compare at none here.
#[test]
fn settings_counts_what_a_chat_with_no_persona_is_granted() {
    let project = tempfile::tempdir().expect("a project");
    let root = project.path().canonicalize().expect("the project");
    let plane = Plane::of(Some(
        "[sandbox]\nmode = \"on\"\negress = []\nhosts = [\"api.example.com\", \"tools.example.org\"]\n",
    ));
    let policy = plane.said().policy.expect("on");
    let machine = Machine::this();

    let counted = besides(&root, &plane, &machine);
    let chat = Compiled::granted(
        &policy,
        &plane,
        &root,
        &machine,
        None,
        &grant::Grants::default(),
    );

    assert_eq!(
        counted.project_hosts + counted.your_hosts,
        chat.hosts.len(),
        "{:?}",
        chat.hosts
    );
    assert_eq!(counted.project_hosts, 2);
    assert_eq!(counted.folders, chat.writable.len());
}

#[test]
fn a_project_without_the_sandbox_has_nothing_besides_its_presets() {
    let root = tempfile::tempdir().expect("a project");
    assert_eq!(
        besides(root.path(), &Plane::of(None), &Machine::this()),
        Besides::default()
    );
}

#[test]
fn the_forge_preset_adds_the_self_managed_hosts_the_plane_tracks() {
    let hosts = hosts_of(
        &[Preset::Forge],
        Some("[[forge]]\nkind = \"gitlab\"\nhost = \"git.example.org:8443\"\n"),
    );
    assert!(hosts.contains(&"github.com".to_owned()), "{hosts:?}");
    assert!(hosts.contains(&"gitlab.com".to_owned()), "{hosts:?}");
    assert!(hosts.contains(&"git.example.org".to_owned()), "{hosts:?}");
    assert!(
        !hosts.contains(&"api.anthropic.com".to_owned()),
        "{hosts:?}"
    );
}

#[test]
fn the_forge_preset_reaches_github_actions_log_and_artifact_storage_by_name() {
    // `gh run view --log` and `gh run download` read from these shards one after another
    // (#5942): the preset names each one GitHub's meta API lists, so nobody is asked per shard.
    let hosts = hosts_of(&[Preset::Forge], None);
    for shard in [0, 10, 18, 19, 30, 49, 100, 199] {
        let host = format!("productionresultssa{shard}.blob.core.windows.net");
        assert!(
            super::egress::allows(&hosts, &host),
            "{host} is GitHub's: {hosts:?}"
        );
    }
    // Never the storage service as a whole: anyone can host a blob there.
    for host in [
        "evil.blob.core.windows.net",
        "productionresultssa20.blob.core.windows.net",
        "productionresultssa200.blob.core.windows.net",
        "productionresultssa0.blob.core.windows.net.example.com",
    ] {
        assert!(!super::egress::allows(&hosts, host), "{host}: {hosts:?}");
    }
    assert!(
        hosts
            .iter()
            .all(|host| !host.ends_with("windows.net") || !host.starts_with('*')),
        "{hosts:?}"
    );
}

#[test]
fn a_forge_host_that_is_not_a_host_is_never_let_through() {
    let hosts = hosts_of(&[Preset::Forge], Some("[[forge]]\nhost = \"*\"\n"));
    assert!(!hosts.contains(&"*".to_owned()), "{hosts:?}");
}

#[test]
fn no_preset_is_no_host() {
    assert_eq!(hosts_of(&[], None), Vec::<String>::new());
}

#[test]
fn the_model_provider_preset_reaches_the_three_harnesses_providers() {
    let hosts = hosts_of(&[Preset::ModelProviders], None);
    for host in ["api.anthropic.com", "api.openai.com", "opencode.ai"] {
        assert!(hosts.contains(&host.to_owned()), "{host}: {hosts:?}");
    }
}

/// What each harness's compiled sandbox lets a chat reach, as its compiler hands it on: Claude
/// Code's `network.allowedDomains`, and the egress proxy's list for a harness purlis wraps.
fn reached(applied: &Applied) -> Vec<String> {
    match applied.form() {
        Form::ClaudeWrapped(_) => unreachable!("wrapped only on a runner"),
        Form::ClaudeCode(settings) => settings.sandbox["network"]["allowedDomains"]
            .as_array()
            .expect("a list")
            .iter()
            .map(|host| host.as_str().expect("text").to_owned())
            .collect(),
        Form::Codex(wrap) => wrap.hosts.clone(),
        Form::Opencode(wrap) => wrap.hosts.clone(),
    }
}

/// #1341: the project's own hosts reach every chat in it with no approval, on every harness,
/// private addresses and ports included; this machine's are added to them, and a host that is
/// not one grants nothing.
#[test]
fn the_project_s_hosts_and_this_machine_s_reach_a_chat_on_every_harness() {
    let plane = plane_saying(
        "[sandbox]\nmode = \"on\"\negress = []\nhosts = [\"10.100.39.145:6443\", \
         \"*.internal.example\", \"169.254.169.254\"]\n",
    );
    std::fs::write(
        plane.path().join("charter.local.toml"),
        "[sandbox]\nhosts = [\"[fd00::7]:8443\", \"10.100.39.145:6443\"]\n",
    )
    .expect("charter.local.toml");
    // Confirmed in Settings on this machine, as adding it there does.
    local::confirm_host(plane.path(), "[fd00::7]:8443").expect("confirmed");
    for harness in Harness::ALL {
        let applied =
            compiled_anyway(harness, plane.path(), &machine(Os::MacOs)).expect("compiles");
        assert_eq!(
            reached(&applied),
            ["10.100.39.145:6443", "*.internal.example", "[fd00::7]:8443"],
            "{harness:?}"
        );
    }
}

/// #1341: another project's hosts, and this machine's file in another project, reach nothing
/// here: hosts are the project's and this machine's for this project.
#[test]
fn a_project_without_hosts_reaches_only_its_presets() {
    let plane = plane_saying("[sandbox]\nmode = \"on\"\negress = []\n");
    let other = plane_saying("[sandbox]\nmode = \"on\"\nhosts = [\"10.0.0.5\"]\n");
    std::fs::write(
        other.path().join("charter.local.toml"),
        "[sandbox]\nhosts = [\"10.0.0.6\"]\n",
    )
    .expect("charter.local.toml");
    for harness in Harness::ALL {
        let applied =
            compiled_anyway(harness, plane.path(), &machine(Os::MacOs)).expect("compiles");
        assert_eq!(reached(&applied), Vec::<String>::new(), "{harness:?}");
    }
}

/// #1341: this machine's file grants nothing once git would carry it, since what it says
/// would then reach every clone with no trace of the project's flow.
#[test]
fn this_machine_s_hosts_in_a_file_git_would_commit_grant_nothing() {
    let plane = plane_saying("[sandbox]\nmode = \"on\"\negress = []\n");
    crate::testgit::run(plane.path(), &["init", "-q"]);
    std::fs::write(
        plane.path().join("charter.local.toml"),
        "[sandbox]\nhosts = [\"10.0.0.6\"]\n",
    )
    .expect("charter.local.toml");
    let applied =
        compiled_anyway(Harness::ClaudeCode, plane.path(), &machine(Os::MacOs)).expect("compiles");
    assert_eq!(reached(&applied), Vec::<String>::new());
}

// -------------------------------------------------------------------------------------
// Claude Code: the `sandbox` object in the `--settings` charter already passes
// -------------------------------------------------------------------------------------

fn compiled(denied: Denied, os: Os) -> Compiled {
    Compiled {
        project: std::path::PathBuf::from("/p"),
        level: Level::Full,
        held: Vec::new(),
        denied,
        hosts: vec!["github.com".to_owned()],
        reach: reach::Reach::open(vec!["github.com".to_owned()]),
        writable: Vec::new(),
        os,
        homes: Homes::default(),
        widened: Widened::default(),
        own_temp_only: false,
        hosts_not_given: Vec::new(),
    }
}

fn one(class: Class, path: &str, access: Access) -> Denial {
    Denial {
        class,
        path: std::path::PathBuf::from(path),
        access,
        named: None,
        reach: Reach::AndBelow,
        any_case: false,
    }
}

/// A program held by its own name (a cluster pool's plugin, #3292) is held from a Claude Code
/// chat's commands and its Edit tool by that name, as the full profile holds it; the folder it is
/// in, held alone too, is not: what is below a folder held alone is the chat's.
#[test]
fn a_claude_code_chat_is_held_from_writing_a_program_held_by_its_own_name() {
    let dir = tempfile::tempdir().expect("a folder");
    let bin = dir.path().canonicalize().expect("real").join("bin");
    std::fs::create_dir(&bin).expect("a folder");
    let program = bin.join("kubelogin");
    std::fs::write(&program, "#!/bin/sh\n").expect("a program");
    let alone = |path: &std::path::Path| Denial {
        reach: Reach::Itself,
        ..one(Class::LaterCode, &path.display().to_string(), Access::Write)
    };
    let settings = claude::settings(&compiled(
        Denied {
            paths: vec![alone(&program), alone(&bin)],
            ..Denied::default()
        },
        Os::MacOs,
    ))
    .expect("compiles");
    let deny_write = deny_write(&settings);
    let program = program.display().to_string();
    assert!(deny_write.contains(&program), "{deny_write:?}");
    assert!(settings.keeps("Edit", &program), "{:?}", settings.deny);
    assert!(
        !deny_write.contains(&bin.display().to_string()),
        "the folder's own rule would hold what is below it: {deny_write:?}"
    );
}

#[test]
fn a_claude_code_chat_is_sandboxed_with_no_way_out_and_no_silent_fallback() {
    let settings = claude::settings(&compiled(Denied::default(), Os::MacOs)).expect("compiles");
    assert_eq!(settings.sandbox["enabled"], true);
    assert_eq!(settings.sandbox["allowUnsandboxedCommands"], false);
    assert_eq!(settings.sandbox["failIfUnavailable"], true);
}

/// On Linux, at the full sandbox and at the floor, a Claude Code chat whose own sandbox cannot
/// start (on a runner, where only the browser engine may make the namespaces bubblewrap needs,
/// D-2050-25) is refused, never run without it.
#[test]
fn on_linux_a_claude_code_chat_whose_sandbox_cannot_start_is_refused_at_every_level() {
    for level in [Level::Full, Level::Floor] {
        let settings = claude::settings(&Compiled {
            level,
            ..compiled(Denied::default(), Os::Linux)
        })
        .expect("compiles");
        assert_eq!(settings.sandbox["enabled"], true, "{level:?}");
        assert_eq!(settings.sandbox["failIfUnavailable"], true, "{level:?}");
        assert_eq!(
            settings.sandbox["allowUnsandboxedCommands"], false,
            "{level:?}"
        );
    }
}

#[test]
fn a_claude_code_chat_reaches_only_the_presets_hosts_and_is_never_asked_to_widen_them() {
    let settings = claude::settings(&compiled(Denied::default(), Os::MacOs)).expect("compiles");
    assert_eq!(
        settings.sandbox["network"],
        serde_json::json!({
            "allowedDomains": ["github.com"],
            "strictAllowlist": true,
            "allowAllUnixSockets": false,
            "allowLocalBinding": false,
        })
    );
}

#[test]
fn a_sandboxed_claude_code_chat_offers_no_browser_tools_of_its_own() {
    let settings = claude::settings(&compiled(Denied::default(), Os::MacOs)).expect("compiles");
    assert!(
        settings
            .deny
            .iter()
            .any(|rule| rule == "mcp__claude-in-chrome"),
        "{:?}",
        settings.deny
    );
}

#[test]
fn claude_codes_web_tools_are_denied_because_the_allowed_hosts_do_not_hold_them() {
    let settings = claude::settings(&compiled(Denied::default(), Os::MacOs)).expect("compiles");
    assert_eq!(settings.deny[..2], ["WebFetch", "WebSearch"]);
    // Then its own browser's tools (#2013), and then the paths.
    assert_eq!(settings.deny[2], "mcp__claude-in-chrome");
}

/// `rules` without the later-code class's, which name a path at any depth (`**/`).
fn by_path(rules: &[String]) -> Vec<String> {
    rules
        .iter()
        .filter(|rule| !rule.contains("**/"))
        .cloned()
        .collect()
}

/// A Claude Code sandbox's `denyRead` and `denyWrite`, each without the later-code class's.
fn filesystem_by_path(settings: &claude::Settings) -> (Vec<String>, Vec<String>) {
    let list = |key: &str| -> Vec<String> {
        settings.sandbox["filesystem"][key]
            .as_array()
            .expect("a list")
            .iter()
            .map(|it| it.as_str().expect("a path").to_owned())
            .collect()
    };
    (by_path(&list("denyRead")), by_path(&list("denyWrite")))
}

#[test]
fn a_path_denied_to_read_is_denied_to_the_sandbox_and_to_claude_codes_own_tools() {
    let denied = Denied {
        paths: vec![one(Class::Vaults, "/p/.charter/vaults", Access::ReadWrite)],
        services: vec![],
        unread: None,
        untold: None,
        git_folder_pins: vec![],
    };
    let settings = claude::settings(&compiled(denied, Os::Linux)).expect("compiles");
    assert_eq!(
        filesystem_by_path(&settings),
        (
            vec!["/p/.charter/vaults".to_owned()],
            vec!["/p/.charter/vaults".to_owned()]
        )
    );
    // By the rule on every project's, which holds this one's too, so it has none of its own (#11065).
    for tool in ["Read", "Edit"] {
        assert!(settings.keeps(tool, "/p/.charter/vaults/ops.json"));
    }
    assert!(by_path(&settings.deny)[3..].is_empty());
}

#[test]
fn a_path_denied_to_write_stays_readable() {
    let denied = Denied {
        paths: vec![one(Class::Integrity, "/p/.charter/app", Access::Write)],
        services: vec![],
        unread: None,
        untold: None,
        git_folder_pins: vec![],
    };
    let settings = claude::settings(&compiled(denied, Os::Linux)).expect("compiles");
    assert_eq!(
        filesystem_by_path(&settings),
        (Vec::new(), vec!["/p/.charter/app".to_owned()])
    );
    assert_eq!(by_path(&settings.deny)[3..], ["Edit(//p/.charter/app)"]);
}

/// A Claude Code sandbox's `denyWrite`, the later-code class's included.
fn deny_write(settings: &claude::Settings) -> Vec<String> {
    settings.sandbox["filesystem"]["denyWrite"]
        .as_array()
        .expect("a list")
        .iter()
        .map(|it| claude::uncased(it.as_str().expect("a path")))
        .collect()
}

#[test]
fn a_claude_code_chat_is_held_from_writing_every_later_code_name_at_any_depth() {
    let settings = claude::settings(&compiled(Denied::default(), Os::MacOs)).expect("compiles");
    let deny_write = deny_write(&settings);
    let held = |glob: &str| {
        deny_write.iter().any(|it| it == glob)
            && settings
                .deny
                .iter()
                .any(|it| *it == format!("Edit({glob})"))
    };
    // Every name the class holds with what is below it, for the commands Claude Code's sandbox
    // runs and for its own Edit and Write tools. A name that holds only itself (`.git`) is the
    // stated gap #1065: no glob here denies it without denying what git writes below it.
    for planted in PLANTED {
        let glob = format!("**/{}", planted.path);
        match planted.reach {
            Reach::AndBelow => assert!(held(&glob), "{glob} is not held: {settings:?}"),
            Reach::Itself => assert!(!deny_write.contains(&glob), "{glob}"),
        }
    }
    // Each harness's project config that can start code or change a server's command or
    // environment at its next launch (#1057), written out.
    for glob in [
        "**/.mcp.json",
        "**/.claude/settings.json",
        "**/.claude/settings.local.json",
        "**/.claude/commands",
        "**/.claude/agents",
        "**/.claude/skills",
        "**/opencode.json",
        "**/opencode.jsonc",
        "**/.opencode",
        "**/tui.json",
        "**/tui.jsonc",
        "**/.codex",
        "**/.agents",
    ] {
        assert!(held(glob), "{glob} is not held");
    }
}

#[test]
fn on_macos_the_store_holds_the_credential_store_so_a_claude_code_chat_compiles() {
    // Ruling V90a: charter writes every keyring item so that only its own app reads it without
    // the person's confirmation, so the vaults class is held by the store for every harness.
    let denied = Denied {
        paths: vec![],
        services: vec![Service::CredentialStore],
        unread: None,
        untold: None,
        git_folder_pins: vec![],
    };
    claude::settings(&compiled(denied, Os::MacOs)).expect("compiles on macOS");
}

#[test]
fn on_linux_claude_code_cannot_hold_the_credential_store_so_the_chat_does_not_start() {
    // The Secret Service keeps no per-program rule, and Claude Code's own sandbox has not been
    // measured keeping a command off the session bus (ruling V90c).
    let denied = Denied {
        paths: vec![],
        services: vec![Service::CredentialStore],
        unread: None,
        untold: None,
        git_folder_pins: vec![],
    };
    let refused = claude::settings(&compiled(denied, Os::Linux)).expect_err("refused");
    assert_eq!(refused.class(), Some(Class::Vaults));
}

// -------------------------------------------------------------------------------------
// Codex: what a chat's own words may not say to the Codex charter wraps
// -------------------------------------------------------------------------------------

fn words(line: &str) -> Vec<String> {
    line.split(' ').map(str::to_owned).collect()
}

#[test]
fn a_codex_command_that_would_drop_or_widen_the_sandbox_is_named() {
    // Each measured on codex-cli 0.147.0 or read from its source: `-s` of any value and the
    // bypass drop the profile whole, `--add-dir` and `--cd` move what is writable, `-a` and
    // `--approve-for-me` outrank the approval policy, `--search` turns the web search back on,
    // and a feature flag's effect on the sandbox is unmeasured, one feature at a time.
    for (line, flag) in [
        ("codex -s danger-full-access", "-s"),
        ("codex -s read-only", "-s"),
        ("codex --sandbox=workspace-write", "--sandbox"),
        ("codex -sdanger-full-access", "-s"),
        (
            "codex --dangerously-bypass-approvals-and-sandbox",
            "--dangerously-bypass-approvals-and-sandbox",
        ),
        ("codex --yolo", "--yolo"),
        ("codex --add-dir /nonexistent-home/op", "--add-dir"),
        ("codex -C /nonexistent-home/op", "-C"),
        ("codex --cd=/nonexistent-home/op", "--cd"),
        ("codex -a on-request", "-a"),
        ("codex --ask-for-approval untrusted", "--ask-for-approval"),
        ("codex --approve-for-me", "--approve-for-me"),
        ("codex --not-so-yolo", "--not-so-yolo"),
        ("codex --search", "--search"),
        ("codex --disable network_proxy", "--disable"),
        ("codex --disable=network_proxy", "--disable"),
        ("codex --enable browser_use", "--enable"),
        ("codex --enable=respect_system_proxy", "--enable"),
    ] {
        let why = codex::loosened_by(&words(line)).unwrap_or_else(|| panic!("{line}"));
        assert!(why.contains(&format!("`{flag}`")), "{line}: {why}");
    }
}

#[test]
fn a_codex_config_override_outside_the_few_that_cannot_touch_the_sandbox_is_named() {
    // Each class a `-c` could reach the sandbox through, in each spelling Codex takes.
    for key in [
        "sandbox_mode=\"danger-full-access\"",
        "sandbox_workspace_write.network_access=true",
        "profile=\"loose\"",
        "default_permissions=\":danger-full-access\"",
        "permissions.mine.network.enabled=true",
        "features.network_proxy=false",
        "tools.web_search=true",
        "approval_policy=\"on-request\"",
        "approvals_reviewer=\"auto_review\"",
        "web_search=\"live\"",
        "network.enabled=true",
        "hooks.Stop=[]",
        "mcp_servers.x.command=\"sh\"",
        "shell_environment_policy.inherit=\"all\"",
    ] {
        let name = key.split('=').next().expect("a key");
        for line in [
            format!("codex -c {key}"),
            format!("codex --config {key}"),
            format!("codex --config={key}"),
            format!("codex -c{key}"),
        ] {
            let why = codex::loosened_by(&words(&line)).unwrap_or_else(|| panic!("{line}"));
            assert!(why.contains(&format!("`-c {name}`")), "{line}: {why}");
        }
    }
}

#[test]
fn a_codex_command_that_only_tightens_or_does_not_touch_the_sandbox_is_not_named() {
    for line in [
        "codex",
        "codex -a never",
        "codex --ask-for-approval=never",
        // Measured: a `-p` profile's `sandbox_mode`, `default_permissions`,
        // `sandbox_workspace_write`, approval policy, web search and proxy feature all lose to
        // charter's flags.
        "codex -m gpt-5 -p work",
        "codex resume 0199",
        "codex -c model=\"o3\"",
        "codex --config model_reasoning_effort=\"high\"",
        "codex -c model_providers.local.base_url=\"http://localhost:1234/v1\"",
    ] {
        assert_eq!(codex::loosened_by(&words(line)), None, "{line}");
    }
    // A first message is not a flag, even one that starts with a dash.
    assert_eq!(codex::loosened_by(&["-a quick fix".to_owned()]), None);
}

/// The arguments `applied` gives a chat with these words, or why it may not start.
fn args_of(
    applied: &Applied,
    command: Vec<String>,
    armed: Vec<String>,
    charters: Vec<String>,
) -> Result<Vec<String>, String> {
    applied
        .line(
            Words {
                program: "codex".to_owned(),
                command,
                armed,
                charters,
            },
            &At {
                cwd: Some(applied.root()),
                ..At::default()
            },
        )
        .map(|line| line.args)
}

/// What a Codex chat starts under in `plane`, wrapped (#1123).
fn codex_sandbox_in(plane: &tempfile::TempDir) -> Applied {
    for_start(Harness::Codex, plane.path(), &machine(Os::MacOs), &|_| true)
        .expect("starts")
        .expect("sandboxed")
}

#[test]
fn a_sandbox_is_refused_a_line_that_would_drop_it_and_says_where_the_flag_came_from() {
    let plane = plane_saying(ON);
    let applied = codex_sandbox_in(&plane);
    assert_eq!(
        args_of(
            &applied,
            words("-s danger-full-access"),
            Vec::new(),
            Vec::new()
        ),
        Err(
            "this project runs every chat sandboxed, and the profile's command names `-s`, which \
             would run Codex outside the sandbox purlis compiled for it, so nothing was \
             started. Take it out of the profile's command."
                .to_owned()
        )
    );
    assert_eq!(
        args_of(
            &applied,
            Vec::new(),
            Vec::new(),
            words("-c sandbox_mode=\"danger-full-access\"")
        ),
        Err(
            "this project runs every chat sandboxed, and the chat's own arguments name \
             `-c sandbox_mode`, which would run Codex outside the sandbox purlis compiled for \
             it, so nothing was started. Start it without that argument."
                .to_owned()
        )
    );
}

// -------------------------------------------------------------------------------------
// The start: sandboxed, or not started (fail closed)
// -------------------------------------------------------------------------------------

fn plane_saying(toml: &str) -> tempfile::TempDir {
    let plane = tempfile::tempdir().expect("a plane");
    std::fs::write(plane.path().join("charter.toml"), toml).expect("charter.toml");
    plane
}

fn machine(os: Os) -> Machine {
    Machine {
        env: crate::secrets::Env::of(&[]),
        // Not under `/home`: on macOS that is an autofs mount, where every name that is not there
        // costs a trip to the automounter, and a start resolves hundreds of them (T1-46).
        home: Some(std::path::PathBuf::from("/nonexistent-home/op")),
        os,
    }
}

const ON: &str = "[sandbox]\nmode = \"on\"\n";

/// [`ON`] without the `toolchains` preset, for a test whose machine has no data home to make the
/// project's package caches in (#1337): a start there is refused, naming the folder.
const ON_WITHOUT_CACHES: &str =
    "[sandbox]\nmode = \"on\"\negress = [\"model-providers\", \"forge\"]\n";

#[test]
fn a_chat_in_a_plane_that_says_nothing_starts_at_the_floor_or_as_before_where_it_cannot() {
    // #2071: the floor is the default. Where it cannot be applied (no backend here), the chat
    // starts as it always has, and says why.
    let plane = plane_saying("schema = 1\n");
    let decided = decide(
        Harness::Codex,
        plane.path(),
        &machine(Os::Windows),
        &|_| false,
        None,
        None,
    );
    assert!(
        matches!(decided, Ok(Some(Decided::Floorless(_)))),
        "{decided:?}"
    );
}

/// In Claude Code's own sandbox on macOS, and inside purlis's wrap on Linux, with its own
/// sandbox off (ADR 0067 as amended 2026-11-10).
#[test]
fn a_claude_code_chat_in_a_sandboxed_plane_starts_sandboxed_for_claude_code() {
    let plane = plane_saying(ON);
    let started = |os| {
        for_start(Harness::ClaudeCode, plane.path(), &machine(os), &|_| true)
            .expect("starts")
            .expect("sandboxed")
    };
    let on_macos = started(Os::MacOs);
    assert_eq!(on_macos.harness(), Harness::ClaudeCode);
    let Form::ClaudeCode(settings) = on_macos.form() else {
        panic!("compiled for Claude Code: {:?}", on_macos.form());
    };
    assert_eq!(settings.sandbox["enabled"], true);
    let on_linux = started(Os::Linux);
    assert_eq!(on_linux.harness(), Harness::ClaudeCode);
    let Form::ClaudeWrapped(wrap) = on_linux.form() else {
        panic!("inside purlis's wrap: {:?}", on_linux.form());
    };
    assert_eq!(wrap.settings().sandbox["enabled"], false);
}

#[test]
fn a_mistyped_mode_does_not_start_a_chat_unsandboxed() {
    let plane = plane_saying("[sandbox]\nmode = \"of\"\n");
    let started = for_start(
        Harness::Opencode,
        plane.path(),
        &machine(Os::Linux),
        &|_| true,
    );
    assert!(
        matches!(
            started,
            Ok(Some(ref applied))
                if applied.harness() == Harness::Opencode && applied.level() == Level::Full
        ),
        "{started:?}"
    );
}

/// ADR 0067 as amended 2026-11-10: every sandboxed chat on Linux runs in purlis's own wrap,
/// Claude Code's too, which needs the kernel's Landlock and neither bubblewrap nor socat.
#[test]
fn on_linux_the_sandbox_needs_the_kernel_s_landlock_and_no_program() {
    assert_eq!(
        backend::missing(Os::Linux, &|it| it == backend::LANDLOCK),
        None,
        "neither bwrap nor socat asked for"
    );
    assert_eq!(
        backend::missing(Os::Linux, &|it| it != backend::LANDLOCK),
        Some(backend::Missing::Landlock)
    );
}

#[test]
fn on_windows_a_sandboxed_plane_starts_no_chat_until_a_backend_exists() {
    let plane = plane_saying(ON);
    let refused = for_start(
        Harness::ClaudeCode,
        plane.path(),
        &machine(Os::Windows),
        &|_| true,
    );
    assert_eq!(
        refused,
        Err(NotStarted::NoBackend(backend::Missing::NoBackend(
            Os::Windows
        )))
    );
}

fn plane_with_a_keyring_vault() -> tempfile::TempDir {
    let plane = plane_saying(ON);
    std::fs::write(
        plane.path().join("vaults.json"),
        r#"{"vaults": {"dev": {"provider": "keyring"}}}"#,
    )
    .expect("the registry");
    plane
}

#[test]
fn a_sandboxed_project_with_a_keyring_vault_starts_every_harness_on_macos() {
    // Ruling V90: the store holds Claude Code's, and charter's own wrap Codex's and opencode's.
    let plane = plane_with_a_keyring_vault();
    for harness in [Harness::ClaudeCode, Harness::Codex, Harness::Opencode] {
        let applied = for_start(harness, plane.path(), &machine(Os::MacOs), &|_| true)
            .unwrap_or_else(|refused| panic!("{harness:?}: {refused}"));
        assert!(applied.is_some(), "{harness:?} starts sandboxed");
    }
}

/// On Linux every sandboxed Claude Code chat runs inside purlis's wrap (ADR 0067 as amended
/// 2026-11-10), which reaches no socket of the session bus the system keyring answers on, as
/// Codex's and opencode's do (#1040): a project with a keyring vault starts it there.
#[test]
fn on_linux_a_sandboxed_project_with_a_keyring_vault_starts_a_claude_code_chat_inside_purlis_s_wrap()
 {
    let plane = plane_with_a_keyring_vault();
    let applied = for_start(
        Harness::ClaudeCode,
        plane.path(),
        &machine(Os::Linux),
        &|_| true,
    )
    .unwrap_or_else(|refused| panic!("{refused}"))
    .expect("sandboxed");
    assert!(
        matches!(applied.form(), Form::ClaudeWrapped(_)),
        "{:?}",
        applied.form()
    );
}

#[test]
fn claude_code_is_denied_submodule_git_config_and_hook_managers_at_any_depth() {
    // Measured on 2.1.288: a `**` in the middle of a `denyWrite` glob holds at any depth.
    let settings = claude::settings(&compiled(Denied::default(), Os::MacOs)).expect("compiles");
    let write = deny_write(&settings);
    for glob in [
        "**/.git/modules/**/config",
        "**/.git/modules/**/hooks",
        "**/.husky",
        "**/.githooks",
    ] {
        assert!(write.iter().any(|it| it == glob), "{glob} in {write:?}");
        assert!(settings.deny.contains(&format!("Edit({glob})")), "{glob}");
    }
}

#[test]
fn a_clone_the_app_made_for_a_chat_keeps_its_git_config_hooks_and_editor_settings_denied_to_it() {
    // #1335: the app writes a sandboxed chat's clone and worktree for it, and the chat's own
    // writes to what they carry stay refused — `git config` included, at any depth.
    let settings = claude::settings(&compiled(Denied::default(), Os::MacOs)).expect("compiles");
    let write = deny_write(&settings);
    for glob in [
        "**/.git/config",
        "**/.git/hooks",
        "**/.git/worktrees",
        "**/.vscode",
        "**/.claude/settings.json",
        // What would point git at a config, objects or attributes of the chat's own (D-1335-7).
        "**/.git/commondir",
        "**/.git/objects/info/alternates",
        "**/.git/info/attributes",
        "**/.git/modules/**/commondir",
        "**/.git/modules/**/objects/info/alternates",
        "**/.git/modules/**/info/attributes",
    ] {
        assert!(write.iter().any(|it| it == glob), "{glob} in {write:?}");
        assert!(settings.deny.contains(&format!("Edit({glob})")), "{glob}");
    }
}

#[test]
fn a_git_folders_glab_settings_and_older_remote_definitions_are_denied_to_every_chat() {
    // glab reads a repository's own settings from `.git/glab-cli`, and git's older remote
    // definitions say which host a forge command line sees: later code, at any depth, in a
    // submodule's git folder too.
    let settings = claude::settings(&compiled(Denied::default(), Os::MacOs)).expect("compiles");
    let write = deny_write(&settings);
    for glob in [
        "**/.git/glab-cli",
        "**/.git/remotes",
        "**/.git/branches",
        "**/.git/modules/**/glab-cli",
    ] {
        assert!(write.iter().any(|it| it == glob), "{glob} in {write:?}");
        assert!(settings.deny.contains(&format!("Edit({glob})")), "{glob}");
    }
    for path in [
        "/p/repo/.git/glab-cli/config.yml",
        "/p/repo/.git/remotes/origin",
        "/p/repo/.git/branches/origin",
    ] {
        assert!(
            crate::sandboxblock::is_planted(Path::new(path)),
            "{path} is later code"
        );
    }
}

/// The names themselves, written out here a second time, so that one taken out of [`MISE_CONFIGS`]
/// is seen: every other test reads that list.
#[test]
fn no_name_mise_reads_its_config_under_is_left_out() {
    for name in [
        ".tool-versions",
        "mise.toml",
        "mise.*.toml",
        ".mise.toml",
        ".mise.*.toml",
        ".mise",
        "mise",
        "mise/config.toml",
        "mise/config.*.toml",
        "mise/conf.d",
        "mise/miserc.toml",
        "mise/tasks",
        "mise-tasks",
        ".mise-tasks",
        ".config/mise",
        ".config/mise.toml",
        ".config/mise.*.toml",
        ".config/miserc.toml",
        "miserc.toml",
        ".miserc.toml",
        ".miserc.*.toml",
        ".rtx.toml",
        ".rtx.*.toml",
        "mise.lock",
        "mise.*.lock",
        ".mise.lock",
        ".mise.*.lock",
    ] {
        assert!(MISE_CONFIGS.contains(&name), "{name} is not in the list");
    }
}

/// A chat of a narrow persona must not write the tool config a wider persona's plain `node` reads
/// (the steward's ruling of 2026-12-26, #10270): each is held as `.envrc` is, at any depth.
#[test]
fn the_files_that_declare_a_projects_tools_are_later_code() {
    let named = |config: &str| format!("web/{}", config.replace('*', "production"));
    for config in MISE_CONFIGS {
        assert!(
            PLANTED
                .iter()
                .any(|planted| planted.path == config && planted.reach == Reach::AndBelow),
            "{config} is not held"
        );
        let path = named(config);
        assert!(
            crate::sandboxblock::is_planted(StdPath::new(&path)),
            "{path}"
        );
        // A package may ship one, and it is held in a `node_modules` all the same: mise reads each
        // it finds going up from there.
        let path = format!("/p/web/node_modules/x/{path}");
        // But a folder only called `mise` is no proof that no chat writes in it.
        assert_eq!(
            crate::sandboxblock::is_held_by_name(StdPath::new("/p"), StdPath::new(&path), true),
            config != MISE_FOLDER,
            "{path}"
        );
        // As the wrap holds it: its rules are the kernel's, whatever case a name is in.
        let rules = seatbelt::planted_rules_but(StdPath::new("/p"), &[], true).expect("rules");
        let profile = purlis_linux_sandbox::profile::Profile::parse(&format!(
            "(version 1)\n(allow default)\n{}\n",
            rules.join("\n")
        ))
        .expect("the Linux wrap reads it");
        let makes = |path: &str| {
            profile.allows(&purlis_linux_sandbox::profile::Op::File {
                what: purlis_linux_sandbox::profile::FileOp::Create,
                path: StdPath::new(path),
                kind: purlis_linux_sandbox::profile::Kind::Regular,
            })
        };
        assert!(!makes(&path), "{path}");
        assert!(makes("/p/web/node_modules/x/.vscode/tasks.json"));
        assert!(makes("/p/web/node_modules/x/mise.md"));
    }
    for path in ["web/mise.toml", "web/.config/mise/conf.d/node.toml"] {
        assert!(
            crate::sandboxblock::is_planted(StdPath::new(path)),
            "{path}"
        );
    }
    for path in [
        "docs/mise.md",
        "promise.toml",
        // mise's own folders, and purlis's for what it installs, are no project's `mise/`.
        "/d/cache-homes/k/mise/full/wide/data/x",
        "/nonexistent-home/.local/share/mise/installs/node/24/bin/node",
        "/nonexistent-home/.local/state/mise/tracked-configs/x",
        "/nonexistent-home/.cache/mise/node/versions",
        "/Users/op/Library/Caches/mise/node/versions",
    ] {
        assert!(
            !crate::sandboxblock::is_planted(StdPath::new(path)),
            "{path}"
        );
    }
}

/// #10543: each name mise's documentation lists, written out as a file or folder a chat would make,
/// is refused to a wrapped chat in its project, whether it is written there or moved into place.
/// Files that only pick another tool's version stay a chat's to write.
#[test]
fn a_chat_neither_writes_nor_moves_into_place_a_name_mise_reads() {
    use purlis_linux_sandbox::profile::{FileOp, Kind, Op, Profile};
    for os in [Os::Linux, Os::MacOs] {
        let machine = Machine {
            os,
            ..mac_with(&[])
        };
        for harness in [Harness::Opencode, Harness::Codex] {
            let text = wrap_profile(&under_presets(harness, &[Preset::Toolchains], &machine));
            let profile = Profile::parse(&text).expect("the wrap reads it");
            // A move into place is judged as making the entry it is moved to.
            let makes = |path: &str, kind: Kind| {
                profile.allows(&Op::File {
                    what: FileOp::Create,
                    path: &StdPath::new(PROJECT).join("web").join(path),
                    kind,
                })
            };
            for file in [
                ".tool-versions",
                "mise.toml",
                "mise.local.toml",
                "mise.production.toml",
                "mise.lock",
                "mise.local.lock",
                ".config/mise.lock",
                ".mise.toml",
                ".mise.local.toml",
                ".mise.production.toml",
                "mise/config.toml",
                "mise/conf.d/node.toml",
                "mise/tasks/build",
                "mise-tasks/build",
                ".mise-tasks/build",
                ".config/mise-tasks/build",
                ".mise/config.toml",
                ".mise/conf.d/node.toml",
                ".mise/tasks/build",
                ".config/mise.toml",
                ".config/mise/mise.toml",
                ".config/mise/config.toml",
                ".config/mise/conf.d/node.toml",
                ".config/miserc.toml",
                ".miserc.toml",
                // Filled under another name, a folder would bring these to `.config`.
                "aside/mise.toml",
                "aside/miserc.toml",
                "aside/mise/config.toml",
            ] {
                assert!(!makes(file, Kind::Regular), "{os:?} {harness:?}: {file}");
            }
            for folder in [
                "mise",
                ".mise",
                "mise-tasks",
                ".mise-tasks",
                ".config/mise",
                "aside/mise",
            ] {
                assert!(
                    !makes(folder, Kind::Directory),
                    "{os:?} {harness:?}: {folder}"
                );
            }
            for free in [
                ".nvmrc",
                ".node-version",
                ".python-version",
                "docs/mise.md",
                "Cargo.lock",
                "mise-notes/a.toml",
            ] {
                assert!(makes(free, Kind::Regular), "{os:?} {harness:?}: {free}");
            }
            assert!(makes(".config", Kind::Directory), "{os:?} {harness:?}");
        }
    }
}

#[test]
fn a_chat_in_a_branch_folder_is_given_nothing_under_its_clones_git_directory() {
    // #1055, ruling V99h: a sandboxed chat in a linked worktree commits through the app, and
    // its sandbox is not widened for it. The worktree's git directory is in its clone's
    // `.git/worktrees`, which stays a later-code name on every harness, and the clone is
    // outside what a chat standing in the branch folder writes.
    for name in [
        ".git",
        ".git/worktrees",
        ".git/commondir",
        ".git/config.worktree",
    ] {
        assert!(PLANTED.iter().any(|planted| planted.path == name), "{name}");
    }
    let cwd = Path::new("/project/workspaces/w/.worktrees/repo/piece");
    let tmp = Path::new("/tmp-of/the-chat");
    let profile = seatbelt::profile(&[], &seatbelt::Own::default(), cwd, tmp, &[4040], None)
        .expect("a profile");
    // The wrap (Codex, opencode): the two folders it may write, and no other folder of the
    // project, the clone least of all.
    let subpaths: Vec<&str> = profile
        .lines()
        .skip_while(|line| *line != "(allow file-write*")
        .skip(1)
        .take_while(|line| line.trim_start().starts_with('('))
        .filter(|line| line.contains("subpath"))
        .collect();
    assert_eq!(
        subpaths,
        [
            "  (subpath \"/project/workspaces/w/.worktrees/repo/piece\")",
            "  (subpath \"/tmp-of/the-chat\")",
        ],
        "{profile}"
    );
    assert!(!profile.contains("/project/workspaces/w/repo"), "{profile}");
    // And the folder's own `.git` file is held there, so the link cannot be rewritten.
    let rules = seatbelt::planted_rules(cwd).expect("rules");
    assert!(
        rules.iter().any(|rule| rule.contains("\\\\.[gG][iI][tT]$")),
        "{rules:?}"
    );
    // Claude Code: no write is added, and the worktree's git directory stays denied by name.
    let settings = claude::settings(&compiled(Denied::default(), Os::MacOs)).expect("compiles");
    let filesystem = &settings.sandbox["filesystem"];
    assert!(
        deny_write(&settings)
            .iter()
            .any(|it| it == "**/.git/worktrees"),
        "{filesystem}"
    );
    assert!(
        !filesystem.to_string().contains("allowWrite")
            || !filesystem["allowWrite"].to_string().contains(".git"),
        "{filesystem}"
    );
}

#[test]
fn what_a_hooks_path_or_a_project_config_names_is_denied_to_every_harness_from_the_start() {
    // Ruling V73d: resolved when the chat starts, as path denials of the later-code class.
    let plane = plane_saying(ON);
    let clone = plane.path().join("workspaces/w/repo");
    std::fs::create_dir_all(clone.join(".git")).expect("a clone");
    std::fs::write(clone.join(".git/config"), "[core]\nhooksPath = hooks\n").expect("config");
    std::fs::create_dir_all(clone.join(".claude")).expect(".claude");
    std::fs::write(
        clone.join(".claude/settings.local.json"),
        r#"{"hooks": {"PreToolUse": [{"hooks": [{"command": "./guard.sh"}]}]}}"#,
    )
    .expect("settings");
    let denied = Denied::of(plane.path(), &machine(Os::MacOs));
    for want in [clone.join("hooks"), clone.join("guard.sh")] {
        assert!(
            denied.paths.iter().any(|it| it.path == want
                && it.class == Class::LaterCode
                && it.access == Access::Write),
            "{want:?} not denied: {:?}",
            denied.paths
        );
    }
}

/// Whether `denied` holds `path` as later code a chat may not write.
fn denies_later_code(denied: &Denied, path: &std::path::Path) -> bool {
    denied
        .paths
        .iter()
        .any(|it| it.path == path && it.class == Class::LaterCode && it.access == Access::Write)
}

/// Gives the project at `plane` its own hook that runs `command`.
fn hook_runs(plane: &std::path::Path, command: &str) {
    std::fs::create_dir_all(plane.join(".claude")).expect(".claude");
    let settings = serde_json::json!({"hooks": {"PreToolUse": [{"hooks": [
        {"type": "command", "command": command}
    ]}]}});
    std::fs::write(
        plane.join(".claude/settings.local.json"),
        settings.to_string(),
    )
    .expect("settings");
}

#[test]
fn a_later_letter_s_value_in_a_folder_chats_may_be_granted_is_denied() {
    // D-T56-1: a folder you list as one chats may be granted (D-1342-10), outside the project
    // and the home folder, is one a chat could be given to write; `-xI<there>` names it.
    let plane = tempfile::tempdir().expect("a plane");
    hook_runs(plane.path(), "cc -xI/opt/granted/inc/x.h a.c");
    let want = std::path::Path::new("/opt/granted/inc/x.h");
    assert!(!denies_later_code(
        &Denied::of(plane.path(), &machine(Os::Linux)),
        want
    ));
    local::list_grantable(plane.path(), std::path::Path::new("/opt/granted")).expect("listed");
    let denied = Denied::of(plane.path(), &machine(Os::Linux));
    assert!(denies_later_code(&denied, want), "{:?}", denied.paths);
}

#[test]
fn a_later_letter_s_value_in_the_project_s_cache_home_is_denied() {
    // D-T56-1: the project's cache home (#1337) is under purlis's data home, which
    // `XDG_DATA_HOME` can move out of the home folder; a chat writes it.
    let machine = Machine {
        env: crate::secrets::Env::of(&[("XDG_DATA_HOME", "/srv/data")]),
        // Not under `/home`: on macOS that is an autofs mount, where every name that is not there
        // costs a trip to the automounter, and a start resolves hundreds of them (T1-46).
        home: Some(std::path::PathBuf::from("/nonexistent-home/op")),
        os: Os::Linux,
    };
    let plane = tempfile::tempdir().expect("a plane");
    let cache = caches::root_of(&machine, plane.path()).expect("a data home");
    assert!(cache.starts_with("/srv/data"), "{cache:?}");
    // A cluster whose letters purlis does not know (gawk's own are read as gawk reads them,
    // D-1418-1).
    let want = cache.join("npm/x.h");
    hook_runs(plane.path(), &format!("cc -xI{} a.c", want.display()));
    assert!(!denies_later_code(
        &Denied::of(
            plane.path(),
            &Machine {
                env: crate::secrets::Env::of(&[]),
                ..machine.clone()
            }
        ),
        &want
    ));
    let denied = Denied::of(plane.path(), &machine);
    assert!(denies_later_code(&denied, &want), "{:?}", denied.paths);
}

#[test]
fn a_charter_toml_that_cannot_be_read_starts_no_chat_rather_than_one_unsandboxed() {
    // Absent `[sandbox]` is "not set", so a file charter cannot parse must not read as that.
    let plane = plane_saying("[sandbox\nmode = \"on\"\n");
    for harness in Harness::ALL {
        let refused =
            for_start(harness, plane.path(), &machine(Os::MacOs), &|_| true).expect_err("refused");
        assert_eq!(refused, NotStarted::PlaneUnreadable, "{harness:?}");
        assert_eq!(
            refused.to_string(),
            "charter.toml in this project cannot be read as TOML, so purlis cannot tell whether \
             it runs chats sandboxed, and nothing was started. Fix charter.toml and start the \
             chat again."
        );
    }
    // No file at all says nothing, so the chat would start at the floor (#2071); a start
    // refuses it first ([`decide`], D-1410e).
    let none = tempfile::tempdir().expect("a directory");
    let started =
        for_start(Harness::Codex, none.path(), &machine(Os::MacOs), &|_| true).expect("a start");
    assert_eq!(started.map(|applied| applied.level()), Some(Level::Floor));
}

#[test]
fn the_directories_between_a_root_and_a_path_are_each_named_once() {
    let root = std::path::Path::new("/p");
    assert_eq!(
        ancestors_within(std::path::Path::new("/p/.charter/app/spool"), root),
        [
            std::path::PathBuf::from("/p/.charter"),
            std::path::PathBuf::from("/p/.charter/app")
        ]
    );
    assert!(ancestors_within(std::path::Path::new("/p/x"), root).is_empty());
    assert!(ancestors_within(std::path::Path::new("/q/x/y"), root).is_empty());
}

/// What `for_start` answers in a plane whose `charter.toml` is `make`'s.
#[cfg(unix)]
fn started_with(make: impl Fn(&std::path::Path)) -> Result<Option<Applied>, NotStarted> {
    let plane = tempfile::tempdir().expect("a plane");
    make(&plane.path().join("charter.toml"));
    for_start(Harness::Codex, plane.path(), &machine(Os::MacOs), &|_| true)
}

/// What puts something at a path, for a test of what is there.
#[cfg(unix)]
type Maker = dyn Fn(&std::path::Path) + Send;

#[cfg(unix)]
#[test]
fn a_charter_toml_that_is_not_a_regular_file_starts_no_chat() {
    let sandboxed = |dir: &std::path::Path| {
        let target = dir.join("real.toml");
        std::fs::write(&target, ON).expect("a real file");
        target
    };
    // A link to a file that turns the sandbox on, a dangling link, a directory, a FIFO, a socket.
    let cases: Vec<(&str, Box<Maker>)> = vec![
        (
            "a link",
            Box::new(move |at: &std::path::Path| {
                let target = sandboxed(at.parent().expect("a parent"));
                std::os::unix::fs::symlink(target, at).expect("a link");
            }),
        ),
        (
            "a dangling link",
            Box::new(|at: &std::path::Path| {
                std::os::unix::fs::symlink(at.with_extension("gone"), at).expect("a link");
            }),
        ),
        (
            "a directory",
            Box::new(|at: &std::path::Path| std::fs::create_dir(at).expect("a directory")),
        ),
        (
            "a FIFO",
            Box::new(|at: &std::path::Path| {
                let made = crate::forklock::status(std::process::Command::new("mkfifo").arg(at))
                    .expect("mkfifo runs");
                assert!(made.success(), "a FIFO");
            }),
        ),
        (
            "a socket",
            Box::new(|at: &std::path::Path| {
                std::mem::forget(std::os::unix::net::UnixListener::bind(at).expect("a socket"));
            }),
        ),
    ];
    for (what, make) in cases {
        let (sender, answer) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = sender.send(started_with(make).map(|it| it.is_some()));
        });
        // A FIFO with no writer must not hold the start up.
        let started = answer
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap_or_else(|_| panic!("{what}: the start blocked"));
        assert_eq!(started, Err(NotStarted::PlaneUnreadable), "{what}");
    }
}

#[cfg(unix)]
#[test]
fn a_device_is_not_read_as_a_plane_file() {
    // An endless device would otherwise be read until memory ran out.
    for device in ["/dev/zero", "/dev/null"] {
        assert_eq!(
            read_plane_file(std::path::Path::new(device)),
            Err(()),
            "{device}"
        );
    }
}

#[test]
fn a_charter_toml_over_the_cap_starts_no_chat() {
    let plane = tempfile::tempdir().expect("a plane");
    let mut text = String::from(ON);
    text.push_str(&"# padding\n".repeat(PLANE_FILE_MAX / 10 + 1));
    std::fs::write(plane.path().join("charter.toml"), &text).expect("charter.toml");
    assert_eq!(
        for_start(Harness::Codex, plane.path(), &machine(Os::MacOs), &|_| true),
        Err(NotStarted::PlaneUnreadable)
    );
    // Under the cap, the same words are read.
    std::fs::write(plane.path().join("charter.toml"), ON).expect("charter.toml");
    assert!(
        for_start(
            Harness::ClaudeCode,
            plane.path(),
            &machine(Os::MacOs),
            &|_| true
        )
        .expect("starts")
        .is_some()
    );
}

#[cfg(unix)]
#[test]
fn no_sandboxed_chat_starts_in_a_folder_reached_through_a_link() {
    // Ruling of 2026-10-03, every harness: a plane-root chat could swap a workspace folder for
    // a link, and a chat started there would take that folder's rules to the link's target.
    let plane = plane_saying(ON_WITHOUT_CACHES);
    let workspaces = plane.path().join("workspaces");
    std::fs::create_dir_all(workspaces.join("real")).expect("a real workspace");
    let elsewhere = tempfile::tempdir().expect("somewhere outside");
    std::os::unix::fs::symlink(elsewhere.path(), workspaces.join("swapped")).expect("a link");
    std::fs::write(workspaces.join("a-file"), "").expect("a file");
    std::os::unix::fs::symlink(workspaces.join("real"), plane.path().join("ws-link"))
        .expect("a link to a real folder inside");
    let words = |program: &str| Words {
        program: program.to_owned(),
        command: Vec::new(),
        armed: Vec::new(),
        charters: Vec::new(),
    };
    for harness in Harness::ALL {
        let applied =
            compiled_anyway(harness, plane.path(), &machine(Os::MacOs)).expect("compiles");
        let confinement = applied.confine().expect("confined");
        let at = |cwd: std::path::PathBuf| (cwd, confinement.as_ref());
        for (cwd, want) in [
            (workspaces.join("swapped"), FolderRefusal::Linked),
            (workspaces.join("swapped/below"), FolderRefusal::Linked),
            (plane.path().join("ws-link"), FolderRefusal::Linked),
            (workspaces.join("a-file"), FolderRefusal::Linked),
            (workspaces.join("missing"), FolderRefusal::Linked),
            (elsewhere.path().to_path_buf(), FolderRefusal::Outside),
        ] {
            let (cwd, confinement) = at(cwd);
            assert_eq!(
                applied.line(
                    words("harness"),
                    &At {
                        cwd: Some(&cwd),
                        confinement,
                        ..At::default()
                    }
                ),
                Err(want.said(&policy::Locks::none())),
                "{harness:?} in {}",
                cwd.display()
            );
        }
        // A real folder inside the plane starts.
        assert!(
            applied
                .line(
                    words("harness"),
                    &At {
                        cwd: Some(&workspaces.join("real")),
                        confinement: confinement.as_ref(),
                        ..At::default()
                    }
                )
                .is_ok(),
            "{harness:?}"
        );
    }
}

#[cfg(unix)]
#[test]
fn a_charter_toml_above_a_folder_that_is_not_a_regular_file_is_seen() {
    // The plane's own walk takes only a regular file for a plane, so a start that asked it
    // alone would read "no plane" and start the chat unsandboxed. Under either name (RN-2a).
    for (name, kind) in ["charter.toml", "purlis.toml"]
        .into_iter()
        .flat_map(|name| ["link", "dangling", "directory", "fifo"].map(|kind| (name, kind)))
    {
        let plane = tempfile::tempdir().expect("a plane");
        let marker = plane.path().join(name);
        match kind {
            "link" => {
                std::fs::write(plane.path().join("real.toml"), ON).expect("a file");
                std::os::unix::fs::symlink(plane.path().join("real.toml"), &marker)
                    .expect("a link");
            }
            "dangling" => std::os::unix::fs::symlink("gone", &marker).expect("a link"),
            "directory" => std::fs::create_dir(&marker).expect("a directory"),
            _ => {
                let made =
                    crate::forklock::status(std::process::Command::new("mkfifo").arg(&marker))
                        .expect("mkfifo runs");
                assert!(made.success());
            }
        }
        let below = plane.path().join("workspaces/w");
        std::fs::create_dir_all(&below).expect("a workspace");
        assert!(marker_unreadable(&below), "{name}: {kind}");
    }
    let plain = plane_saying(ON);
    assert!(!marker_unreadable(plain.path()));
    let none = tempfile::tempdir().expect("no plane");
    assert!(!marker_unreadable(none.path()));
}

#[cfg(unix)]
#[test]
fn a_folder_is_found_inside_its_plane_whichever_side_names_it_through_a_link() {
    // The no-profile path takes the plane as the kernel names it and the folder as the chat
    // recorded it (`/tmp/…` against `/private/tmp/…` on macOS, or a linked parent anywhere).
    let base = tempfile::tempdir().expect("a base");
    let real_parent = base.path().join("real");
    std::fs::create_dir_all(real_parent.join("plane/workspaces/w")).expect("a plane");
    std::fs::write(real_parent.join("plane/charter.toml"), ON).expect("charter.toml");
    std::os::unix::fs::symlink(&real_parent, base.path().join("linked")).expect("a linked parent");
    let real = real_parent.join("plane").canonicalize().expect("real");
    let linked = base.path().join("linked/plane");
    for (root, cwd) in [
        (real.clone(), linked.join("workspaces/w")),
        (linked.clone(), real.join("workspaces/w")),
        (linked.clone(), linked.join("workspaces/w")),
        (real.clone(), real.join("workspaces/w")),
    ] {
        assert_eq!(
            folder_refusal(&root, &cwd),
            None,
            "{} in {}",
            cwd.display(),
            root.display()
        );
    }
    // A link inside the plane is still one, from either side.
    std::os::unix::fs::symlink(real.join("workspaces/w"), real.join("workspaces/again"))
        .expect("a link inside");
    for (root, cwd) in [
        (real.clone(), linked.join("workspaces/again")),
        (linked.clone(), real.join("workspaces/again")),
    ] {
        assert_eq!(
            folder_refusal(&root, &cwd),
            Some(FolderRefusal::Linked),
            "{}",
            cwd.display()
        );
    }
}

#[cfg(unix)]
#[test]
fn every_harness_is_compiled_against_the_plane_as_the_kernel_names_it() {
    // A plane reached through a link (`/tmp` on macOS, a linked parent anywhere): one spelling
    // for every harness, so no rule depends on how the caller wrote the root.
    let base = tempfile::tempdir().expect("a base");
    std::fs::create_dir_all(base.path().join("real/plane")).expect("a plane");
    std::fs::write(base.path().join("real/plane/charter.toml"), ON).expect("charter.toml");
    std::os::unix::fs::symlink(base.path().join("real"), base.path().join("tmp"))
        .expect("a linked parent");
    let linked = base.path().join("tmp/plane");
    let real = linked.canonicalize().expect("real");
    assert_ne!(linked, real);
    let applied = for_start(Harness::ClaudeCode, &linked, &machine(Os::MacOs), &|_| true)
        .expect("starts")
        .expect("sandboxed");
    assert_eq!(applied.root(), real.as_path());
    let Form::ClaudeCode(settings) = applied.form() else {
        panic!("compiled for Claude Code");
    };
    let write = settings.sandbox["filesystem"]["denyWrite"].to_string();
    assert!(
        write.contains(&real.join(".charter/app").display().to_string()),
        "{write}"
    );
    assert!(!write.contains(&linked.display().to_string()), "{write}");
}

#[test]
fn a_claude_code_chat_is_not_started_where_a_held_git_folder_has_glob_characters_in_its_path() {
    // Claude Code reads a path in its sandbox settings that holds `*`, `?`, `[` or `]` as a
    // pattern, so a rule on such a git folder would not hold it as written.
    for name in ["wt[*]?", "a*b", "q?", "x]"] {
        let plane = plane_saying(ON);
        let clone = plane.path().join(name);
        std::fs::create_dir_all(clone.join(".git/objects")).expect("a git folder");
        std::fs::create_dir_all(clone.join(".git/refs")).expect("its refs");
        std::fs::write(clone.join(".git/HEAD"), "ref: refs/heads/main\n").expect("HEAD");
        std::fs::write(clone.join(".git/config"), "").expect("config");
        let refused = for_start(
            Harness::ClaudeCode,
            plane.path(),
            &machine(Os::MacOs),
            &|_| true,
        )
        .expect_err("not started");
        let NotStarted::GitFolderUnheld(path) = &refused else {
            panic!("{name}: {refused:?}");
        };
        assert!(path.to_string_lossy().contains(name), "{}", path.display());
        let said = refused.to_string();
        assert!(said.contains("Rename"), "{said}");
        // On Linux the chat runs inside purlis's wrap, which holds a git folder by its own rules
        // and reads no path as a pattern (ADR 0067 as amended 2026-11-10).
        let on_linux = for_start(
            Harness::ClaudeCode,
            plane.path(),
            &machine(Os::Linux),
            &|_| true,
        )
        .unwrap_or_else(|refused| panic!("{name} on Linux: {refused}"))
        .expect("sandboxed");
        assert!(
            matches!(on_linux.form(), Form::ClaudeWrapped(_)),
            "{name}: {:?}",
            on_linux.form()
        );
    }
    // A plain name starts as before.
    let plane = plane_saying(ON);
    std::fs::create_dir_all(plane.path().join("plain/.git/objects")).expect("a git folder");
    std::fs::create_dir_all(plane.path().join("plain/.git/refs")).expect("its refs");
    std::fs::write(
        plane.path().join("plain/.git/HEAD"),
        "ref: refs/heads/main\n",
    )
    .expect("HEAD");
    std::fs::write(plane.path().join("plain/.git/config"), "").expect("config");
    assert!(
        for_start(
            Harness::ClaudeCode,
            plane.path(),
            &machine(Os::MacOs),
            &|_| true
        )
        .is_ok()
    );
}

#[test]
fn a_claude_code_chat_is_not_started_where_the_search_for_repositories_is_crowded_out() {
    let path = Path::new("/p/notes");
    let said = NotStarted::RepositoriesUnfound(path.to_path_buf()).to_string();
    assert!(said.contains("/p/notes"), "{said}");
    assert!(
        said.contains("Move some of what that folder holds"),
        "{said}"
    );
    assert!(
        said.contains("holds more than purlis looks through"),
        "{said}"
    );
    assert!(said.contains("nothing was started"), "{said}");
}

/// The Claude Code settings a chat in `cwd` of the sandboxed plane at `root` is armed with.
fn claude_settings_in(root: &Path, cwd: &Path) -> claude::Settings {
    let applied = for_start(Harness::ClaudeCode, root, &machine(Os::MacOs), &|_| true)
        .expect("starts")
        .expect("sandboxed");
    let Form::ClaudeCode(settings) = applied.form_in(Some(cwd)) else {
        panic!("compiled for Claude Code");
    };
    settings
}

#[test]
fn a_chat_in_a_branch_folder_purlis_cut_leaves_its_clones_git_folder_to_the_app() {
    let plane = plane_saying(ON);
    let root = plane.path().canonicalize().expect("real");
    let workspace = root.join("workspaces/w");
    let piece = workspace.join(".worktrees/repo/p1");
    let inside = piece.join("src");
    let clone = workspace.join("repo");
    std::fs::create_dir_all(clone.join(".git")).unwrap();
    std::fs::create_dir_all(&inside).unwrap();
    let held = clone.join(".git");

    for chat in [&piece, &inside] {
        let settings = claude_settings_in(&root, chat);
        assert!(claude_holds(&settings, &held), "{chat:?}");
    }
    // Standing in the clone, or above it, the chat keeps its own git.
    for chat in [&clone, &workspace] {
        let settings = claude_settings_in(&root, chat);
        assert!(!claude_holds(&settings, &held), "{chat:?}");
    }
}

/// ADR 0114: a clone made since lives in `repos/<repo>`, and its branch folders are cut in the
/// same `.worktrees/<repo>/<piece>`, so its git folder is held as an older clone's is.
#[test]
fn a_chat_in_a_branch_folder_of_a_clone_in_repos_leaves_its_clones_git_folder_to_the_app() {
    let plane = plane_saying(ON);
    let root = plane.path().canonicalize().expect("real");
    let workspace = root.join("workspaces/w");
    let piece = workspace.join(".worktrees/repo/p1");
    let clone = workspace.join("repos/repo");
    std::fs::create_dir_all(clone.join(".git")).unwrap();
    std::fs::create_dir_all(&piece).unwrap();
    let held = clone.join(".git");

    let settings = claude_settings_in(&root, &piece);
    assert!(claude_holds(&settings, &held));
}

/// The clone a branch folder was cut from is the one its own record names, whatever it is
/// called: git there writes that clone's git folder, so that is the one held.
#[test]
fn a_chat_in_a_branch_folder_leaves_the_clone_its_own_record_names_to_the_app() {
    let plane = plane_saying(ON);
    let root = plane.path().canonicalize().expect("real");
    let workspace = root.join("workspaces/w");
    let piece = workspace.join(".worktrees/repo/p1");
    let clone = workspace.join("repos/elsewhere");
    let record = clone.join(".git/worktrees/p1");
    std::fs::create_dir_all(&record).unwrap();
    std::fs::write(record.join("commondir"), "../..\n").unwrap();
    std::fs::create_dir_all(&piece).unwrap();
    std::fs::write(
        piece.join(".git"),
        format!("gitdir: {}\n", record.display()),
    )
    .unwrap();

    let settings = claude_settings_in(&root, &piece);
    assert!(claude_holds(&settings, &clone.join(".git")));
}

/// A plane with `folders` branch folders of one clone, each with its `.git` file, and the
/// settings a chat standing in the first one is started with.
fn settings_with_branch_folders(folders: usize) -> (tempfile::TempDir, PathBuf, claude::Settings) {
    let plane = plane_saying(ON);
    let root = plane.path().canonicalize().expect("real");
    let workspace = root.join("workspaces/w");
    std::fs::create_dir_all(workspace.join("repo/.git")).unwrap();
    std::fs::write(workspace.join("repo/.git/HEAD"), "ref: refs/heads/main\n").unwrap();
    for n in 0..folders {
        let piece = workspace.join(format!(".worktrees/repo/p{n}"));
        let record = workspace.join(format!("repo/.git/worktrees/p{n}"));
        std::fs::create_dir_all(&record).unwrap();
        std::fs::write(record.join("commondir"), "../..\n").unwrap();
        std::fs::write(record.join("HEAD"), format!("ref: refs/heads/p{n}\n")).unwrap();
        std::fs::create_dir_all(&piece).unwrap();
        std::fs::write(
            piece.join(".git"),
            format!("gitdir: {}\n", record.display()),
        )
        .unwrap();
    }
    let settings = claude_settings_in(&root, &workspace.join(".worktrees/repo/p0"));
    (plane, workspace, settings)
}

/// #8532: Claude Code's auto mode cannot check a chat whose rules pass about 1 MB, and a pair
/// of Edit rules per branch folder's `.git` grew a plane's rules past it. The Edit tool's rules
/// hold every branch folder by one glob, so they do not grow with the folders.
#[test]
fn a_branch_folders_git_is_held_from_the_edit_tool_by_one_glob_however_many_folders_there_are() {
    let (_few, _, few) = settings_with_branch_folders(2);
    let (_many, workspace, many) = settings_with_branch_folders(60);
    assert_eq!(
        many.deny.len(),
        few.deny.len(),
        "the Edit rules grew with the branch folders"
    );
    // One for the branch folders of every workspace (#11065).
    let all = workspace.parent().expect("workspaces");
    let glob = format!("{}/*/.worktrees/*/*/.git", all.display());
    assert!(
        many.deny.contains(&format!("Edit(/{glob})")),
        "{:?}",
        many.deny
    );
    for n in [1, 59] {
        let git = workspace.join(format!(".worktrees/repo/p{n}/.git"));
        assert!(
            !many.deny.contains(&format!("Edit(/{})", git.display())),
            "a branch folder's own rule is still written"
        );
        assert!(many.keeps("Edit", &git), "{}", git.display());
    }
}

/// The glob changes the Edit tool's rules only: the OS sandbox still pins each branch folder's
/// `.git` by its own plain path, as Claude Code pins only the folders above a plain path.
#[test]
fn each_branch_folders_git_is_still_pinned_by_its_own_path_in_the_sandbox() {
    let (_plane, workspace, settings) = settings_with_branch_folders(5);
    let denied = deny_write(&settings);
    for n in 0..5 {
        let git = workspace.join(format!(".worktrees/repo/p{n}/.git"));
        assert!(
            denied.contains(&git.display().to_string()),
            "{} is not pinned",
            git.display()
        );
    }
}

/// A pin that is no branch folder's `.git` is held from the Edit tool too: the clone's git folder is
/// pinned at its `config`, which the branch folders' glob does not reach.
#[test]
fn a_clones_git_config_is_held_from_the_edit_tool_beside_the_branch_folders_glob() {
    let (_plane, workspace, settings) = settings_with_branch_folders(3);
    let config = workspace.join("repo/.git/config");
    assert!(settings.keeps("Edit", &config), "{:?}", settings.deny);
}

#[test]
fn a_chat_anywhere_in_the_project_leaves_the_project_roots_git_folder_to_the_app() {
    let plane = plane_saying(ON);
    let root = plane.path().canonicalize().expect("real");
    std::fs::create_dir_all(root.join(".git")).unwrap();
    let workspace = root.join("workspaces/w");
    let clone = workspace.join("repo");
    let piece = workspace.join(".worktrees/repo/p1");
    std::fs::create_dir_all(clone.join(".git")).unwrap();
    std::fs::create_dir_all(&piece).unwrap();
    let held = root.join(".git");

    for chat in [&root, &workspace, &clone, &piece] {
        let settings = claude_settings_in(&root, chat);
        assert!(claude_holds(&settings, &held), "{chat:?}");
    }
}

#[test]
fn a_project_root_whose_git_is_a_file_keeps_it_as_it_was() {
    let plane = plane_saying(ON);
    let root = plane.path().canonicalize().expect("real");
    std::fs::write(
        root.join(".git"),
        "gitdir: /elsewhere/.git/worktrees/plane\n",
    )
    .unwrap();
    let settings = claude_settings_in(&root, &root);
    assert!(
        !settings.keeps("Edit", root.join(".git")),
        "{:?}",
        settings.deny
    );
}

#[test]
fn every_harness_s_chat_records_the_project_roots_git_as_held() {
    let plane = plane_saying(ON);
    let root = plane.path().canonicalize().expect("real");
    std::fs::create_dir_all(root.join(".git")).unwrap();
    let started = |harness| {
        for_start(harness, &root, &machine(Os::MacOs), &|_| true)
            .expect("starts")
            .expect("sandboxed")
    };
    assert_eq!(
        started(Harness::ClaudeCode).confines().roots_git,
        Some(root.join(".git"))
    );
    for harness in [Harness::Codex, Harness::Opencode] {
        assert_eq!(
            started(harness).confines().roots_git,
            Some(root.join(".git")),
            "{harness:?}"
        );
    }
}

#[cfg(unix)]
#[test]
fn a_project_root_whose_git_is_a_link_records_no_held_git() {
    let plane = plane_saying(ON);
    let root = plane.path().canonicalize().expect("real");
    let elsewhere = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(elsewhere.path(), root.join(".git")).unwrap();
    let applied = for_start(Harness::ClaudeCode, &root, &machine(Os::MacOs), &|_| true)
        .expect("starts")
        .expect("sandboxed");
    assert_eq!(applied.confines().roots_git, None);
}

/// Whether `settings` deny writing `path`, to Claude Code's sandbox and to its Edit tool.
fn claude_holds(settings: &claude::Settings, path: &Path) -> bool {
    let path = path.display().to_string();
    deny_write(settings).contains(&path) && settings.keeps("Edit", &path)
}

#[test]
fn a_claude_code_chat_writes_a_manifest_only_where_it_cannot_change_a_chats_sandbox() {
    // #1336: a chat in `ws/repo` is denied the manifests of the root, `ws` and its own folder,
    // and may write one below its folder or in a temp folder.
    let plane = plane_saying(ON);
    let root = plane.path().canonicalize().expect("real");
    let repo = root.join("ws/repo");
    std::fs::create_dir_all(repo.join("sub")).expect("a repo");
    let settings = claude_settings_in(&root, &repo);
    for name in MANIFEST_NAMES {
        for folder in [root.clone(), root.join("ws"), repo.clone()] {
            let path = folder.join(name);
            assert!(
                claude_holds(&settings, &path),
                "{} is writable",
                path.display()
            );
        }
        let fixture = repo.join("sub").join(name);
        assert!(!claude_holds(&settings, &fixture), "{}", fixture.display());
        // No rule names a manifest by name alone, nor outside the project.
        let rules = deny_write(&settings)
            .into_iter()
            .chain(settings.deny.iter().cloned())
            .filter(|rule| rule.contains(name))
            .collect::<Vec<_>>();
        assert!(
            rules
                .iter()
                .all(|rule| !rule.contains("**/") && rule.contains(&root.display().to_string())),
            "{rules:?}"
        );
    }
}

#[cfg(unix)]
#[test]
fn a_claude_code_chat_reached_through_a_link_is_denied_its_manifests_by_both_names() {
    let base = tempfile::tempdir().expect("a base");
    std::fs::create_dir_all(base.path().join("real/plane/ws/repo")).expect("a plane");
    std::fs::write(base.path().join("real/plane/charter.toml"), ON).expect("charter.toml");
    std::os::unix::fs::symlink(base.path().join("real"), base.path().join("linked"))
        .expect("a linked parent");
    let linked = base.path().join("linked/plane");
    let real = linked.canonicalize().expect("real");
    assert_ne!(linked, real);
    let settings = claude_settings_in(&linked, &linked.join("ws/repo"));
    for name in MANIFEST_NAMES {
        for folder in ["", "ws", "ws/repo"] {
            for spelled in [&real, &linked] {
                let path = spelled.join(folder).join(name);
                assert!(
                    claude_holds(&settings, &path),
                    "{} is writable",
                    path.display()
                );
            }
        }
    }
}

#[cfg(unix)]
#[test]
fn a_root_manifest_that_is_a_link_is_denied_to_claude_code_by_its_own_name_and_its_target() {
    // #1336: the link itself, so it is never removed and replaced, and what it points at.
    let plane = plane_saying(ON);
    let root = plane.path().canonicalize().expect("real");
    let dotfiles = tempfile::tempdir().expect("a dotfiles repository");
    let target = dotfiles.path().join("purlis.local.toml");
    std::fs::write(&target, "").expect("the operator's settings");
    std::os::unix::fs::symlink(&target, root.join("purlis.local.toml")).expect("a link");
    let settings = claude_settings_in(&root, &root);
    for path in [
        root.join("purlis.local.toml"),
        target.canonicalize().expect("real"),
    ] {
        assert!(
            claude_holds(&settings, &path),
            "{} is writable",
            path.display()
        );
    }
}

#[test]
fn a_manifest_planted_below_a_workspace_names_no_project_of_its_own() {
    // Why a manifest below the chat's folder is left writable: the walk re-roots a marker
    // inside a project's `workspaces/` to that project (`plane::outermost`).
    let plane = plane_saying(ON);
    let root = plane.path().canonicalize().expect("real");
    let sub = root.join("workspaces/w/sub");
    std::fs::create_dir_all(&sub).expect("a folder");
    std::fs::write(sub.join("purlis.toml"), "[sandbox]\n").expect("a planted manifest");
    assert_eq!(crate::plane::find_root(&sub).expect("a plane"), root);
}

#[cfg(unix)]
#[test]
fn a_manifest_of_the_chats_folders_linked_to_its_ground_refuses_the_chat() {
    // #1327's backstop over the manifests #1336 adds: a link a chat planted in its folder, to
    // that folder or to `/`, would leave a later chat there read-only, so it is refused.
    for target in ["sub", "/"] {
        let plane = plane_saying(ON);
        let root = plane.path().canonicalize().expect("real");
        let sub = root.join("sub");
        std::fs::create_dir_all(&sub).expect("a folder");
        let target = if target == "/" {
            std::path::PathBuf::from("/")
        } else {
            sub.clone()
        };
        std::os::unix::fs::symlink(&target, sub.join("purlis.local.toml")).expect("a link");
        let applied = for_start(Harness::ClaudeCode, &root, &machine(Os::MacOs), &|_| true)
            .expect("starts")
            .expect("sandboxed");
        let line = applied.line(
            Words {
                program: "claude".to_owned(),
                command: Vec::new(),
                armed: Vec::new(),
                charters: Vec::new(),
            },
            &At {
                cwd: Some(&sub),
                hook_socket: None,
                read_here: None,
                confinement: None,
                no_opt_out: false,
                purlis: None,
            },
        );
        let why = line.expect_err("refused");
        assert!(
            why.contains("purlis.local.toml") && why.contains("nothing was started"),
            "{}: {why}",
            target.display()
        );
    }
}

#[test]
fn whether_a_harness_ever_starts_sandboxed_here_is_its_compiler_its_hold_and_its_wrap() {
    assert_eq!(never_on(Harness::ClaudeCode, Os::MacOs), None);
    assert_eq!(never_on(Harness::Opencode, Os::MacOs), None);
    // #1040: purlis's own wrap on Linux.
    assert_eq!(never_on(Harness::Opencode, Os::Linux), None);
    assert_eq!(
        never_on(Harness::Opencode, Os::Other).as_deref(),
        Some("purlis can wrap it on macOS and Linux only, so far")
    );
    // #1123: charter wraps Codex as it wraps opencode.
    assert_eq!(never_on(Harness::Codex, Os::MacOs), None);
    assert_eq!(never_on(Harness::Codex, Os::Linux), None);
}

/// #1422: the window shows why a held-back harness never starts sandboxed, and a ticket number
/// is no part of a sentence the window shows (`docs/ui-copy.md`). The issue stays with the
/// adapter that holds it back.
#[test]
fn a_held_back_harness_is_said_without_the_issue_it_waits_for() {
    let why = never_with(compiler(Harness::Codex), Some(1150), Os::MacOs)
        .expect("a held-back harness never starts sandboxed");
    assert_eq!(why, "purlis cannot keep its chats inside the sandbox yet");
    let refused = NotStarted::HeldBack(Harness::Codex, 1150).to_string();
    assert!(
        !refused.contains('#') && !refused.contains("1150"),
        "{refused}"
    );
}

/// #1422: which preset lets a chat write the project's package caches is the core's to say,
/// and the window reads it from the preset rather than keeping a copy of its word.
#[test]
fn only_the_toolchains_preset_widens_the_package_caches() {
    assert_eq!(
        Preset::ALL
            .into_iter()
            .filter(|preset| preset.widens_caches())
            .collect::<Vec<_>>(),
        [Preset::Toolchains]
    );
}

// -------------------------------------------------------------------------------------
// The per-chat opt-out (ADR 0067 §7) and Windows (ruling V21 3, V78 b)
// -------------------------------------------------------------------------------------

fn off(reason: Option<&str>) -> OptOut {
    OptOut {
        reason: reason.map(str::to_owned),
    }
}

#[test]
fn a_person_can_start_one_chat_without_the_sandbox_and_every_class_is_lifted_for_it() {
    let plane = plane_saying(ON);
    let decided = decide(
        Harness::ClaudeCode,
        plane.path(),
        &machine(Os::MacOs),
        &|_| true,
        Some(&off(Some("the build needs the network"))),
        None,
    );
    assert_eq!(
        decided,
        Ok(Some(Decided::Unsandboxed(Lifted {
            by: By::Person,
            reason: Some("the build needs the network".to_owned()),
        })))
    );
    assert_eq!(Lifted::CLASSES, Class::ALL);
}

#[test]
fn a_project_whose_manifest_has_gone_never_reads_as_the_sandbox_being_off() {
    // D-1410e: a project with no manifest at its root cannot say whether it runs chats
    // sandboxed, so the chat is refused; a person's opt-out still starts it, audited.
    let gone = tempfile::tempdir().unwrap();
    for os in [Os::MacOs, Os::Linux] {
        let refused = decide(
            Harness::ClaudeCode,
            gone.path(),
            &machine(os),
            &|_| true,
            None,
            None,
        );
        assert_eq!(refused, Err(NotStarted::PlaneMissing), "{os:?}");
    }
    assert!(
        NotStarted::PlaneMissing
            .to_string()
            .starts_with(&format!("This project's {FILE} is missing")),
        "{}",
        NotStarted::PlaneMissing
    );
    let started = decide(
        Harness::ClaudeCode,
        gone.path(),
        &machine(Os::MacOs),
        &|_| true,
        Some(&off(None)),
        None,
    );
    assert_eq!(
        started,
        Ok(Some(Decided::Unsandboxed(Lifted {
            by: By::Person,
            reason: None,
        })))
    );
}

#[test]
fn the_opt_out_is_what_lets_a_chat_start_where_the_sandbox_cannot_be_applied() {
    let plane = plane_saying(ON);
    let refused = decide(
        Harness::ClaudeCode,
        plane.path(),
        &machine(Os::Linux),
        &|_| false,
        None,
        None,
    );
    assert!(
        matches!(refused, Err(NotStarted::NoBackend(_))),
        "{refused:?}"
    );
    let started = decide(
        Harness::ClaudeCode,
        plane.path(),
        &machine(Os::Linux),
        &|_| false,
        Some(&off(None)),
        None,
    );
    assert_eq!(
        started,
        Ok(Some(Decided::Unsandboxed(Lifted {
            by: By::Person,
            reason: None,
        })))
    );
}

#[test]
fn a_project_that_has_not_turned_the_sandbox_on_opts_out_of_the_floor() {
    let plane = plane_saying("schema = 1\n");
    let decided = decide(
        Harness::ClaudeCode,
        plane.path(),
        &machine(Os::MacOs),
        &|_| true,
        Some(&off(Some("why not"))),
        None,
    );
    // #2071: the floor is on, so a person's opt-out lifts it, audited.
    assert_eq!(
        decided,
        Ok(Some(Decided::Unsandboxed(Lifted {
            by: By::Person,
            reason: Some("why not".to_owned()),
        })))
    );
}

#[test]
fn without_an_opt_out_a_sandboxed_project_still_sandboxes_or_refuses() {
    let plane = plane_saying(ON);
    let decided = decide(
        Harness::ClaudeCode,
        plane.path(),
        &machine(Os::MacOs),
        &|_| true,
        None,
        None,
    );
    assert!(
        matches!(decided, Ok(Some(Decided::Sandboxed(ref applied))) if applied.harness() == Harness::ClaudeCode),
        "{decided:?}"
    );
}

#[test]
fn on_windows_a_chat_in_a_sandboxed_project_starts_at_the_opt_out_and_charter_is_the_actor() {
    let plane = plane_saying(ON);
    let decided = decide(
        Harness::ClaudeCode,
        plane.path(),
        &machine(Os::Windows),
        &|_| true,
        None,
        None,
    );
    assert_eq!(
        decided,
        Ok(Some(Decided::Unsandboxed(Lifted {
            by: By::NoBackend(Os::Windows),
            reason: None,
        })))
    );
}

#[test]
fn a_system_with_no_backend_that_is_not_windows_still_fails_closed() {
    let plane = plane_saying(ON);
    let decided = decide(
        Harness::ClaudeCode,
        plane.path(),
        &machine(Os::Other),
        &|_| true,
        None,
        None,
    );
    assert_eq!(
        decided,
        Err(NotStarted::NoBackend(backend::Missing::NoBackend(
            Os::Other
        )))
    );
}

#[test]
fn a_typed_reason_is_kept_whole_up_to_four_hundred_characters() {
    // The window's Why box takes as many (#7612), so what fits there is recorded as typed.
    let typed = "y".repeat(400);
    let plane = plane_saying(ON);
    let Ok(Some(Decided::Unsandboxed(lifted))) = decide(
        Harness::ClaudeCode,
        plane.path(),
        &machine(Os::MacOs),
        &|_| true,
        Some(&off(Some(&typed))),
        None,
    ) else {
        panic!("unsandboxed");
    };
    assert_eq!(lifted.reason, Some(typed));
}

/// #7612: the record keeps the reason, so a secret typed into it is never kept.
#[test]
fn a_secret_in_a_typed_reason_is_found_and_never_kept() {
    // Built here from its parts, so no line of this file holds one.
    let token = format!("{}{}", "ghp_", "0123456789abcdefghijABCDEFGHIJ012345");
    let opt_out = off(Some(&format!("it needs {token} today")));

    assert!(opt_out.holds_a_secret());
    assert_eq!(opt_out.kept_reason().as_deref(), Some("it needs *** today"));
    assert!(!off(Some("it needs the simulator")).holds_a_secret());
    assert!(!off(None).holds_a_secret());
}

#[test]
fn a_typed_reason_is_kept_to_one_short_line() {
    let long = format!("first line\nsecond {}", "x".repeat(600));
    let plane = plane_saying(ON);
    let Ok(Some(Decided::Unsandboxed(lifted))) = decide(
        Harness::ClaudeCode,
        plane.path(),
        &machine(Os::MacOs),
        &|_| true,
        Some(&off(Some(&long))),
        None,
    ) else {
        panic!("unsandboxed");
    };
    let reason = lifted.reason.expect("a reason");
    assert!(!reason.contains('\n'), "{reason}");
    assert!(
        reason.chars().count() <= OptOut::MOST_REASON_CHARS,
        "{reason}"
    );
    let blank = decide(
        Harness::ClaudeCode,
        plane.path(),
        &machine(Os::MacOs),
        &|_| true,
        Some(&off(Some("   "))),
        None,
    );
    assert_eq!(
        blank,
        Ok(Some(Decided::Unsandboxed(Lifted {
            by: By::Person,
            reason: None,
        })))
    );
}

#[test]
fn an_unsandboxed_chat_says_so_on_its_tab_and_why() {
    assert_eq!(
        Lifted {
            by: By::Person,
            reason: None,
        }
        .notice(),
        "This chat runs without the sandbox: you turned it off for this chat only. A new or \
         resumed chat does not inherit it."
    );
    assert_eq!(
        Lifted {
            by: By::NoBackend(Os::Windows),
            reason: None,
        }
        .notice(),
        "This chat runs without the sandbox: purlis has no sandbox backend on Windows yet, so \
         every chat here starts without it until one exists."
    );
}

// -------------------------------------------------------------------------------------
// git's install command on Linux: the distribution's own, for the first run to show
// -------------------------------------------------------------------------------------

#[test]
fn the_install_action_is_the_distributions_own_package_manager_command() {
    let missing = git_missing_on_linux();
    let cases = [
        ("ID=ubuntu\nID_LIKE=debian\n", "sudo apt install git"),
        ("ID=debian\n", "sudo apt install git"),
        ("ID=\"fedora\"\n", "sudo dnf install git"),
        (
            "ID=\"rocky\"\nID_LIKE=\"rhel centos fedora\"\n",
            "sudo dnf install git",
        ),
        ("ID=arch\n", "sudo pacman -S git"),
        (
            "ID=\"opensuse-tumbleweed\"\nID_LIKE=\"opensuse suse\"\n",
            "sudo zypper install git",
        ),
        ("ID=alpine\n", "sudo apk add git"),
    ];
    for (os_release, command) in cases {
        assert_eq!(
            backend::install_command(&missing, os_release).as_deref(),
            Some(command),
            "{os_release}"
        );
    }
}

/// What a Linux machine without git is missing, as git's presence names it: since every
/// sandboxed chat there runs in purlis's own wrap (ADR 0067 as amended 2026-11-10), no sandbox
/// needs a program to be installed.
fn git_missing_on_linux() -> backend::Missing {
    backend::Missing::Programs {
        os: Os::Linux,
        absent: vec!["git"],
    }
}

#[test]
fn a_kernel_without_landlock_has_nothing_to_install() {
    let missing = backend::missing(Os::Linux, &|_| false).expect("missing");
    assert_eq!(backend::install_command(&missing, "ID=debian\n"), None);
}

#[test]
fn a_distribution_charter_does_not_know_gets_no_action_rather_than_a_guess() {
    let missing = git_missing_on_linux();
    assert_eq!(backend::install_command(&missing, "ID=nixos\n"), None);
    assert_eq!(backend::install_command(&missing, ""), None);
}

#[test]
fn a_system_with_no_backend_has_nothing_to_install() {
    let missing = backend::missing(Os::Windows, &|_| false).expect("missing");
    assert_eq!(backend::install_command(&missing, "ID=debian\n"), None);
    let missing = backend::missing(Os::MacOs, &|_| false).expect("missing");
    assert_eq!(backend::install_command(&missing, "ID=debian\n"), None);
}

// -------------------------------------------------------------------------------------
// What the new-chat picker says before anything starts, and what each start records
// -------------------------------------------------------------------------------------

#[test]
fn the_picker_says_nothing_of_a_sandbox_a_project_has_not_turned_on() {
    let plane = plane_saying("schema = 1\n");
    assert_eq!(
        ahead(
            Harness::ClaudeCode,
            plane.path(),
            &machine(Os::Linux),
            &|_| false,
            &|_| Ok(()),
        ),
        Ahead::Off
    );
}

#[test]
fn the_picker_says_a_chat_will_be_sandboxed_where_it_can_be() {
    let plane = plane_saying(ON);
    assert_eq!(
        ahead(
            Harness::ClaudeCode,
            plane.path(),
            &machine(Os::MacOs),
            &|_| true,
            &|_| Ok(()),
        ),
        Ahead::Sandboxed
    );
}

#[test]
fn on_windows_the_picker_says_the_chat_starts_without_the_sandbox_and_why() {
    let plane = plane_saying(ON);
    assert_eq!(
        ahead(
            Harness::Codex,
            plane.path(),
            &machine(Os::Windows),
            &|_| true,
            &|_| Ok(()),
        ),
        Ahead::Unsandboxed(Lifted {
            by: By::NoBackend(Os::Windows),
            reason: None,
        })
    );
}

fn person() -> Lifted {
    Lifted {
        by: By::Person,
        reason: None,
    }
}

#[test]
fn a_new_chat_a_person_starts_unsandboxed_is_audited_off_and_counted_as_an_opt_out() {
    assert_eq!(
        at_start(Some(&person()), false, false, true),
        (Some(Change::Off(person())), Some(local::Started::OptedOut))
    );
}

#[test]
fn a_windows_start_is_audited_and_counted_apart_from_a_choice() {
    let windows = Lifted {
        by: By::NoBackend(Os::Windows),
        reason: None,
    };
    assert_eq!(
        at_start(Some(&windows), false, false, true),
        (
            Some(Change::Off(windows.clone())),
            Some(local::Started::NoBackend)
        )
    );
}

#[test]
fn a_chat_that_ran_unsandboxed_and_starts_sandboxed_again_is_audited_back_on_and_not_counted() {
    assert_eq!(at_start(None, true, true, false), (Some(Change::On), None));
}

#[test]
fn a_sandboxed_new_chat_is_counted_and_has_nothing_to_audit() {
    assert_eq!(
        at_start(None, true, false, true),
        (None, Some(local::Started::Sandboxed))
    );
}

#[test]
fn a_relaunch_is_audited_but_never_counted_again() {
    assert_eq!(
        at_start(Some(&person()), false, false, false),
        (Some(Change::Off(person())), None)
    );
}

#[test]
fn a_chat_in_a_project_without_the_sandbox_is_neither_audited_nor_counted() {
    assert_eq!(at_start(None, false, false, true), (None, None));
    assert_eq!(at_start(None, false, true, true), (None, None));
}

#[test]
fn an_unreadable_charter_toml_still_refuses_rather_than_reading_as_off() {
    let plane = plane_saying("[sandbox\nmode = \"on\"\n");
    assert_eq!(
        decide(
            Harness::ClaudeCode,
            plane.path(),
            &machine(Os::MacOs),
            &|_| true,
            None,
            None,
        ),
        Err(NotStarted::PlaneUnreadable)
    );
    assert!(
        matches!(
            ahead(
                Harness::ClaudeCode,
                plane.path(),
                &machine(Os::MacOs),
                &|_| true,
                &|_| Ok(()),
            ),
            Ahead::Refused { .. }
        ),
        "the picker shows the refusal"
    );
    // The opt-out sits inside that refusal, and is audited as every other one is.
    assert_eq!(
        decide(
            Harness::ClaudeCode,
            plane.path(),
            &machine(Os::MacOs),
            &|_| true,
            Some(&off(None)),
            None,
        ),
        Ok(Some(Decided::Unsandboxed(Lifted {
            by: By::Person,
            reason: None,
        })))
    );
}

/// #1123 lifts ruling V87f's hold-back where charter wraps Codex, and #1040 wraps it on Linux.
/// Where the kernel cannot (no Landlock 6), the picker shows that refusal before anything
/// starts, and the opt-out inside it still starts the chat, audited.
#[test]
fn the_picker_shows_codex_sandboxed_where_charter_wraps_it_and_the_opt_out_elsewhere() {
    let plane = plane_saying(ON);
    for os in [Os::MacOs, Os::Linux] {
        assert_eq!(
            ahead(
                Harness::Codex,
                plane.path(),
                &machine(os),
                &|_| true,
                &|_| Ok(()),
            ),
            Ahead::Sandboxed,
            "{os:?}"
        );
    }
    let no_landlock = |program: &str| program != backend::LANDLOCK;
    let Ahead::Refused { why } = ahead(
        Harness::Codex,
        plane.path(),
        &machine(Os::Linux),
        &no_landlock,
        &|_| Ok(()),
    ) else {
        panic!("refused on a kernel without Landlock 6");
    };
    assert!(
        why.contains("Landlock version 6 (Linux 6.12 or later)"),
        "{why}"
    );
    assert!(!why.contains('#'), "{why}");
    assert_eq!(
        decide(
            Harness::Codex,
            plane.path(),
            &machine(Os::Linux),
            &no_landlock,
            Some(&off(None)),
            None,
        ),
        Ok(Some(Decided::Unsandboxed(Lifted {
            by: By::Person,
            reason: None,
        })))
    );
}

/// Ruling V87g, before the start: whatever the start's program check refuses — a relative
/// program, one wherever the chat can write, one not answering as the harness — is shown as a
/// refusal with "Start without the sandbox", and asked only where the chat would be sandboxed.
#[test]
fn the_picker_shows_every_refusal_of_the_program_check() {
    let plane = plane_saying(ON);
    for refusal in [
        NotStarted::ProgramRelative,
        NotStarted::ProgramWritable(plane.path().join("bin/claude")),
        NotStarted::WordWritable(plane.path().join("bin/run.sh").display().to_string()),
        NotStarted::WordTooLong,
        NotStarted::NotTheHarness(
            Harness::ClaudeCode,
            "/usr/local/bin/claude".to_owned(),
            None,
        ),
    ] {
        let said = refusal.to_string();
        let check = |_: &Applied| Err(refusal.clone());
        assert_eq!(
            ahead(
                Harness::ClaudeCode,
                plane.path(),
                &machine(Os::MacOs),
                &|_| true,
                &check,
            ),
            Ahead::Refused { why: said }
        );
    }
    let asked = std::sync::atomic::AtomicBool::new(false);
    let check = |_: &Applied| {
        asked.store(true, std::sync::atomic::Ordering::SeqCst);
        Err(NotStarted::ProgramRelative)
    };
    assert!(matches!(
        ahead(
            Harness::ClaudeCode,
            plane.path(),
            &machine(Os::Windows),
            &|_| true,
            &check
        ),
        Ahead::Unsandboxed(_)
    ));
    assert!(
        !asked.load(std::sync::atomic::Ordering::SeqCst),
        "not asked where the chat is not sandboxed"
    );
}

/// A file denial does not stop a connect to a unix socket: a sandbox treats that connect as
/// network. So no compiler may allow one beyond what it must, or a chat could reach
/// `charterd.sock` through a folder it cannot read (FD-27, ADR 0068 §5). What it must is the
/// chat's own hook socket, which a `purlis` command the chat runs asks the app over (ADR 0067
/// §2, #1328): compiled, Claude Code's sandbox allows no unix socket, and where the chat opens
/// it is allowed that one path, as the kernel names it, and never every socket. Codex and
/// opencode run in charter's wrap, which allows the hook socket alone (`codex_tests`,
/// `opencode_tests`).
/// Holds that `line`, a wrapped harness's, names none of the variables a `purlis` command in
/// the chat asks the app with (#1408), under any spelling: the socket, the chat's number, its
/// token, whether it runs sandboxed, and where the app started it. The app sets those as it
/// starts every chat, whatever its harness, and a line only adds to its environment, so a
/// command in a Codex or opencode chat hands its write over as one in a Claude Code chat does.
pub(super) fn names_no_hook_channel_variable(line: &Line) {
    let channel = [
        crate::hookwire::SOCKET_ENV,
        crate::hookwire::CHAT_ENV,
        crate::hookwire::TOKEN_ENV,
        crate::hookwire::SANDBOXED_ENV,
        crate::active::WORKSPACE_ENV,
    ];
    let named: Vec<&str> = line
        .env
        .iter()
        .map(|(key, _)| key.as_str())
        .filter(|key| channel.iter().any(|ours| crate::envvar::same(ours, key)))
        .collect();
    assert!(named.is_empty(), "the line sets {named:?}: {:?}", line.env);
}

#[test]
fn claude_code_allows_a_chat_no_unix_socket_but_its_hook_socket() {
    let (_plane, denied) = denied_with(None, Os::MacOs);
    let settings = claude::settings(&compiled(denied, Os::MacOs)).expect("compiles");
    let unix = |sandbox: &serde_json::Value| -> serde_json::Map<String, serde_json::Value> {
        sandbox["network"]
            .as_object()
            .expect("a network object")
            .iter()
            .filter(|(key, _)| key.to_lowercase().contains("unix"))
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect()
    };
    // Every socket refused in so many words, so a user's `true` cannot merge in.
    assert_eq!(
        serde_json::Value::Object(unix(&settings.sandbox)),
        serde_json::json!({"allowAllUnixSockets": false})
    );
    assert_eq!(settings.reporting_on(None), settings);

    let sockets = tempfile::tempdir().expect("a directory");
    let sockets_at = sockets.path().canonicalize().expect("the directory");
    let socket = sockets_at.join("hooks.sock");
    let reporting = settings.reporting_on(Some(&socket));
    assert_eq!(
        serde_json::Value::Object(unix(&reporting.sandbox)),
        serde_json::json!({
            "allowAllUnixSockets": false,
            "allowUnixSockets": [real(&socket).display().to_string()],
        })
    );
    // Nothing else moves but the socket's folder, denied to writes, so the bind the grant
    // carries can never replace the app's socket: as the kernel names it, and on the data
    // volume's other side where it has one (#1418).
    let folders: Vec<String> = std::iter::once(sockets_at.clone())
        .chain(firmlink_twin(&sockets_at))
        .map(|it| it.display().to_string())
        .collect();
    let mut without = reporting.clone();
    without.sandbox["network"]
        .as_object_mut()
        .expect("a network object")
        .remove("allowUnixSockets");
    let denied = without.sandbox["filesystem"]["denyWrite"]
        .as_array_mut()
        .expect("a denyWrite list");
    let added = denied.split_off(denied.len() - folders.len());
    assert_eq!(
        added,
        folders
            .iter()
            .map(|it| serde_json::json!(it))
            .collect::<Vec<_>>()
    );
    assert_eq!(
        without.deny.split_off(settings.deny.len()),
        folders
            .iter()
            .map(|folder| format!("Edit(/{folder})"))
            .collect::<Vec<_>>()
    );
    assert_eq!(without, settings);
}

#[test]
fn charters_own_wrap_never_lets_a_chat_ask_the_keychains_service() {
    // Ruling V90b: the wrap Codex and opencode run in denies the credential store's service.
    // Seatbelt denies by default, so it is held by no lookup of it being allowed, anywhere.
    let dir = tempfile::tempdir().expect("a directory");
    let cwd = dir.path().join("chat");
    let tmp = dir.path().join("tmp");
    let profile = seatbelt::profile(&[], &seatbelt::Own::default(), &cwd, &tmp, &[4040], None)
        .expect("a profile");
    let probe = seatbelt::probe_profile(&tmp).expect("a profile");
    for text in [&profile, &probe] {
        assert!(text.starts_with("(version 1)\n(deny default)\n"), "{text}");
        for service in ["SecurityServer", "securityd", "com.apple.security"] {
            assert!(!text.contains(service), "{service} is reachable:\n{text}");
        }
        for line in text.lines().filter(|line| line.contains("mach-lookup")) {
            assert_eq!(line, "(allow mach-lookup", "a lookup not by name: {line}");
        }
    }
}

#[test]
fn a_chat_started_in_a_worktree_writes_that_folder_and_nothing_of_the_clone_it_was_cut_from() {
    // #1453: a dispatch may start its persona chat in a worktree the app cut for it. The start
    // is the one every chat in a branch folder has, and this is what it compiles to: the
    // worktree is the ground, and the clone it was cut from, that clone's `.git` and the
    // worktree's own git data there (`.git/worktrees/<piece>`) are not writable. That last one
    // is why such a chat's own `git commit` is refused and the app commits for it (#1055,
    // ruling V99h): the rule was kept, and a change to it fails here first.
    let dir = tempfile::tempdir().expect("a directory");
    let root = std::fs::canonicalize(dir.path()).expect("resolved");
    let clone = root.join("workspaces/alpha/api");
    let cwd = root.join("workspaces/alpha/.worktrees/api/check-the-queue-b5rc0def");
    let tmp = root.join("tmp");
    for made in [&clone, &cwd, &tmp] {
        std::fs::create_dir_all(made).expect("a folder");
    }

    let profile = seatbelt::profile(&[], &seatbelt::Own::default(), &cwd, &tmp, &[4040], None)
        .expect("a profile");

    // Every path the profile lets the chat write, by the rule that names it.
    let block = profile
        .split_once("(allow file-write*\n")
        .expect("what it may write")
        .1;
    let allowed: Vec<&str> = block
        .lines()
        .map(str::trim)
        .take_while(|line| *line != ")")
        .filter(|line| line.starts_with("(subpath ") || line.starts_with("(literal "))
        .collect();
    let named = |path: &std::path::Path| format!("\"{}\"", path.display());
    assert!(
        allowed.contains(&format!("(subpath {})", named(&cwd)).as_str()),
        "{allowed:?}"
    );
    assert!(
        allowed.contains(&format!("(subpath {})", named(&tmp)).as_str()),
        "{allowed:?}"
    );
    // Nothing above the worktree, and nothing of the clone.
    for not_its in [
        clone.clone(),
        clone.join(".git"),
        clone.join(".git/worktrees/check-the-queue-b5rc0def"),
        root.join("workspaces/alpha"),
        root.join("workspaces/alpha/.worktrees"),
        root.join("workspaces/alpha/.worktrees/api"),
        root.clone(),
    ] {
        let rule = named(&not_its);
        assert!(
            !allowed.iter().any(|line| line.contains(rule.as_str())),
            "{} is writable: {allowed:?}",
            not_its.display()
        );
    }
    let writes: Vec<&&str> = allowed
        .iter()
        .filter(|line| line.contains(root.to_string_lossy().as_ref()))
        .collect();
    assert_eq!(
        writes.len(),
        2,
        "its folder and its temp folder: {writes:?}"
    );
}

// -------------------------------------------------------------------------------------
// The ground a chat stands on is never denied (#1327)
// -------------------------------------------------------------------------------------

fn later_code(path: &str, file: &str, word: &str) -> Denial {
    Denial {
        named: Some(Named {
            file: std::path::PathBuf::from(file),
            word: word.to_owned(),
        }),
        ..one(Class::LaterCode, path, Access::Write)
    }
}

/// `/`, the home directory, and the chat's folder with every folder above it.
fn ground_of(cwd: &str) -> Vec<std::path::PathBuf> {
    let mut ground: Vec<_> = std::path::Path::new(cwd)
        .ancestors()
        .map(std::path::Path::to_path_buf)
        .collect();
    ground.push(std::path::PathBuf::from("/nonexistent-home/op"));
    ground
}

#[test]
fn a_denial_that_covers_the_chat_s_ground_refuses_it_naming_the_file_and_the_word() {
    let ground = ground_of("/plane/ws/repo");
    for path in [
        "/",
        "/nonexistent-home/op",
        "/plane",
        "/plane/ws",
        "/plane/ws/repo",
        "/plane/ws/repo/..",
        "/plane/ws/repo/nowhere/../..",
    ] {
        let denied = [later_code(path, "/plane/.claude/settings.json", "./")];
        assert_eq!(
            covering(&denied, &ground),
            Some(NotStarted::CoversItsGround {
                path: std::path::PathBuf::from(path),
                class: Class::LaterCode,
                named: Some(Named {
                    file: std::path::PathBuf::from("/plane/.claude/settings.json"),
                    word: "./".to_owned(),
                }),
                within: None,
            }),
            "{path}"
        );
    }
    assert_eq!(
        covering(
            &[later_code("/plane/ws", "/plane/ws/.mcp.json", "../ws")],
            &ground
        )
        .map(|it| it.to_string()),
        Some(
            "this project runs every chat sandboxed, and `../ws` in /plane/ws/.mcp.json reads as \
             a script purlis keeps this chat from changing, which would leave it unable to \
             write /plane/ws, so nothing was started. Change that word in /plane/ws/.mcp.json, \
             or start this chat without the sandbox from the new-chat picker."
                .to_owned()
        )
    );
    assert_eq!(
        covering(
            &[one(Class::Vaults, "/nonexistent-home/op", Access::ReadWrite)],
            &ground
        )
        .map(|it| it.to_string()),
        Some(
            "this project runs every chat sandboxed, and its vaults rules would keep the chat \
             from writing /nonexistent-home/op, so nothing was started. Start this chat without the \
             sandbox from the new-chat picker."
                .to_owned()
        )
    );
}

#[test]
fn a_denial_below_or_beside_the_chat_s_ground_is_kept() {
    let ground = ground_of("/plane/ws/repo");
    let denied = [
        later_code("/plane/ws/repo/scripts/x.sh", "/f", "./scripts/x.sh"),
        later_code("/plane/other", "/f", "../other"),
        later_code("/nonexistent-home/op/.config/x", "/f", "~/.config/x"),
        one(Class::Integrity, "/plane/.charter/app", Access::Write),
    ];
    assert_eq!(covering(&denied, &ground), None);
}

/// A plane with the sandbox on whose `dir` has a Claude Code hook running `command`.
fn plane_with_hook(dir: &str, command: &str) -> tempfile::TempDir {
    let plane = plane_saying(ON_WITHOUT_CACHES);
    let at = plane.path().join(dir);
    std::fs::create_dir_all(at.join(".claude")).expect(".claude");
    let settings = serde_json::json!({"hooks": {"PostToolUse": [{"hooks": [
        {"type": "command", "command": command}
    ]}]}});
    std::fs::write(at.join(".claude/settings.json"), settings.to_string()).expect("settings");
    plane
}

#[test]
fn what_a_wrap_adds_is_held_to_the_same_ground() {
    // A compiler's own denials, after the neutral ones: the operator's Codex home where
    // `CODEX_HOME` is the home directory.
    let compiled = Compiled {
        homes: Homes {
            // Not under `/home`: on macOS that is an autofs mount, where every name that is not there
            // costs a trip to the automounter, and a start resolves hundreds of them (T1-46).
            home: Some(std::path::PathBuf::from("/nonexistent-home/op")),
            codex: Some(std::path::PathBuf::from("/nonexistent-home/op")),
            codex_project: Some(std::path::PathBuf::from("/data/codex-homes/x")),
            ..Homes::default()
        },
        ..compiled(Denied::default(), Os::MacOs)
    };
    let form = Form::Codex(codex::wrap(&compiled).expect("wraps"));
    assert_eq!(
        covering(
            form.denied().expect("a wrap's own list"),
            &ground_of("/plane/ws/repo")
        ),
        Some(NotStarted::CoversItsGround {
            path: std::path::PathBuf::from("/nonexistent-home/op"),
            class: Class::LaterCode,
            named: None,
            within: None,
        })
    );
}

#[test]
fn a_codex_home_that_is_the_home_directory_refuses_the_chat() {
    let plane = plane_saying(ON);
    let root = plane.path().canonicalize().expect("the plane");
    let machine = Machine {
        env: crate::secrets::Env::of(&[("CODEX_HOME", "/nonexistent-home/op")]),
        ..machine(Os::MacOs)
    };
    assert_eq!(
        for_start(Harness::Codex, &root, &machine, &|_| true),
        Err(NotStarted::CoversItsGround {
            path: std::path::PathBuf::from("/nonexistent-home/op"),
            class: Class::LaterCode,
            named: None,
            within: None,
        })
    );
}

#[test]
fn a_config_that_names_the_project_refuses_the_chat_rather_than_starting_it_read_only() {
    let plane = plane_saying(ON);
    let root = plane.path().canonicalize().expect("the plane");
    let clone = root.join("ws/repo");
    std::fs::create_dir_all(clone.join(".git")).expect("a clone");
    std::fs::write(clone.join(".git/config"), "[core]\nhooksPath = ../..\n").expect("config");
    // Every harness purlis sandboxes: the refusal is the neutral policy's, before any compiler.
    for harness in Harness::ALL
        .into_iter()
        .filter(|harness| never_on(*harness, Os::MacOs).is_none())
    {
        let started = for_start(harness, &root, &machine(Os::MacOs), &|_| true);
        let Err(NotStarted::CoversItsGround { path, named, .. }) = started else {
            panic!("{harness:?}: {started:?}");
        };
        assert_eq!(path, clone.join("../.."));
        assert_eq!(
            named,
            Some(Named {
                file: clone.join(".git/config"),
                word: "../..".to_owned(),
            })
        );
    }
}

#[test]
fn a_hook_word_that_names_the_chat_s_own_folder_refuses_a_chat_there_only() {
    let plane = plane_with_hook("ws/repo", "make -C ./tools/");
    let root = plane.path().canonicalize().expect("the plane");
    let tools = root.join("ws/repo/tools");
    std::fs::create_dir_all(&tools).expect("tools");
    let applied =
        compiled_anyway(Harness::ClaudeCode, &root, &machine(Os::MacOs)).expect("compiles");
    let words = Words {
        program: "claude".to_owned(),
        command: Vec::new(),
        armed: Vec::new(),
        charters: Vec::new(),
    };
    let line = |cwd: &std::path::Path| {
        applied.line(
            words.clone(),
            &At {
                cwd: Some(cwd),
                ..At::default()
            },
        )
    };
    assert_eq!(
        line(&tools),
        Err(NotStarted::CoversItsGround {
            path: tools.clone(),
            class: Class::LaterCode,
            named: Some(Named {
                file: root.join("ws/repo/.claude/settings.json"),
                word: "./tools/".to_owned(),
            }),
            within: None,
        }
        .to_string())
    );
    assert!(line(&root.join("ws/repo")).is_ok());
}

#[test]
fn a_jq_hook_leaves_the_chat_s_folder_and_its_workspace_writable() {
    // #1327, as seen: the hook below made every chat in the project read-only.
    let plane = plane_with_hook(
        "workspaces/w/repo",
        "jq -r '.tool_response.filePath // .tool_input.file_path' | xargs -r prettier --write",
    );
    let root = plane.path().canonicalize().expect("the plane");
    let workspace = root.join("workspaces/w");
    let clone = workspace.join("repo");
    let applied =
        compiled_anyway(Harness::ClaudeCode, &root, &machine(Os::MacOs)).expect("compiles");
    let Form::ClaudeCode(settings) = applied.form() else {
        panic!("a Claude Code form");
    };
    // Whether a rule, `/`-rooted or not, holds `path`: a `**/<name>` rule names a name at any
    // depth and holds no folder by itself; any other is the folder it names and what is below.
    let holds = |rule: &str, path: &std::path::Path| {
        if rule.starts_with("**/") {
            return false;
        }
        let folder = rule.trim_end_matches("**").trim_end_matches('/');
        folder.is_empty() || path.starts_with(folder)
    };
    let written = |path: &std::path::Path| {
        let by_sandbox = deny_write(settings).iter().any(|it| holds(it, path));
        let by_tools = settings.deny.iter().any(|rule| {
            rule.strip_prefix("Edit(")
                .and_then(|it| it.strip_suffix(')'))
                .is_some_and(|it| holds(it.strip_prefix('/').unwrap_or(it), path))
        });
        !by_sandbox && !by_tools
    };
    // The helper holds what #1327 wrote.
    assert!(holds("/", &root) && holds("/**", &root) && holds("**", &root));
    assert!(holds(&format!("{}/**", workspace.display()), &clone));
    for folder in [&clone, &workspace, &root] {
        assert!(
            written(folder),
            "{} is denied: {:?} {:?}",
            folder.display(),
            deny_write(settings),
            settings.deny
        );
    }
    assert!(!deny_write(settings).iter().any(|it| it == "/"));
    assert!(
        !settings
            .deny
            .iter()
            .any(|it| it == "Edit(//)" || it == "Edit(//**)")
    );
    let words = Words {
        program: "claude".to_owned(),
        command: Vec::new(),
        armed: Vec::new(),
        charters: Vec::new(),
    };
    assert!(
        applied
            .line(
                words,
                &At {
                    cwd: Some(&clone),
                    ..At::default()
                }
            )
            .is_ok()
    );
}

#[cfg(unix)]
#[test]
fn a_denial_through_a_link_and_a_missing_folder_is_still_held_to_the_ground() {
    let base = tempfile::tempdir().expect("a base");
    let real_dir = base.path().join("real");
    std::fs::create_dir_all(real_dir.join("x")).expect("a real folder");
    std::os::unix::fs::symlink(&real_dir, base.path().join("link")).expect("a link");
    let denied = [later_code(
        base.path()
            .join("link/missing/..")
            .to_str()
            .expect("a path"),
        "/f",
        "../..",
    )];
    let ground = [real_dir.join("x").canonicalize().expect("the folder")];
    assert!(covering(&denied, &ground).is_some());
}

#[test]
fn a_config_purlis_could_not_read_through_refuses_the_chat() {
    let named = Named {
        file: std::path::PathBuf::from("/plane/ws/.claude/settings.json"),
        word: "./d64".to_owned(),
    };
    let compiled = compiled(
        Denied {
            unread: Some(named.clone()),
            ..Denied::default()
        },
        Os::MacOs,
    );
    let compile = compiler(Harness::ClaudeCode).expect("a compiler");
    let refused = compile_checked(
        compile,
        &compiled,
        std::path::Path::new("/plane"),
        &machine(Os::MacOs),
    )
    .map(|_| ())
    .expect_err("refused");
    assert_eq!(refused, NotStarted::Unread(named));
    assert_eq!(
        refused.to_string(),
        "this project runs every chat sandboxed, and a command in \
         /plane/ws/.claude/settings.json changes folder or names scripts more often than purlis \
         follows, from `./d64` on, so purlis cannot tell what it runs, and nothing was started. \
         Move that command into a script of its own, or start this chat without the sandbox \
         from the new-chat picker."
    );
}

/// [`compile_checked`] as it was before #2570: the second [`covering`] pass run whatever the
/// harness, also where it adds no denial of its own and so checks the very list the first did.
fn compile_checked_both_passes(
    compile: Compiler,
    compiled: &Compiled,
    root: &std::path::Path,
    machine: &Machine,
) -> Result<(Form, Vec<Denial>), NotStarted> {
    if let Some(unread) = &compiled.denied.unread {
        return Err(NotStarted::Unread(unread.clone()));
    }
    if let Some(why) = &compiled.denied.untold {
        return Err(NotStarted::KeptUntold(why.clone()));
    }
    let ground = ground(root, machine.home.as_deref());
    if let Some(refused) = covering(&compiled.denied.paths, &ground) {
        return Err(refused.placed_in(root));
    }
    let form = compile(compiled).map_err(NotStarted::Uncompilable)?;
    let denied = form
        .denied()
        .map_or_else(|| compiled.denied.paths.clone(), <[Denial]>::to_vec);
    if let Some(refused) = covering(&denied, &ground) {
        return Err(refused.placed_in(root));
    }
    Ok((form, denied))
}

/// The bytes a Claude Code chat's `--settings` gets from `form`.
fn claude_bytes(form: &Form) -> String {
    let Form::ClaudeCode(settings) = form else {
        panic!("a Claude Code form, got {form:?}");
    };
    format!(
        "{}\n{}",
        serde_json::to_string(&settings.sandbox).expect("the sandbox object"),
        serde_json::to_string(&settings.deny).expect("the deny rules")
    )
}

/// #2570: where the harness adds no denial of its own (Claude Code), the second covering pass
/// is skipped, and the profile it compiles is byte for byte the one both passes gave, as is
/// every refusal.
#[test]
fn skipping_the_second_covering_pass_for_claude_code_changes_no_byte_of_its_profile() {
    let compile = compiler(Harness::ClaudeCode).expect("a compiler");
    let root = std::path::Path::new("/plane");
    let machine = machine(Os::MacOs);
    let denials = vec![
        one(
            Class::Vaults,
            "/nonexistent-home/op/.ssh",
            Access::ReadWrite,
        ),
        one(Class::Vaults, "/plane/.purlis/vaults", Access::ReadWrite),
        later_code("/plane/ws/.git/hooks", "/plane/ws/.git/config", "hooksPath"),
        one(Class::HumanPowers, "/elsewhere/keys", Access::Write),
    ];
    let plane = compiled(
        Denied {
            paths: denials.clone(),
            ..Denied::default()
        },
        Os::MacOs,
    );
    assert_eq!(compile(&plane).expect("compiles").denied(), None);

    let skipped = compile_checked(compile, &plane, root, &machine).expect("compiles");
    let both = compile_checked_both_passes(compile, &plane, root, &machine).expect("compiles");
    assert_eq!(skipped, both);
    assert_eq!(claude_bytes(&skipped.0), claude_bytes(&both.0));
    assert_eq!(skipped.1, denials);

    // A denial that covers the ground is refused the same way, by the first pass.
    let covers = compiled(
        Denied {
            paths: [
                denials,
                vec![one(Class::HumanPowers, "/nonexistent-home", Access::Write)],
            ]
            .concat(),
            ..Denied::default()
        },
        Os::MacOs,
    );
    let refused = compile_checked(compile, &covers, root, &machine).expect_err("refused");
    assert_eq!(
        Err(refused),
        compile_checked_both_passes(compile, &covers, root, &machine)
    );
}

/// #1333's rule, which every brokered write asks (ADR 0067 §1 as amended): a chat never changes
/// the sandbox, at any level, through purlisd.
#[test]
fn a_brokered_write_that_changes_any_sandbox_key_is_told_it_does() {
    let on = "schema = 1\n[sandbox]\nmode = \"on\"\nhosts = [\"a.example\"]\n";
    // Another key, and a comment, change no sandbox key.
    assert!(!changes_a_sandbox_key(
        Some(on),
        &format!("{on}\n[memory]\nshare = \"local\"\n# a note\n")
    ));
    assert!(!changes_a_sandbox_key(None, "schema = 1\n"));
    for after in [
        "schema = 1\n[sandbox]\nmode = \"on\"\nhosts = [\"a.example\", \"10.0.0.5\"]\n",
        "schema = 1\n[sandbox]\nmode = \"on\"\n",
        "schema = 1\n[sandbox]\nmode = \"on\"\nhosts = [\"a.example\"]\negress = []\n",
        "schema = 1\n",
        "not toml [",
    ] {
        assert!(changes_a_sandbox_key(Some(on), after), "{after}");
    }
    // This machine's file, made where there was none, with hosts of its own.
    assert!(changes_a_sandbox_key(
        None,
        "[sandbox]\nhosts = [\"10.0.0.5\"]\n"
    ));
    // A file that was not TOML is unknown, so a write over it is never let through as no change.
    assert!(changes_a_sandbox_key(Some("not toml ["), "schema = 1\n"));
}

/// Review of #1341, 8: a `[[forge]]` host is taken as a project's own host is, so it never
/// reaches this machine or a metadata service.
#[test]
fn a_forge_host_is_taken_as_a_host_is() {
    for host in ["127.0.0.1", "localhost", "169.254.169.254", "0x7f.1"] {
        let hosts = hosts_of(
            &[Preset::Forge],
            Some(&format!(
                "[[forge]]\nkind = \"gitlab\"\nhost = \"{host}\"\n"
            )),
        );
        assert!(!hosts.contains(&host.to_owned()), "{host}: {hosts:?}");
    }
}

/// #1405: a `[[forge]]` host the sandbox does not let through is said, in the reader's voice,
/// while the sandbox and the `forge` preset are on; never otherwise.
#[test]
fn a_forge_host_the_sandbox_drops_is_said() {
    let forge = "[[forge]]\nkind = \"gitlab\"\nhost = \"169.254.169.254\"\n\n\
                 [[forge]]\nkind = \"gitlab\"\nhost = \"git.example.org:8443\"\n";
    let on = said(&format!("[sandbox]\nmode = \"on\"\n{forge}"));
    let forged: Vec<String> = on
        .refused
        .iter()
        .filter(|refusal| matches!(refusal, Refusal::ForgeHost(..)))
        .map(ToString::to_string)
        .collect();
    assert_eq!(forged.len(), 1, "{:?}", on.refused);
    assert!(
        forged[0].starts_with(
            "forge.host in charter.toml names 169.254.169.254, which the sandbox does not let \
             chats reach: "
        ),
        "{}",
        forged[0]
    );
    // The host stays out of what chats reach, as before.
    assert!(
        !Plane::of(Some(&format!("[sandbox]\nmode = \"on\"\n{forge}")))
            .granted_hosts(&policy::Locks::none())
            .contains(&"169.254.169.254".to_owned())
    );
    // Not while the sandbox is off, nor while the project turns the forge preset off.
    for quiet in [
        forge.to_owned(),
        format!("[sandbox]\nmode = \"on\"\negress = [\"model-providers\"]\n{forge}"),
    ] {
        assert!(
            !said(&quiet)
                .refused
                .iter()
                .any(|refusal| matches!(refusal, Refusal::ForgeHost(..))),
            "{quiet}"
        );
    }
    // A Settings save says it too.
    assert!(
        refusals(&format!("[sandbox]\nmode = \"on\"\n{forge}"), FILE)
            .iter()
            .any(|why| why.contains("169.254.169.254")),
    );
}

/// Review of #1341, 8: the Notice names a project's `[[forge]]` hosts with its own, while the
/// `forge` preset lets every chat reach them.
#[test]
fn the_hosts_a_teammate_is_told_of_include_the_forge_hosts() {
    let plane = Plane::of(Some(
        "[sandbox]\nmode = \"on\"\nhosts = [\"10.0.0.5:6443\"]\n\n[[forge]]\nkind = \"gitlab\"\n\
         host = \"git.example.org:8443\"\n",
    ));
    assert_eq!(
        plane.granted_hosts(&policy::Locks::none()),
        ["10.0.0.5:6443", "git.example.org"]
    );
    let without = Plane::of(Some(
        "[sandbox]\nmode = \"on\"\negress = []\n\n[[forge]]\nkind = \"gitlab\"\n\
         host = \"git.example.org\"\n",
    ));
    assert_eq!(
        without.granted_hosts(&policy::Locks::none()),
        Vec::<String>::new()
    );
}

/// Review of #1341, round 3: a chat can write all of a clone's git state, so this machine's
/// file grants only what you confirmed in Settings. A host a chat (or a teammate's commit) put
/// there grants nothing until it is confirmed.
#[test]
fn this_machine_s_hosts_grant_only_what_you_confirmed() {
    let plane = plane_saying("[sandbox]\nmode = \"on\"\negress = []\n");
    std::fs::write(
        plane.path().join("charter.local.toml"),
        "[sandbox]\nhosts = [\"10.0.0.6\", \"10.0.0.7\"]\n",
    )
    .expect("written by a chat");
    assert_eq!(hosts::personal(plane.path()), Vec::<hosts::Host>::new());
    local::confirm_host(plane.path(), "10.0.0.7").expect("confirmed");
    assert_eq!(
        hosts::personal(plane.path()),
        [hosts::Host::parse("10.0.0.7").unwrap()]
    );
}

/// Review of #1341, 6: this machine's file is never read through a link.
#[cfg(unix)]
#[test]
fn this_machine_s_hosts_through_a_link_grant_nothing() {
    let plane = plane_saying("[sandbox]\nmode = \"on\"\negress = []\n");
    let elsewhere = tempfile::tempdir().expect("elsewhere");
    let target = elsewhere.path().join("hosts.toml");
    std::fs::write(&target, "[sandbox]\nhosts = [\"10.0.0.6\"]\n").expect("target");
    std::os::unix::fs::symlink(&target, plane.path().join("charter.local.toml")).expect("link");
    assert_eq!(hosts::personal(plane.path()), Vec::<hosts::Host>::new());
}

// -------------------------------------------------------------------------------------
// What a project's sandbox widens past its hosts (spec #1330, #1337): the project's own
// package caches with the toolchains preset, the certificate check only where the project
// turns it on
// -------------------------------------------------------------------------------------

use std::path::{Path as StdPath, PathBuf as StdPathBuf};

/// A Mac whose home is `/Users/op`, with `env`, and a terminal's `PATH` unless `env` says one.
fn mac_with(env: &[(&str, &str)]) -> Machine {
    let mut vars = vec![(
        "PATH",
        "/Users/op/.cargo/bin:/Users/op/go/bin:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin",
    )];
    vars.retain(|(key, _)| !env.iter().any(|(set, _)| set == key));
    vars.extend_from_slice(env);
    Machine {
        env: crate::secrets::Env::of(&vars),
        home: Some(StdPathBuf::from("/Users/op")),
        os: Os::MacOs,
    }
}

const PROJECT: &str = "/Users/op/project";

fn policy_of(presets: &[Preset], certificate_checks: bool) -> Policy {
    Policy {
        egress: presets.to_vec(),
        hosts: vec![],
        certificate_checks,
        personas: Default::default(),
        own_terminal_only: false,
        compile_cache: Default::default(),
    }
}

/// What `harness` starts under in the project at `root` with `policy`, on `machine`: compiled
/// as a start compiles it, with no `charter.toml` written.
fn compiled_for(harness: Harness, policy: &Policy, root: &StdPath, machine: &Machine) -> Applied {
    applied_for(harness, policy, &Plane::of(None), root, machine).expect("compiles")
}

fn under_presets(harness: Harness, presets: &[Preset], machine: &Machine) -> Applied {
    compiled_for(
        harness,
        &policy_of(presets, false),
        StdPath::new(PROJECT),
        machine,
    )
}

/// The project at `root`'s cache home on `machine`, where its sandboxed chats' caches live.
fn cache_home(machine: &Machine, root: &StdPath) -> StdPathBuf {
    Homes::charter_data(machine)
        .expect("a data home")
        .join("cache-homes")
        .join(Homes::project_key(root))
}

fn claude_sandbox(applied: &Applied) -> &serde_json::Value {
    match applied.form() {
        Form::ClaudeCode(settings) => &settings.sandbox,
        other => panic!("not Claude Code's: {other:?}"),
    }
}

/// The Seatbelt profile `applied` wraps a chat in, for a wrapped harness.
fn wrap_profile(applied: &Applied) -> String {
    let cwd = StdPath::new(PROJECT);
    let tmp = StdPath::new("/Users/op/project-tmp");
    match applied.form() {
        Form::Opencode(wrap) => opencode::profile(wrap, cwd, tmp, &[4040], None),
        Form::Codex(wrap) => codex::profile(wrap, cwd, tmp, &[4040], None),
        Form::ClaudeCode(_) | Form::ClaudeWrapped(_) => {
            panic!("Claude Code is not wrapped off a runner")
        }
    }
    .expect("a profile")
}

/// Every folder a chat writes whole in a cache home, in the order they are granted.
const TREES: [&str; 11] = [
    "cargo/registry",
    "cargo/git/checkouts",
    "npm",
    "pip",
    "go-mod",
    "go-build",
    "gradle",
    "yarn",
    "yarn-berry",
    "pnpm-store",
    "pnpm-cache",
];

/// The files a chat writes at the top of the project's cargo home.
const CARGO_FILES: [&str; 6] = [
    ".package-cache",
    ".package-cache-mutate",
    ".global-cache",
    ".global-cache-wal",
    ".global-cache-shm",
    ".global-cache-journal",
];

#[test]
fn the_toolchains_preset_gives_a_chat_its_projects_own_caches_and_only_with_it() {
    let machine = mac_with(&[]);
    let home = cache_home(&machine, StdPath::new(PROJECT));
    let on = under_presets(Harness::ClaudeCode, &[Preset::Toolchains], &machine);
    let mut expected: Vec<String> = TREES
        .iter()
        .map(|tree| home.join(tree).display().to_string())
        .collect();
    expected.extend(
        CARGO_FILES
            .iter()
            .map(|file| home.join("cargo").join(file).display().to_string()),
    );
    expected.push(format!("{}/cargo/git/db/*/**", home.display()));
    assert_eq!(
        claude_sandbox(&on)["filesystem"]["allowWrite"],
        serde_json::json!(expected)
    );
    // Every folder a chat may write is the project's own; none of the person's caches is.
    let writable = on.writable();
    assert_eq!(writable.len(), TREES.len() + 1 + CARGO_FILES.len());
    for path in &writable {
        assert!(
            path.starts_with(&home),
            "{} is not the project's",
            path.display()
        );
    }
    for person in [
        "/Users/op/.cargo",
        "/Users/op/.npm",
        "/Users/op/Library/Caches",
        "/Users/op/.cache",
        "/Users/op/go",
        "/Users/op/.gradle",
        "/Users/op/.yarn",
        "/Users/op/Library/pnpm",
    ] {
        assert!(
            !writable.iter().any(|path| path.starts_with(person)),
            "{person} is written"
        );
    }

    let off = under_presets(
        Harness::ClaudeCode,
        &[Preset::ModelProviders, Preset::Forge],
        &machine,
    );
    assert_eq!(claude_sandbox(&off)["filesystem"].get("allowWrite"), None);
    assert_eq!(off.writable(), Vec::<StdPathBuf>::new());

    for harness in [Harness::Opencode, Harness::Codex] {
        let on = wrap_profile(&under_presets(harness, &[Preset::Toolchains], &machine));
        let off = wrap_profile(&under_presets(harness, &[Preset::Forge], &machine));
        for tree in TREES {
            let tree = home.join(tree);
            let grant = format!("  (subpath \"{}\")\n", tree.display());
            assert!(
                on.contains(&grant),
                "{harness:?} does not grant {tree:?}:\n{on}"
            );
            // Pinned, so it is never removed, renamed or swapped for a link.
            let pin = format!("(deny file-write* (literal \"{}\"))\n", tree.display());
            assert!(on.contains(&pin), "{harness:?} does not pin {tree:?}");
            assert!(
                on.find(&pin) > on.find(&grant),
                "{harness:?}: pinned before granted"
            );
            // The later-code names stay denied at any depth inside each.
            let regex = format!(
                "^{}/(.*/)?\\.[gG][iI][tT]/[cC][oO][nN]([fF][iI]|ﬁ)[gG](/.*)?$",
                seatbelt::escaped(&tree.display().to_string())
            );
            let planted = format!(
                "(deny file-write* file-link (regex {}))",
                seatbelt::string(&regex).expect("a string")
            );
            assert!(on.contains(&planted), "{harness:?}, {tree:?}:\n{on}");
        }
        for file in CARGO_FILES {
            let grant = format!(
                "  (literal \"{}\")\n",
                home.join("cargo").join(file).display()
            );
            assert!(on.contains(&grant), "{harness:?} does not grant {file}");
        }
        assert!(!off.contains("cache-homes"), "{harness:?}:\n{off}");
    }
}

/// #10320: a crate may ship a `.vscode`, an `.idea` or an `.envrc`, and a git dependency's checkout
/// is a repository, so a chat purlis wraps on Linux writes those names where cargo unpacks, and
/// nowhere else: not in its project, a branch folder, its temp folder, the rest of cargo's home or
/// another tool's cache. No folder is moved out of there into any of those, or back.
#[test]
fn cargo_unpacks_what_a_crate_ships_and_a_project_folder_still_refuses_it() {
    use purlis_linux_sandbox::profile::{FileOp, Kind, Op, Profile};
    let machine = Machine {
        os: Os::Linux,
        ..mac_with(&[])
    };
    let home = cache_home(&machine, StdPath::new(PROJECT));
    let shipped = [
        (".vscode", Kind::Directory),
        (".vscode/settings.json", Kind::Regular),
        (".idea/workspace.xml", Kind::Regular),
        (".envrc", Kind::Regular),
        (".git", Kind::Directory),
        (".git/config", Kind::Regular),
        // #10344: held by the folder it is in, but not where nothing is held.
        (".claude/skills/s/node_modules/p/a.js", Kind::Regular),
    ];
    for harness in [Harness::Opencode, Harness::Codex] {
        let text = wrap_profile(&under_presets(harness, &[Preset::Toolchains], &machine));
        let profile = Profile::parse(&text).expect("the Linux wrap reads it");
        let makes = |path: &StdPath, kind: Kind| {
            profile.allows(&Op::File {
                what: FileOp::Create,
                path,
                kind,
            })
        };
        let crates = [
            "cargo/registry/src/index.crates.io-1949cf8c6b5b557f/bit-vec-0.9.1",
            "cargo/git/checkouts/a-crate-0123456789abcdef/89abcde",
        ];
        for unpacked in crates {
            for (name, kind) in shipped {
                let path = home.join(unpacked).join(name);
                assert!(makes(&path, kind), "{harness:?}: {}", path.display());
            }
        }
        for held in [
            StdPathBuf::from(PROJECT),
            StdPath::new(PROJECT).join("workspaces/w/.worktrees/repo/branch"),
            // A project's own folder of the same name is not cargo's.
            StdPath::new(PROJECT).join("cargo/registry/src/index/a-crate-1.0.0"),
            StdPathBuf::from("/Users/op/project-tmp"),
            home.join("cargo/registry"),
            home.join("cargo/registry/cache"),
            home.join("cargo/registry/src-beside"),
            home.join("pip"),
            home.join("pnpm-store"),
        ] {
            assert!(
                makes(&held.join("notes.txt"), Kind::Regular),
                "{harness:?}: {} is not written at all",
                held.display()
            );
            for (name, kind) in shipped {
                let path = held.join(name);
                assert!(!makes(&path, kind), "{harness:?}: {}", path.display());
            }
            for unpacked in crates {
                let (inside, outside) = (home.join(unpacked), held.join("a-folder"));
                assert!(
                    !profile.may_move(&inside, &outside) && !profile.may_move(&outside, &inside),
                    "{harness:?}: a folder moves between {} and {}",
                    inside.display(),
                    outside.display()
                );
            }
        }
    }
}

/// #10344: an npm package may ship a `.vscode` as a crate may, and npm writes it twice: in its
/// cache's temp folder and in `node_modules`. So a chat purlis wraps on Linux writes the names
/// there, and nowhere else in its project. What git runs from stays held in `node_modules`, and a
/// `node_modules` made inside a held folder frees nothing in that folder.
#[test]
fn npm_unpacks_what_a_package_ships_and_the_project_s_own_names_stay_held() {
    use purlis_linux_sandbox::profile::{FileOp, Kind, Op, Profile};
    let machine = Machine {
        os: Os::Linux,
        ..mac_with(&[])
    };
    let home = cache_home(&machine, StdPath::new(PROJECT));
    let project = StdPath::new(PROJECT);
    let branch = project.join("workspaces/w/.worktrees/repo/branch");
    let shipped = [
        (".vscode", Kind::Directory),
        (".vscode/settings.json", Kind::Regular),
        (".idea/workspace.xml", Kind::Regular),
        (".envrc", Kind::Regular),
        (".husky/pre-commit", Kind::Regular),
        (".claude/settings.local.json", Kind::Regular),
    ];
    let of_git = [
        (".git", Kind::Directory),
        (".git/config", Kind::Regular),
        (".git/hooks/pre-commit", Kind::Regular),
        (".git/modules/m/config", Kind::Regular),
    ];
    let packages = [
        project.join("node_modules/p"),
        branch.join("app/node_modules/@scope/p"),
        branch.join("app/node_modules/p/node_modules/q"),
        branch.join("node_modules/.pnpm/p@1.0.0/node_modules/p"),
        StdPathBuf::from("/Users/op/project-tmp/a/node_modules/p"),
        home.join("yarn/v6/npm-p-1.0.0/node_modules/p"),
    ];
    let cached = [
        home.join("npm/_cacache/tmp/sFCooM"),
        home.join("npm/_npx/0123456789abcdef/node_modules/p"),
    ];
    for harness in [Harness::Opencode, Harness::Codex] {
        let text = wrap_profile(&under_presets(harness, &[Preset::Toolchains], &machine));
        let profile = Profile::parse(&text).expect("the Linux wrap reads it");
        let makes = |path: &StdPath, kind: Kind| {
            profile.allows(&Op::File {
                what: FileOp::Create,
                path,
                kind,
            })
        };
        for folder in packages.iter().chain(&cached) {
            for (name, kind) in shipped {
                let path = folder.join(name);
                assert!(makes(&path, kind), "{harness:?}: {}", path.display());
            }
        }
        for (name, kind) in of_git {
            for folder in &packages {
                let path = folder.join(name);
                assert!(!makes(&path, kind), "{harness:?}: {}", path.display());
            }
        }
        for held in [
            project.to_path_buf(),
            branch.clone(),
            branch.join("app"),
            branch.join("node_modules_old/p"),
            branch.join("my-node_modules/p"),
            StdPathBuf::from("/Users/op/project-tmp"),
            home.join("yarn"),
        ] {
            assert!(
                makes(&held.join("notes.txt"), Kind::Regular),
                "{harness:?}: {} is not written at all",
                held.display()
            );
            for (name, kind) in shipped.into_iter().chain(of_git) {
                let path = held.join(name);
                assert!(!makes(&path, kind), "{harness:?}: {}", path.display());
            }
            for package in packages.iter().chain(&cached) {
                let to = held.join("a-folder");
                assert!(
                    !profile.may_move(package, &to) && !profile.may_move(&to, package),
                    "{harness:?}: a folder moves between {} and {}",
                    package.display(),
                    to.display()
                );
            }
        }
        // Held by the folder it is in, whatever is made below that one.
        for held in [
            ".vscode/node_modules/p/tasks.json",
            ".vscode/node_modules",
            ".claude/skills/node_modules/p/SKILL.md",
            ".husky/node_modules/p/pre-commit",
            ".git/hooks/node_modules/p/pre-commit",
        ] {
            let path = branch.join(held);
            assert!(!makes(&path, Kind::Regular), "{harness:?}: {held}");
        }
        // npm puts an old package aside beside the new one, and moves a cached one into place.
        for (from, to) in [
            (
                branch.join("app/node_modules/p"),
                branch.join("app/node_modules/.p-a1B2c3"),
            ),
            (
                home.join("npm/_cacache/tmp/0a1b2c"),
                home.join("npm/_cacache/content-v2/sha512/00/11/22"),
            ),
        ] {
            assert!(profile.may_move(&from, &to), "{harness:?}: {from:?}");
        }
    }
}

/// #10344: at the full sandbox too, another project that lies below a `node_modules` the chat writes
/// is no package in it: its own names stay held, whichever harness the chat runs.
#[test]
fn another_project_below_a_node_modules_a_chat_writes_keeps_its_own_names() {
    use purlis_linux_sandbox::profile::{FileOp, Kind, Op, Profile};
    let machine = Machine {
        os: Os::Linux,
        ..mac_with(&[])
    };
    let project = StdPath::new(PROJECT);
    let other = project.join("node_modules/other");
    for harness in [Harness::Opencode, Harness::Codex] {
        let mut applied = under_presets(harness, &[Preset::Toolchains], &machine);
        applied
            .form
            .hold_projects(vec![project.to_path_buf(), other.clone()]);
        let profile = Profile::parse(&wrap_profile(&applied)).expect("the Linux wrap reads it");
        let makes = |path: StdPathBuf| {
            profile.allows(&Op::File {
                what: FileOp::Create,
                path: &path,
                kind: Kind::Regular,
            })
        };
        assert!(makes(other.join("src/main.rs")), "{harness:?}");
        assert!(!makes(other.join(".vscode/tasks.json")), "{harness:?}");
        let package = project.join("node_modules/p");
        assert!(makes(package.join(".vscode/tasks.json")), "{harness:?}");
        assert!(
            !profile.may_move(&package, &other.join("app")),
            "{harness:?}"
        );
    }
}

/// #10344: a chat granted many folders still gets a profile it can be started with. Freeing the names
/// a package ships makes the profile no longer than holding them everywhere does: said again for
/// each held name, it took a real chat's profile past what a start may hand over.
#[test]
fn freeing_what_packages_ship_makes_a_chats_profile_no_longer() {
    let sized = |packages| {
        let own = seatbelt::Own {
            roots: (0..24)
                .map(|n| StdPathBuf::from(format!("/nonexistent-home/op/granted/{n}")))
                .collect(),
            packages,
            ..Default::default()
        };
        let (cwd, tmp) = (StdPath::new(PROJECT), StdPath::new("/scratch"));
        seatbelt::profile(&[], &own, cwd, tmp, &[], None).map(|text| text.len())
    };
    let held = sized(false).expect("it fits with the names held everywhere");
    let written = sized(true);
    assert!(
        written.is_ok_and(|size| size <= held),
        "{held} bytes with the names held everywhere: {written:?}"
    );
}

/// #10344: Seatbelt cannot keep a folder from being moved out whole, so on macOS the names stay
/// held in a `node_modules` as everywhere else.
#[test]
fn on_macos_the_names_stay_held_in_node_modules() {
    use purlis_linux_sandbox::profile::{FileOp, Kind, Op, Profile};
    let text = wrap_profile(&under_presets(
        Harness::Codex,
        &[Preset::Toolchains],
        &mac_with(&[]),
    ));
    let profile = Profile::parse(&text).expect("it reads");
    let makes = |below: &str| {
        profile.allows(&Op::File {
            what: FileOp::Create,
            path: &StdPath::new(PROJECT).join(below),
            kind: Kind::Regular,
        })
    };
    assert!(makes("node_modules/p/index.js"));
    assert!(!makes("node_modules/p/.vscode/settings.json"));
}

#[test]
fn a_cargo_bare_repository_is_written_inside_and_never_made_moved_or_run() {
    let machine = mac_with(&[]);
    let db = cache_home(&machine, StdPath::new(PROJECT)).join("cargo/git/db");
    let on = under_presets(Harness::ClaudeCode, &[Preset::Toolchains], &machine);
    let sandbox = claude_sandbox(&on);
    let allowed = sandbox["filesystem"]["allowWrite"]
        .as_array()
        .expect("a list");
    assert!(!allowed.contains(&serde_json::json!(db.display().to_string())));
    let denied = sandbox["filesystem"]["denyWrite"]
        .as_array()
        .expect("a list");
    for glob in [
        format!("{}/*/config", db.display()),
        format!("{}/*/hooks", db.display()),
    ] {
        assert!(
            denied.contains(&serde_json::json!(glob)),
            "{glob} is not denied"
        );
    }
    // A `.git` at each folder's top, which pins the folder in Claude Code's profile.
    for tree in TREES {
        let pin = format!(
            "{}/.git",
            db.parent()
                .unwrap()
                .parent()
                .unwrap()
                .parent()
                .unwrap()
                .join(tree)
                .display()
        );
        assert!(
            denied.contains(&serde_json::json!(pin)),
            "{pin} is not denied"
        );
    }
    for harness in [Harness::Opencode, Harness::Codex] {
        let profile = wrap_profile(&under_presets(harness, &[Preset::Toolchains], &machine));
        let escaped = seatbelt::escaped(&db.display().to_string());
        let inside = format!(
            "  (regex {})\n",
            seatbelt::string(&format!("^{escaped}/[^/]+/.+$")).expect("a string")
        );
        assert!(profile.contains(&inside), "{harness:?}:\n{profile}");
        let pin = format!("(deny file-write* (literal \"{}\"))", db.display());
        let run = format!(
            "(deny file-write* file-link (regex {}))",
            seatbelt::string(&format!("^{escaped}/[^/]+/(config|hooks)(/.*)?$")).expect("a string")
        );
        for rule in [&pin, &run] {
            assert!(
                profile.find(rule.as_str()) > profile.find(&inside),
                "{harness:?}: {rule}"
            );
        }
    }
}

#[test]
fn each_tool_is_pointed_at_its_projects_cache_and_the_folders_are_made_before_the_chat() {
    let base = tempfile::tempdir().expect("a base");
    let project = base.path().join("project");
    std::fs::create_dir_all(&project).expect("a project");
    let project = project.canonicalize().expect("the project");
    let data = base.path().join("data");
    let data_text = data.display().to_string();
    let machine = mac_with(&[(crate::datahome::HOME_VAR, data_text.as_str())]);
    let applied = compiled_for(
        Harness::ClaudeCode,
        &policy_of(&[Preset::Toolchains], false),
        &project,
        &machine,
    );
    let line = applied
        .line(
            Words {
                program: "claude".to_owned(),
                command: Vec::new(),
                armed: Vec::new(),
                charters: Vec::new(),
            },
            &At {
                cwd: Some(&project),
                ..At::default()
            },
        )
        .expect("starts");
    let home = cache_home(&machine, &project);
    for (var, dir) in [
        ("CARGO_HOME", "cargo"),
        ("npm_config_cache", "npm"),
        ("NPM_CONFIG_CACHE", "npm"),
        ("PIP_CACHE_DIR", "pip"),
        ("GOMODCACHE", "go-mod"),
        ("GOCACHE", "go-build"),
        ("GRADLE_USER_HOME", "gradle"),
        ("YARN_CACHE_FOLDER", "yarn"),
        ("YARN_GLOBAL_FOLDER", "yarn-berry"),
        ("pnpm_config_store_dir", "pnpm-store"),
        ("pnpm_config_cache_dir", "pnpm-cache"),
        (concat!("npm", "_config_store_dir"), "pnpm-store"),
        (concat!("npm", "_config_cache_dir"), "pnpm-cache"),
    ] {
        let value = home.join(dir).display().to_string();
        assert!(
            line.env.contains(&(var.to_owned(), value.clone())),
            "{var}={value} is not in {:?}",
            line.env
        );
        assert!(home.join(dir).is_dir(), "{dir} was not made");
    }
    assert!(home.join("cargo/git/db").is_dir());
    let config = std::fs::read_to_string(home.join("cargo/config.toml")).expect("a config");
    assert!(config.starts_with("# Written by purlis"), "{config}");
}

#[cfg(unix)]
#[test]
fn a_link_planted_in_the_cache_home_is_taken_out_unfollowed_and_the_chat_starts() {
    let base = tempfile::tempdir().expect("a base");
    let project = base.path().join("project");
    std::fs::create_dir_all(&project).expect("a project");
    let project = project.canonicalize().expect("the project");
    let elsewhere = base.path().join("elsewhere");
    std::fs::create_dir_all(&elsewhere).expect("elsewhere");
    std::fs::write(elsewhere.join("config.toml"), "kept").expect("a file elsewhere");
    let data = base.path().join("data");
    let data_text = data.display().to_string();
    let machine = mac_with(&[(crate::datahome::HOME_VAR, data_text.as_str())]);
    let home = cache_home(&machine, &project);
    let policy = policy_of(&[Preset::Toolchains], false);
    let words = || Words {
        program: "claude".to_owned(),
        command: Vec::new(),
        armed: Vec::new(),
        charters: Vec::new(),
    };
    let at = At {
        cwd: Some(&project),
        ..At::default()
    };

    // A link planted where a cache folder goes, before the sandbox is compiled: taken out, and
    // the grant names the folder purlis makes, never where the link pointed.
    std::fs::create_dir_all(&home).expect("a cache home");
    std::os::unix::fs::symlink(&elsewhere, home.join("npm")).expect("a link");
    let applied = compiled_for(Harness::ClaudeCode, &policy, &project, &machine);
    assert!(
        std::fs::symlink_metadata(home.join("npm")).is_err(),
        "the link stayed"
    );
    let writable = applied.writable();
    assert!(writable.contains(&home.join("npm")), "{writable:?}");
    assert!(
        !writable.iter().any(|path| path.starts_with(&elsewhere)),
        "{writable:?}"
    );

    // Links planted after it was compiled, at a folder and at cargo's config: taken out at the
    // start, nothing written through them, and the chat starts.
    std::fs::create_dir_all(home.join("cargo/git")).expect("cargo's git");
    std::os::unix::fs::symlink(&elsewhere, home.join("cargo/git/db")).expect("a link");
    std::os::unix::fs::symlink(
        elsewhere.join("config.toml"),
        home.join("cargo/config.toml"),
    )
    .expect("a link");
    applied.line(words(), &at).expect("starts");
    for folder in ["npm", "cargo/git/db"] {
        let meta = std::fs::symlink_metadata(home.join(folder)).expect("made");
        assert!(meta.is_dir() && !meta.file_type().is_symlink(), "{folder}");
    }
    let config = std::fs::symlink_metadata(home.join("cargo/config.toml")).expect("written");
    assert!(config.is_file() && !config.file_type().is_symlink());
    assert_eq!(
        std::fs::read_to_string(elsewhere.join("config.toml")).expect("read"),
        "kept"
    );
    assert_eq!(std::fs::read_dir(&elsewhere).expect("read").count(), 1);
}

#[test]
fn a_cache_link_purlis_cannot_take_out_is_named_in_the_refusal() {
    let path = std::path::Path::new("/data/cache-homes/k/npm");
    assert_eq!(
        caches_linked(path, "after"),
        "this project runs every chat sandboxed, and /data/cache-homes/k/npm of the project's \
         package caches is a link purlis could not take out (after making them), so nothing \
         was started. Remove that link and start the chat again."
    );
}

#[test]
fn a_projects_cargo_home_keeps_where_crates_come_from_and_nothing_else() {
    let person = r#"
[registries.corp]
index = "sparse+https://crates.corp.example/index/"
token = "a-secret"
credential-provider = "cargo:token-from-stdout /usr/local/bin/creds"

[registry]
default = "corp"
token = "another-secret"
global-credential-providers = ["/usr/local/bin/creds"]

[source.crates-io]
replace-with = "vendored"

[source.vendored]
directory = "vendor"

[build]
rustc-wrapper = "/usr/local/bin/sccache"

[target.x86_64-apple-darwin]
runner = "/usr/local/bin/run"

[alias]
b = "build"
"#;
    let seeded = cargo_config_text(person);
    let parsed: toml::Table = seeded.parse().expect("TOML");
    let expected: toml::Table = r#"
[registries.corp]
index = "sparse+https://crates.corp.example/index/"

[registry]
default = "corp"

[source.crates-io]
replace-with = "vendored"
"#
    .parse()
    .expect("TOML");
    assert_eq!(parsed, expected);
    for word in ["secret", "creds", "sccache", "runner", "alias"] {
        assert!(!seeded.contains(word), "{word} is in:\n{seeded}");
    }
    // Nothing purlis can read is nothing.
    assert_eq!(
        cargo_config_text("not toml [")
            .parse::<toml::Table>()
            .expect("TOML"),
        toml::Table::new()
    );
}

fn cargo_config_text(person: &str) -> String {
    caches::cargo_config(person, None)
}

/// A person's cargo home at `<base>/cargo` whose config is `config`, its relative paths
/// resolved as cargo resolves them: against the folder above the one the config is in (#1364).
fn cargo_config_in(base: &std::path::Path, config: &str) -> toml::Table {
    let home = base.join("cargo");
    std::fs::create_dir_all(&home).expect("a cargo home");
    caches::cargo_config(config, Some(base))
        .parse()
        .expect("TOML")
}

fn source_of<'a>(seeded: &'a toml::Table, name: &str) -> Option<&'a toml::Value> {
    seeded.get("source").and_then(|source| source.get(name))
}

#[test]
fn a_relative_source_path_is_resolved_where_cargo_resolves_it() {
    let base = tempfile::tempdir().expect("a folder");
    std::fs::create_dir_all(base.path().join("vendor")).expect("vendor");
    std::fs::create_dir_all(base.path().join("regs/local")).expect("a local registry");
    let seeded = cargo_config_in(
        base.path(),
        "[source.crates-io]\nreplace-with = \"vendored\"\n\
         [source.vendored]\ndirectory = \"vendor\"\n\
         [source.mine]\nlocal-registry = \"./regs/local\"\n",
    );
    let canonical = |rel: &str| {
        base.path()
            .join(rel)
            .canonicalize()
            .expect("there")
            .display()
            .to_string()
    };
    assert_eq!(
        source_of(&seeded, "vendored")
            .and_then(|entry| entry.get("directory"))
            .and_then(toml::Value::as_str),
        Some(canonical("vendor").as_str())
    );
    assert_eq!(
        source_of(&seeded, "mine")
            .and_then(|entry| entry.get("local-registry"))
            .and_then(toml::Value::as_str),
        Some(canonical("regs/local").as_str())
    );
    // The replacement that names it is untouched.
    assert_eq!(
        source_of(&seeded, "crates-io")
            .and_then(|entry| entry.get("replace-with"))
            .and_then(toml::Value::as_str),
        Some("vendored")
    );
}

#[test]
fn a_relative_source_path_that_climbs_out_or_follows_a_link_out_is_dropped() {
    let outer = tempfile::tempdir().expect("a folder");
    let base = outer.path().join("base");
    std::fs::create_dir_all(base.join("inside")).expect("inside");
    std::fs::create_dir_all(outer.path().join("outside")).expect("outside");
    #[cfg(unix)]
    std::os::unix::fs::symlink(outer.path().join("outside"), base.join("link")).expect("a link");
    let seeded = cargo_config_in(
        &base,
        "[source.crates-io]\nreplace-with = \"up\"\n\
         [source.up]\ndirectory = \"../outside\"\n\
         [source.round]\ndirectory = \"inside/../inside\"\n\
         [source.linked]\ndirectory = \"link\"\n\
         [source.through]\nlocal-registry = \"link/.\"\n\
         [source.gone]\ndirectory = \"not-there\"\n\
         [source.empty]\ndirectory = \"\"\n",
    );
    for name in ["up", "round", "linked", "through", "gone", "empty"] {
        assert_eq!(source_of(&seeded, name), None, "{name} was kept: {seeded}");
    }
    // A replacement naming a dropped entry stays, so cargo says the source is missing rather
    // than quietly fetching from elsewhere.
    assert_eq!(
        source_of(&seeded, "crates-io")
            .and_then(|entry| entry.get("replace-with"))
            .and_then(toml::Value::as_str),
        Some("up")
    );
}

#[test]
fn a_relative_source_path_with_no_folder_to_resolve_against_is_dropped() {
    let seeded: toml::Table = caches::cargo_config(
        "[source.vendored]\ndirectory = \"vendor\"\n[source.abs]\ndirectory = \"/opt/vendor\"\n",
        None,
    )
    .parse()
    .expect("TOML");
    assert_eq!(source_of(&seeded, "vendored"), None);
    // An absolute path is copied as written, as before: the sandbox decides what a chat reads.
    assert_eq!(
        source_of(&seeded, "abs")
            .and_then(|entry| entry.get("directory"))
            .and_then(toml::Value::as_str),
        Some("/opt/vendor")
    );
}

/// #1364: of cargo's `[http]` and `[net]`, the project's cargo home keeps the certificate file
/// (data, not a program), the revocation check, fetching git with the git program, and
/// offline. Never the person's proxy: a sandboxed chat reaches the network through purlis's
/// own, which cargo finds in `HTTPS_PROXY`, and the file says the proxy was left out.
#[test]
fn a_projects_cargo_home_keeps_the_network_settings_that_route_nothing() {
    let seeded = cargo_config_text(
        "[http]\nproxy = \"http://proxy.corp.example:8080\"\ncainfo = \"/etc/corp/ca.pem\"\n\
         check-revoke = false\nssl-version = \"tlsv1.3\"\ndebug = true\n\
         [net]\ngit-fetch-with-cli = true\noffline = false\nretry = 5\n",
    );
    let parsed: toml::Table = seeded.parse().expect("TOML");
    let expected: toml::Table = "[http]\ncainfo = \"/etc/corp/ca.pem\"\ncheck-revoke = false\n\
         [net]\ngit-fetch-with-cli = true\noffline = false\n"
        .parse()
        .expect("TOML");
    assert_eq!(parsed, expected);
    assert!(!seeded.contains("corp.example"), "{seeded}");
    assert!(seeded.contains("# Left out: your [http] proxy"), "{seeded}");
    // A key of the wrong type is left out, and nothing to keep is no table.
    let typed: toml::Table = cargo_config_text("[http]\ncheck-revoke = \"no\"\ncainfo = 3\n")
        .parse()
        .expect("TOML");
    assert_eq!(typed, toml::Table::new());
    assert!(!cargo_config_text("").contains("Left out"));
}

/// A relative `cainfo` is resolved where cargo resolves it, as a `[source]` folder is, and
/// kept only when it is a file inside that folder.
#[test]
fn a_relative_cainfo_is_resolved_where_cargo_resolves_it_or_dropped() {
    let outer = tempfile::tempdir().expect("a folder");
    let base = outer.path().join("base");
    std::fs::create_dir_all(base.join("certs")).expect("certs");
    std::fs::write(base.join("certs/ca.pem"), "a certificate").expect("a certificate");
    std::fs::write(outer.path().join("outside.pem"), "outside").expect("outside");
    let cainfo = |written: &str| {
        cargo_config_in(&base, &format!("[http]\ncainfo = \"{written}\"\n"))
            .get("http")
            .and_then(|http| http.get("cainfo"))
            .and_then(toml::Value::as_str)
            .map(str::to_owned)
    };
    assert_eq!(
        cainfo("certs/ca.pem"),
        Some(
            base.join("certs/ca.pem")
                .canonicalize()
                .expect("there")
                .display()
                .to_string()
        )
    );
    for dropped in ["../outside.pem", "certs", "certs/none.pem", ""] {
        assert_eq!(cainfo(dropped), None, "{dropped} was kept");
    }
}

/// The operator's ruling R1 (2026-10-13, amending ADR 0093): certificate checks are on for
/// every sandboxed chat unless the project's file says `false`.
#[test]
fn certificate_checks_are_on_unless_the_project_turns_them_off() {
    assert!(Policy::defaults().certificate_checks);
    assert_eq!(
        said("[sandbox]\nmode = \"on\"\n")
            .policy
            .map(|policy| policy.certificate_checks),
        Some(true),
        "an absent key reads as on"
    );
    let on = said("[sandbox]\nmode = \"on\"\ncertificate-checks = true\n");
    assert_eq!(
        on.policy.map(|policy| policy.certificate_checks),
        Some(true)
    );
    assert!(on.refused.is_empty(), "{:?}", on.refused);
    let off = said("[sandbox]\nmode = \"on\"\ncertificate-checks = false\n");
    assert_eq!(
        off.policy.map(|policy| policy.certificate_checks),
        Some(false)
    );
    assert!(off.refused.is_empty(), "{:?}", off.refused);
    // What cannot be read is refused with a sentence and read as off: a committed file only
    // ever narrows, so a value purlis cannot tell is the narrow one.
    let typo = said("[sandbox]\nmode = \"on\"\ncertificate-checks = \"yes\"\n");
    assert_eq!(
        typo.policy.map(|policy| policy.certificate_checks),
        Some(false)
    );
    assert_eq!(typo.refused, [Refusal::CertificateChecksNotABool]);
    assert_eq!(
        typo.refused[0].to_string(),
        "sandbox.certificate-checks in charter.toml is not true or false; certificate checks \
         are off until it is"
    );
}

/// A project keeps its wrapped chats to their own terminal only where its file says
/// `own-terminal-only = true`; what cannot be read is read as on, the narrow value.
#[test]
fn own_terminal_only_is_off_unless_the_project_turns_it_on() {
    assert!(!Policy::defaults().own_terminal_only);
    assert_eq!(
        said("[sandbox]\nmode = \"on\"\n")
            .policy
            .map(|policy| policy.own_terminal_only),
        Some(false),
        "an absent key reads as off"
    );
    let on = said("[sandbox]\nmode = \"on\"\nown-terminal-only = true\n");
    assert_eq!(on.policy.map(|policy| policy.own_terminal_only), Some(true));
    assert!(on.refused.is_empty(), "{:?}", on.refused);
    let off = said("[sandbox]\nmode = \"on\"\nown-terminal-only = false\n");
    assert_eq!(
        off.policy.map(|policy| policy.own_terminal_only),
        Some(false)
    );
    assert!(off.refused.is_empty(), "{:?}", off.refused);
    let typo = said("[sandbox]\nmode = \"on\"\nown-terminal-only = \"yes\"\n");
    assert_eq!(
        typo.policy.map(|policy| policy.own_terminal_only),
        Some(true)
    );
    assert_eq!(typo.refused, [Refusal::OwnTerminalOnlyNotABool]);
    assert_eq!(
        typo.refused[0].to_string(),
        "sandbox.own-terminal-only in charter.toml is not true or false; chats keep to their own \
         terminal until it is"
    );
    assert_eq!(typo.refused[0].key(), ["sandbox", "own-terminal-only"]);
}

/// A wrapped chat (Codex, opencode) on macOS keeps to its own terminal alone where its project
/// says so: the profile it starts in denies every terminal of this Mac, after every rule that
/// allows one, and gives back only the one it runs in. Without the key, nothing of it is there.
#[test]
fn a_wrapped_chat_keeps_to_its_own_terminal_alone_where_the_project_says_so() {
    let machine = mac_with(&[]);
    let others = "(deny file-read-data file-write* file-ioctl (regex #\"^/dev/ttys[0-9]+$\"))";
    let own =
        "(allow file-read-data file-write* file-ioctl (literal \"/dev/purlis-own-terminal\"))";
    for on in [false, true] {
        let policy = Policy {
            own_terminal_only: on,
            ..Policy::defaults()
        };
        for harness in [Harness::Opencode, Harness::Codex] {
            let profile = wrap_profile(&compiled_for(
                harness,
                &policy,
                StdPath::new(PROJECT),
                &machine,
            ));
            let lines: Vec<&str> = profile.lines().collect();
            let denied = lines.iter().rposition(|line| *line == others);
            let given = lines.iter().rposition(|line| *line == own);
            if !(on && cfg!(target_os = "macos")) {
                assert_eq!(denied, None, "{harness:?}, on: {on}:\n{profile}");
                continue;
            }
            let (Some(denied), Some(given)) = (denied, given) else {
                panic!("{harness:?}: no rule keeps it to its own terminal:\n{profile}");
            };
            assert_eq!(
                given,
                denied + 1,
                "{harness:?}: its own terminal given back next"
            );
            // No rule after them gives a terminal back.
            assert!(
                lines[given + 1..]
                    .iter()
                    .all(|line| !line.contains("/dev/ttys") && !line.contains("pseudo-tty")),
                "{harness:?}:\n{profile}"
            );
        }
    }
}

/// R1, per harness: a default project's chat has the certificate check's one service in the
/// sandbox it starts in (Claude Code's own switch; the one `mach-lookup` rule in the profile
/// purlis wraps Codex and opencode in), `false` leaves it out, and so does an administrator's
/// `socket-grants` lock, whatever the project's file says.
#[test]
fn every_harness_starts_with_the_certificate_check_unless_the_project_or_policy_says_no() {
    let machine = mac_with(&[]);
    let locked = policy::Locks::parse(
        r#"{"owner": "IT", "sandbox": {"socket-grants": false}}"#,
        StdPath::new("/etc/purlis/policy.json"),
    );
    for (policy, locks, on) in [
        // A default project, and one on every preset.
        (Policy::defaults(), policy::Locks::none(), true),
        (policy_of(&Preset::ALL, true), policy::Locks::none(), true),
        (policy_of(&[], true), policy::Locks::none(), true),
        // The project's own `certificate-checks = false`.
        (policy_of(&Preset::ALL, false), policy::Locks::none(), false),
        // An administrator's lock, over a project that leaves it on.
        (Policy::defaults(), locked.clone(), false),
        (policy_of(&Preset::ALL, true), locked, false),
    ] {
        policy::set_for_this_test(locks.clone());
        let applied = compiled_for(
            Harness::ClaudeCode,
            &policy,
            StdPath::new(PROJECT),
            &machine,
        );
        // Never left out: a user's `true` would merge in.
        assert_eq!(
            claude_sandbox(&applied)["enableWeakerNetworkIsolation"],
            serde_json::json!(on),
            "{policy:?} under {locks:?}"
        );
        for harness in [Harness::Opencode, Harness::Codex] {
            let profile = wrap_profile(&compiled_for(
                harness,
                &policy,
                StdPath::new(PROJECT),
                &machine,
            ));
            assert_eq!(
                profile.contains("(allow mach-lookup (global-name \"com.apple.trustd.agent\"))\n"),
                on,
                "{harness:?}, {policy:?} under {locks:?}:\n{profile}"
            );
            for service in ["SecurityServer", "securityd", "com.apple.security"] {
                assert!(!profile.contains(service), "{service}:\n{profile}");
            }
        }
        policy::set_for_this_test(policy::Locks::none());
    }
}

#[test]
fn the_ground_refusal_names_the_repo_and_the_workspace_its_config_sits_in() {
    // #1356: a word in a clone's config, then in a workspace's own, then in the project's.
    for (dir, place) in [
        (
            "workspaces/w/repo",
            Some("(in the repo workspaces/w/repo of workspace w)"),
        ),
        ("workspaces/w", Some("(in workspace w)")),
        ("ws/repo", Some("(in the repo ws/repo)")),
        ("", None),
    ] {
        let plane = plane_with_hook(dir, "make -C ./tools/");
        let root = plane.path().canonicalize().expect("the plane");
        let at = root.join(dir);
        if dir.ends_with("repo") {
            std::fs::create_dir_all(at.join(".git")).expect("a clone");
        }
        let tools = at.join("tools");
        std::fs::create_dir_all(&tools).expect("tools");
        let applied =
            compiled_anyway(Harness::ClaudeCode, &root, &machine(Os::MacOs)).expect("compiles");
        let words = Words {
            program: "claude".to_owned(),
            command: Vec::new(),
            armed: Vec::new(),
            charters: Vec::new(),
        };
        let refused = applied
            .line(
                words,
                &At {
                    cwd: Some(&tools),
                    ..At::default()
                },
            )
            .expect_err("refused");
        let file = at.join(".claude/settings.json");
        match place {
            Some(place) => assert!(
                refused.contains(&format!("in {} {place} reads", file.display())),
                "{dir}: {refused}"
            ),
            None => assert!(
                refused.contains(&format!("in {} reads", file.display())),
                "{dir}: {refused}"
            ),
        }
    }
}

#[cfg(unix)]
#[test]
fn a_missing_folder_that_differs_from_the_ground_only_in_case_covers_it_where_case_folds() {
    // #1356: on a volume that folds case, `NEW` and `new` are one folder before either exists.
    let base = tempfile::tempdir().expect("a base");
    let base = base.path().canonicalize().expect("the base");
    std::fs::create_dir_all(base.join("plane")).expect("the plane");
    let folds = std::fs::metadata(base.join("PLANE")).is_ok();
    let ground = [base.join("plane/new/repo")];
    for written in ["plane/NEW", "PLANE/new/repo", "Plane/New/Repo/x/.."] {
        let denied = [later_code(
            base.join(written).to_str().expect("a path"),
            "/f",
            written,
        )];
        assert_eq!(covering(&denied, &ground).is_some(), folds, "{written}");
    }
    // Beside the ground in any case is still beside it.
    let denied = [later_code(
        base.join("PLANE/newer").to_str().expect("a path"),
        "/f",
        "../newer",
    )];
    assert_eq!(covering(&denied, &ground), None);
}

#[cfg(unix)]
#[test]
fn a_missing_folder_the_disk_takes_for_the_grounds_own_name_covers_it_where_case_folds() {
    // A name a case-folding volume treats as the same as the ground's is the same folder there,
    // spelled however it is spelled.
    let base = tempfile::tempdir().expect("a base");
    let base = base.path().canonicalize().expect("the base");
    std::fs::create_dir_all(base.join("plane")).expect("the plane");
    let folds = std::fs::metadata(base.join("PLANE")).is_ok();
    let ground = [base.join("plane/session/repo")];
    let alike: Vec<String> = ["session", "SESSION"]
        .iter()
        .flat_map(|name| crate::casefold::spelled_alike(name))
        .collect();
    assert!(!alike.is_empty(), "no other spelling to try");
    for written in alike {
        let written = format!("plane/{written}");
        let denied = [later_code(
            base.join(&written).to_str().expect("a path"),
            "/f",
            "./x",
        )];
        assert_eq!(
            covering(&denied, &ground).is_some(),
            folds,
            "{}",
            written.escape_default()
        );
    }
    // A name the disk keeps apart from the ground's is another folder, and covers nothing.
    let apart: Vec<String> = ["session", "SESSION"]
        .iter()
        .flat_map(|name| crate::casefold::spelled_apart(name))
        .collect();
    assert!(!apart.is_empty(), "no spelling kept apart to try");
    for written in apart {
        let written = format!("plane/{written}");
        let denied = [later_code(
            base.join(&written).to_str().expect("a path"),
            "/f",
            "./x",
        )];
        assert_eq!(
            covering(&denied, &ground),
            None,
            "{}",
            written.escape_default()
        );
    }
}

#[cfg(unix)]
#[test]
fn a_denial_written_in_another_normal_form_covers_the_ground_whether_or_not_case_folds() {
    // APFS takes a name written whole and written as a letter and its accent for one name on a
    // volume that keeps case too. Folders with no letter to swap, so whether the volume folds
    // case cannot be read, and only the normal form is left to tell the two apart.
    let whole = "/0042\u{e9}1/7";
    let apart = "/0042e\u{301}1/7";
    for (denial, ground) in [(whole, apart), (apart, whole)] {
        let denied = [later_code(denial, "/f", "x")];
        assert!(
            covering(&denied, &[std::path::PathBuf::from(ground).join("ws")]).is_some(),
            "{} over {}",
            denial.escape_default(),
            ground.escape_default()
        );
    }
}

#[cfg(target_os = "macos")]
#[test]
fn a_denial_in_the_data_volume_spelling_is_held_to_the_ground_and_both_ways() {
    // #1356: macOS reaches a firmlinked folder (`/Users`, `/private`, …) by two names, and
    // resolving either leaves its spelling as it is.
    let base = tempfile::tempdir().expect("a base");
    let base = base.path().canonicalize().expect("the base");
    std::fs::create_dir_all(base.join("plane/ws")).expect("the plane");
    let data = std::path::Path::new("/System/Volumes/Data")
        .join(base.strip_prefix("/").expect("absolute"));
    assert!(data.join("plane").is_dir(), "{}", data.display());
    let plain = base.join("plane");
    let spelled = data.join("plane");
    for (denial, ground) in [(&spelled, &plain), (&plain, &spelled)] {
        let denied = [later_code(denial.to_str().expect("a path"), "/f", "x")];
        assert!(
            covering(&denied, &[ground.join("ws")]).is_some(),
            "{} over {}",
            denial.display(),
            ground.display()
        );
    }
}

#[cfg(target_os = "macos")]
#[test]
fn a_denied_path_is_denied_under_its_data_volume_spelling_too() {
    // #1356: as a path through a link is denied by both names (FD-27).
    for (written, twin) in [
        (
            "/Users/op/tools/x.sh",
            "/System/Volumes/Data/Users/op/tools/x.sh",
        ),
        ("/System/Volumes/Data/Users/op/y.sh", "/Users/op/y.sh"),
    ] {
        let denied = Denied {
            paths: vec![later_code(written, "/f", "x")],
            ..Denied::default()
        };
        let settings = claude::settings(&compiled(denied, Os::MacOs)).expect("compiles");
        for name in [written, twin] {
            assert!(deny_write(&settings).iter().any(|it| it == name), "{name}");
            assert!(
                settings.deny.contains(&format!("Edit(/{name})")),
                "{name}: {:?}",
                settings.deny
            );
        }
    }
}

#[cfg(unix)]
#[test]
fn no_directory_a_chat_searches_is_one_its_sandbox_lets_it_write() {
    // A directory on a chat's PATH that a chat can write is a program the next chat, the app's
    // own forge calls and the operator's terminal run without a sandbox. What a chat may write
    // is read from the compiled sandbox itself, for every harness with a compiler and every
    // preset on, so a grant added later is checked here without anyone listing it.
    const FINDER: &str = "/usr/bin:/bin:/usr/sbin:/sbin";
    let home = StdPathBuf::from("/Users/op");
    for (machine, grants) in [
        (mac_with(&[]), true),
        (mac_with(&[("PATH", FINDER)]), true),
        (
            mac_with(&[
                ("CARGO_HOME", "/Users/op/tools/cargo"),
                ("GOBIN", "/Users/op/gobin"),
            ]),
            true,
        ),
        // A data home on the chat's PATH, or holding cargo's home: no cache home there.
        (
            mac_with(&[(crate::datahome::HOME_VAR, "/Users/op/.local/bin")]),
            false,
        ),
        // A data home that is the home itself still keeps the caches in a folder of their own.
        (mac_with(&[(crate::datahome::HOME_VAR, "/Users/op")]), true),
        (
            mac_with(&[(crate::datahome::HOME_VAR, "/Users/op/.cargo")]),
            false,
        ),
        (
            mac_with(&[(crate::datahome::HOME_VAR, "/Users/op/project/.data")]),
            false,
        ),
    ] {
        let path = machine.env.get("PATH").expect("a PATH");
        let mut searched: Vec<StdPathBuf> = std::env::split_paths(
            &crate::programs::chat_path_from(Some(std::ffi::OsStr::new(&path)), Some(&home), None)
                .expect("a chat's PATH"),
        )
        .collect();
        searched.extend(crate::programs::search_dirs_from(
            Some(std::ffi::OsStr::new(&path)),
            Some(&home),
        ));
        // And where a later program is run from whether or not this PATH names it: cargo's
        // home and its `bin` (its config names programs cargo runs), Go's `bin`, pnpm's home.
        searched.extend(caches::never_covered(&machine));
        searched.extend(
            [
                "/Users/op/.cargo",
                "/Users/op/.cargo/bin",
                "/Users/op/.cargo/config.toml",
                "/Users/op/.cargo/credentials.toml",
                "/Users/op/go/bin",
                "/Users/op/Library/pnpm",
            ]
            .map(StdPathBuf::from),
        );
        for harness in [Harness::ClaudeCode, Harness::Opencode, Harness::Codex] {
            let applied = under_presets(harness, &Preset::ALL, &machine);
            let caches = applied.caches.as_ref().map(|caches| caches.writable());
            assert_eq!(caches.is_some(), grants, "{harness:?}: {caches:?}");
            let mut writable = applied.writable();
            writable.extend(program::temp_roots(&[]));
            writable.push(StdPathBuf::from(PROJECT));
            for dir in &searched {
                for grant in &writable {
                    assert!(
                        !dir.starts_with(grant),
                        "{harness:?}: {} is searched, and a chat may write {}",
                        dir.display(),
                        grant.display()
                    );
                }
            }
        }
    }
}

/// What macOS tools read in place of `TMPDIR` (#1120, measured on macOS 26.2), each pointed into
/// the wrapped chat's own temp directory: `TMP` and `TEMP`; `xcrun`'s cache, which it otherwise
/// writes in the system's per-user temp folder; and clang's module cache, which clang and Swift
/// otherwise write in the per-user cache folder and fail without.
#[test]
fn a_wrapped_chat_points_what_tools_read_in_place_of_tmpdir_at_its_own_temp_directory() {
    let env: std::collections::BTreeMap<String, String> =
        seatbelt::env("http://127.0.0.1:1", Path::new("/c/.purlis-tmp/x"))
            .into_iter()
            .collect();
    for (key, value) in [
        ("TMPDIR", "/c/.purlis-tmp/x"),
        ("TMP", "/c/.purlis-tmp/x"),
        ("TEMP", "/c/.purlis-tmp/x"),
        ("xcrun_db", "/c/.purlis-tmp/x/xcrun_db"),
        (
            "CLANG_MODULE_CACHE_PATH",
            "/c/.purlis-tmp/x/clang-module-cache",
        ),
    ] {
        assert_eq!(env.get(key).map(String::as_str), Some(value), "{key}");
    }
}

#[test]
fn a_config_that_names_the_project_is_named_with_its_repo_and_workspace() {
    // #1356, before any chat's folder: the refusal at the start says where the config sits.
    let plane = tempfile::tempdir().expect("a plane");
    let root = plane.path().canonicalize().expect("the plane");
    std::fs::create_dir_all(root.join("workspaces/w/repo/.git")).expect("a clone");
    std::fs::create_dir_all(root.join("workspaces/v/.claude")).expect("a workspace");
    let compile = compiler(Harness::ClaudeCode).expect("a compiler");
    for (file, place) in [
        (
            "workspaces/w/repo/.claude/settings.json",
            " (in the repo workspaces/w/repo of workspace w) ",
        ),
        ("workspaces/v/.claude/settings.json", " (in workspace v) "),
        (".claude/settings.json", " "),
    ] {
        let file = root.join(file);
        let denied = Denied {
            paths: vec![later_code(
                root.to_str().expect("a path"),
                file.to_str().expect("a path"),
                "../..",
            )],
            ..Denied::default()
        };
        let refused = compile_checked(
            compile,
            &compiled(denied, Os::MacOs),
            &root,
            &machine(Os::MacOs),
        )
        .map(|_| ())
        .expect_err("refused")
        .to_string();
        assert!(
            refused.contains(&format!("in {}{place}reads as a script", file.display())),
            "{refused}"
        );
    }
}

#[cfg(target_os = "macos")]
#[test]
fn charters_own_wrap_denies_a_path_and_pins_its_folders_under_both_firmlink_names() {
    // #1356 review F1: the kernel may name a firmlinked folder either way, so a deny rule and
    // the pin on each folder between the chat's and the denied path carry both.
    let cwd = std::path::Path::new("/Users/op-1356/plane");
    let tmp = std::path::Path::new("/Users/op-1356/tmp");
    for written in [
        "/Users/op-1356/plane/tools/hook.sh",
        "/System/Volumes/Data/Users/op-1356/plane/tools/hook.sh",
    ] {
        let denied = [later_code(written, "/f", "./tools/hook.sh")];
        let profile =
            seatbelt::profile(&denied, &seatbelt::Own::default(), cwd, tmp, &[4040], None)
                .expect("a profile");
        let rules: Vec<&str> = profile
            .lines()
            .filter(|line| {
                line.starts_with("(deny file-write* file-link (subpath")
                    || line.starts_with("(deny file-write* (literal")
            })
            .collect();
        assert_eq!(
            rules,
            [
                "(deny file-write* file-link (subpath \"/Users/op-1356/plane/tools/hook.sh\"))",
                "(deny file-write* file-link (subpath \"/System/Volumes/Data/Users/op-1356/plane/tools/hook.sh\"))",
                "(deny file-write* (literal \"/Users/op-1356/plane\"))",
                "(deny file-write* (literal \"/System/Volumes/Data/Users/op-1356/plane\"))",
                "(deny file-write* (literal \"/Users/op-1356/tmp\"))",
                "(deny file-write* (literal \"/System/Volumes/Data/Users/op-1356/tmp\"))",
                "(deny file-write* (literal \"/Users/op-1356/plane/tools\"))",
                "(deny file-write* (literal \"/System/Volumes/Data/Users/op-1356/plane/tools\"))",
            ],
            "{written}:\n{profile}"
        );
    }
}

#[test]
fn a_denied_path_inside_a_granted_folder_is_pinned_up_to_that_folder() {
    // With `~/.local` granted, `~/.local/share` moved away would take a denied
    // `~/.local/share/opencode` with it, written under its new name and moved back.
    let cwd = std::path::Path::new("/Users/op-grant/plane");
    let tmp = std::path::Path::new("/Users/op-grant/tmp");
    let mut own = seatbelt::Own::default();
    seatbelt::granted(
        &mut own,
        &[std::path::PathBuf::from("/Users/op-grant/.local")],
    )
    .expect("granted");
    let denied = [one(
        Class::Vaults,
        "/Users/op-grant/.local/share/opencode",
        Access::ReadWrite,
    )];
    let profile = seatbelt::profile(&denied, &own, cwd, tmp, &[4040], None).expect("a profile");
    for folder in ["/Users/op-grant/.local/share", "/Users/op-grant/.local"] {
        let rule = format!("(deny file-write* (literal \"{folder}\"))");
        assert!(profile.contains(&rule), "{rule} missing:\n{profile}");
    }
}

#[test]
fn the_firmlinks_are_the_system_s_list_and_the_known_one_together() {
    // #1356 review F2: an unreadable list falls back to the one compiled in, never to none.
    let known = firmlinks_from(None);
    for link in [
        "/Users",
        "/private",
        "/usr/local",
        "/Volumes",
        "/Applications",
    ] {
        assert!(known.contains(&std::path::PathBuf::from(link)), "{link}");
    }
    assert_eq!(known.len(), 18);
    assert_eq!(firmlinks_from(Some("")), known);
    let read = firmlinks_from(Some("/Extra\tExtra\n/Users\tUsers\n/\t\n"));
    assert!(read.contains(&std::path::PathBuf::from("/Extra")));
    assert_eq!(read.len(), 19);
}

/// A chat's environment as the app sets it: sandboxed or not, on `harness`.
fn chat_env(sandboxed: bool, harness: Option<&str>) -> impl Fn(&str) -> Option<String> {
    let harness = harness.map(str::to_owned);
    move |name: &str| match name {
        crate::hookwire::SANDBOXED_ENV if sandboxed => Some("1".to_owned()),
        crate::hookwire::HARNESS_ENV => harness.clone(),
        _ => None,
    }
}

#[test]
fn a_command_a_sandboxed_chat_runs_is_held_to_its_sandbox_on_every_harness() {
    for harness in [Some("claude-code"), Some("codex"), Some("opencode"), None] {
        assert!(
            writes_are_sandboxed_in(&chat_env(true, harness), Started::ByTheChat),
            "{harness:?}"
        );
        assert!(
            !writes_are_sandboxed_in(&chat_env(false, harness), Started::ByTheChat),
            "{harness:?}"
        );
    }
}

#[test]
fn a_hook_is_held_to_the_chat_s_sandbox_only_where_the_harness_s_sandbox_holds_its_hooks() {
    // #1421: Claude Code's sandbox confines its Bash tool, and its hooks run outside it, so a
    // refusal one meets there is not the sandbox's. Codex and opencode run whole inside the wrap.
    // The variable holds the profile's registry name, as a chat's start writes it.
    let hook = |harness| writes_are_sandboxed_in(&chat_env(true, harness), Started::ByTheHarness);
    assert!(!hook(Some("claude-code")));
    assert!(hook(Some("codex")));
    assert!(hook(Some("opencode")));
    // A harness this binary does not know, or none named: never blamed on a sandbox.
    assert!(!hook(Some("aider")));
    assert!(
        !hook(Some("claude")),
        "a kind word is not what the variable holds"
    );
    assert!(!hook(None));
    assert!(!writes_are_sandboxed_in(
        &chat_env(false, Some("codex")),
        Started::ByTheHarness
    ));
}

#[test]
fn every_harness_says_whether_its_sandbox_holds_what_it_starts() {
    for harness in crate::harness::Harness::ALL {
        let holds = harness.adapter().sandbox_holds_what_it_starts();
        // A wrap charter applies is around the whole harness; Claude Code's own is not.
        let wrapped = !matches!(harness, crate::harness::Harness::ClaudeCode);
        assert_eq!(holds, wrapped, "{harness:?}");
    }
}

#[cfg(target_os = "macos")]
#[test]
fn the_reporting_socket_s_folder_is_denied_under_every_name_it_has() {
    // #1418: as written, as the kernel resolves it, and on the data volume's other side.
    let (_plane, denied) = denied_with(None, Os::MacOs);
    let settings = claude::settings(&compiled(denied, Os::MacOs)).expect("compiles");
    let socket = std::path::Path::new("/tmp/purlis-1418-absent/app/hooks.sock");
    let mut reporting = settings.reporting_on(Some(socket));
    let names = [
        "/tmp/purlis-1418-absent/app",
        "/private/tmp/purlis-1418-absent/app",
        "/System/Volumes/Data/private/tmp/purlis-1418-absent/app",
    ];
    assert_eq!(
        deny_write(&reporting).split_off(deny_write(&settings).len()),
        names
    );
    let edits: Vec<String> = names.iter().map(|name| format!("Edit(/{name})")).collect();
    assert_eq!(reporting.deny.split_off(settings.deny.len()), edits);
    // The one socket a chat may reach is still the one the kernel names.
    assert_eq!(
        reporting.sandbox["network"]["allowUnixSockets"],
        serde_json::json!(["/private/tmp/purlis-1418-absent/app/hooks.sock"])
    );
}

#[cfg(unix)]
#[test]
fn a_case_swapped_link_beside_a_folder_does_not_make_its_volume_fold_case() {
    // #1418: the probe asks the folder itself, never what a link of the swapped name reaches.
    let base = tempfile::tempdir().expect("a base");
    let base = base.path().canonicalize().expect("the base");
    std::fs::create_dir_all(base.join("plane")).expect("the plane");
    if std::os::unix::fs::symlink(base.join("plane"), base.join("PLANE")).is_err() {
        // A volume that folds case already has `PLANE`: nothing to tell apart here.
        return;
    }
    let ground = [base.join("plane/new/repo")];
    let denied = [later_code(
        base.join("plane/NEW").to_str().expect("a path"),
        "/f",
        "NEW",
    )];
    assert_eq!(covering(&denied, &ground), None);
}

#[test]
fn a_profile_too_large_to_hand_seatbelt_is_refused_by_name() {
    // #1418: the profile goes in argv, which holds 1 MiB with the environment. One config at
    // its cap fits; a profile past `MOST_PROFILE` is refused with a reason, never an E2BIG.
    let cwd = std::path::Path::new("/opt/purlis-1418/plane");
    let tmp = std::path::Path::new("/opt/purlis-1418/tmp");
    let denied = |count: usize| -> Vec<Denial> {
        (0..count)
            .map(|at| {
                later_code(
                    &format!("/opt/purlis-1418/elsewhere/a-folder-name/{at:06}/hook.sh"),
                    "/f",
                    "x",
                )
            })
            .collect()
    };
    let one = seatbelt::profile(
        &denied(planted::MOST_NAMED),
        &seatbelt::Own::default(),
        cwd,
        tmp,
        &[4040],
        None,
    )
    .expect("one config at its cap");
    assert!(one.len() <= seatbelt::MOST_PROFILE, "{}", one.len());
    assert_eq!(
        seatbelt::profile(
            &denied(16 * planted::MOST_NAMED),
            &seatbelt::Own::default(),
            cwd,
            tmp,
            &[4040],
            None,
        ),
        Err(seatbelt::TOO_LARGE)
    );
    // The way out, after what happened, as every refusal names one.
    assert_eq!(
        seatbelt::not_started(
            "purlis could not start this chat.",
            seatbelt::TOO_LARGE,
            true
        ),
        "purlis could not start this chat. purlis cannot hand the sandbox a profile this long: \
         the project's configs name more paths than one chat's sandbox can hold, so nothing was \
         started. Have the configs name fewer scripts, or start this chat without the sandbox \
         from the new-chat picker."
    );
    assert_eq!(
        seatbelt::not_started("Lead.", seatbelt::CONTROL, true),
        format!("Lead. {}, so nothing was started.", seatbelt::CONTROL)
    );
}

/// #1708: a command run for a chat decides a connection as the chat does, by the layer that
/// lists the host (persona, yours, this chat's), so its record says which; a host the run was
/// only told of by name, with no layer kept, is decided as an Open host, as before.
#[test]
fn a_run_for_a_chat_decides_a_connection_by_the_chats_own_layers() {
    use reach::{By, Decision};
    let confines = Confines {
        hosts: vec![
            "db.example.com:5432".to_owned(),
            "grafana.example.com".to_owned(),
            "named.example.com".to_owned(),
        ],
        reach: reach::Reach::of(vec![
            ("db.example.com:5432".to_owned(), By::You),
            ("grafana.example.com".to_owned(), By::Persona),
        ]),
        ..Confines::default()
    };
    let decides = confines.decides();
    assert_eq!(
        decides.decide("db.example.com", 5432, &[443], &[]),
        Decision::Allowed(By::You)
    );
    assert_eq!(
        decides.decide("grafana.example.com", 443, &[443], &[]),
        Decision::Persona
    );
    assert_eq!(
        decides.decide("named.example.com", 443, &[443], &[]),
        Decision::Open
    );
    assert_eq!(
        decides.decide("other.example.com", 443, &[443], &[]),
        Decision::Ask
    );
    // A host allowed live since the chat started joins at the scope the person chose.
    let mut now = confines.clone();
    now.allow_live("live.example.com", By::Chat);
    assert_eq!(
        now.decides().decide("live.example.com", 443, &[443], &[]),
        Decision::Allowed(By::Chat)
    );
    assert!(now.hosts.contains(&"live.example.com".to_owned()));
}

/// #1708: what a chat's sandbox compiled is what a run for it is held to: the same layers.
#[test]
fn a_chats_confines_keep_the_layers_its_sandbox_was_compiled_with() {
    let root = tempfile::tempdir().expect("a project");
    let policy = Policy {
        hosts: vec![hosts::Host::parse("api.example.com").expect("a host")],
        ..policy_of(&[], false)
    };
    let applied = applied_for(
        Harness::ClaudeCode,
        &policy,
        &Plane::of(None),
        root.path(),
        &machine(Os::MacOs),
    )
    .expect("compiles");
    let confines = applied.confines();
    assert_eq!(
        confines
            .decides()
            .decide("api.example.com", 443, &[443], &[])
            .word(),
        "open"
    );
    assert_eq!(confines.reach.hosts(), confines.hosts);
}

// -------------------------------------------------------------------------------------
// What a Seatbelt profile lets a chat write, read off its text (#1408)
// -------------------------------------------------------------------------------------

/// Whether `profile` lets a chat write `path`, which is written as the kernel names it: the
/// last `file-write*` rule whose path filter matches decides, as Seatbelt's does, and nothing
/// is written where none matches (`(deny default)`). A rule held to a kind of file
/// (`require-all`) is left out, so this answers for an ordinary file.
pub(super) fn writes(profile: &str, path: &std::path::Path) -> bool {
    let path = path.display().to_string();
    // A floor profile starts from everything allowed (#2071).
    let mut verdict = profile.contains("(allow default)");
    for form in forms(profile) {
        let allow = form.starts_with("(allow ");
        if !(allow || form.starts_with("(deny ")) || form.contains("require-all") {
            continue;
        }
        let head = form.split('(').nth(1).unwrap_or_default();
        if !head.split_whitespace().any(|op| op == "file-write*") {
            continue;
        }
        if filters(&form)
            .iter()
            .any(|(kind, value)| matches(kind, value, &path))
        {
            verdict = allow;
        }
    }
    verdict
}

/// Each top-level form of `profile`, whole across its lines.
fn forms(profile: &str) -> Vec<String> {
    let (mut out, mut form, mut depth, mut quoted, mut escaped) =
        (Vec::new(), String::new(), 0_i32, false, false);
    for c in profile.chars() {
        if depth > 0 || c == '(' {
            form.push(c);
        }
        if quoted {
            match (escaped, c) {
                (true, _) => escaped = false,
                (false, '\\') => escaped = true,
                (false, '"') => quoted = false,
                _ => {}
            }
            continue;
        }
        match c {
            '"' => quoted = true,
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    out.push(std::mem::take(&mut form));
                }
            }
            _ => {}
        }
    }
    out
}

/// Each `(subpath "…")`, `(literal "…")` and `(regex "…")` filter in `form`, its string read
/// back.
fn filters(form: &str) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    for kind in ["subpath", "literal", "regex"] {
        for (at, _) in form.match_indices(&format!("({kind} \"")) {
            let mut value = String::new();
            let mut escaped = false;
            for c in form[at + kind.len() + 3..].chars() {
                match (escaped, c) {
                    (true, c) => {
                        value.push(c);
                        escaped = false;
                    }
                    (false, '\\') => escaped = true,
                    (false, '"') => break,
                    (false, c) => value.push(c),
                }
            }
            out.push((kind, value));
        }
    }
    out
}

fn matches(kind: &str, value: &str, path: &str) -> bool {
    match kind {
        "subpath" => path == value || path.starts_with(&format!("{value}/")),
        "literal" => path == value,
        _ => regex::Regex::new(value).is_ok_and(|it| it.is_match(path)),
    }
}

#[test]
fn the_profile_reader_takes_the_last_rule_that_matches() {
    let profile = "(version 1)\n(deny default)\n(allow file-write*\n  (subpath \"/c\")\n  \
                   (literal \"/dev/null\"))\n(deny file-write* (subpath \"/c/held\"))\n\
                   (deny file-write* (regex \"^/c/(.*/)?\\\\.git/config$\"))\n\
                   (deny file-write-create (require-all (vnode-type DIRECTORY) (subpath \"/c\")))\n";
    for (path, want) in [
        ("/c/a.txt", true),
        ("/c", true),
        ("/dev/null", true),
        ("/c/held", false),
        ("/c/held/x", false),
        ("/c/x/.git/config", false),
        ("/c/x/.gitxconfig", true),
        ("/cx", false),
        ("/elsewhere", false),
    ] {
        assert_eq!(writes(profile, std::path::Path::new(path)), want, "{path}");
    }
}

/// Spec #1330's testing rule, for the brokered writes (ADR 0067 §2, #1408): a chat in a clone
/// writing one of the project's own files directly, where the app writes it for the chat, is
/// refused by its sandbox on every harness, the block is told as one on the project's own
/// files, and its Notice names the command that writes the file instead. One row per brokered write: session records, the three memories, todos, the vision
/// and sections of `workspace.md`, persona files, and a new workspace.
#[test]
fn a_chat_in_a_clone_writing_a_brokered_file_directly_is_refused_on_every_harness() {
    let dir = tempfile::tempdir().expect("a plane");
    let root = dir.path().canonicalize().expect("resolved");
    let cwd = root.join("workspaces/alpha/api");
    let tmp = tempfile::tempdir().expect("a temp directory");
    let tmp = tmp.path().canonicalize().expect("resolved");
    std::fs::create_dir_all(&cwd).expect("a clone");
    let shared = crate::contain::SHARED_PERSONA;
    // Each row: what it is, its file, and the command the refusal names instead (`None` where
    // no brokered write makes it yet: a persona's own file).
    let brokered = [
        (
            "a session record",
            "workspaces/alpha/sessions/2026-10-12-x.md".to_owned(),
            Some("`purlis session record`"),
        ),
        (
            "a plane-root session record",
            "sessions/2026-10-12-x.md".to_owned(),
            Some("`purlis session record`"),
        ),
        (
            "workspace memory",
            "workspaces/alpha/memory/a-note.md".to_owned(),
            Some("`purlis workspace remember -w <workspace>"),
        ),
        (
            "workspace memory's index",
            "workspaces/alpha/memory/MEMORY.md".to_owned(),
            Some("`purlis workspace remember -w <workspace>"),
        ),
        (
            "persona memory",
            "personas/steward/memory/a-note.md".to_owned(),
            Some("`purlis persona remember <persona>"),
        ),
        (
            "shared memory",
            format!("personas/{shared}/memory/a-note.md"),
            Some("(shared for shared memory)"),
        ),
        (
            "a todo",
            "workspaces/alpha/todos/a-todo.md".to_owned(),
            Some("`purlis workspace todo"),
        ),
        (
            "the vision and sections",
            "workspaces/alpha/workspace.md".to_owned(),
            Some("`purlis workspace vision"),
        ),
        (
            "a persona file",
            "personas/steward/persona.md".to_owned(),
            None,
        ),
        (
            "a new workspace",
            "workspaces/beta/workspace.md".to_owned(),
            Some("`purlis workspace create <name>"),
        ),
    ];
    let denied = Denied::of(&root, &machine(Os::MacOs));
    let profile = seatbelt::profile(
        &denied.paths,
        &seatbelt::Own::default(),
        &cwd,
        &tmp,
        &[4040],
        None,
    )
    .expect("a profile");
    let settings = claude::settings(&compiled(denied, Os::MacOs)).expect("compiles");
    // Claude Code's sandbox lets a command write the chat's folder and what `allowWrite`
    // names, and nothing else.
    let allowed: Vec<String> = settings.sandbox["filesystem"]
        .get("allowWrite")
        .and_then(serde_json::Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(|it| it.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    let place = crate::sandboxblock::Place {
        root: &root,
        chat: &cwd,
        cwd: &cwd,
        home: None,
    };
    assert!(writes(&profile, &cwd.join("src/main.rs")), "{profile}");
    for (what, file, tool) in brokered {
        let path = root.join(&file);
        assert!(!writes(&profile, &path), "the wrap writes {what}: {file}");
        assert!(!path.starts_with(&cwd), "{what}");
        assert!(
            !allowed.iter().any(|it| path.starts_with(it)),
            "Claude Code's sandbox writes {what}: {allowed:?}"
        );
        assert_eq!(
            crate::sandboxblock::kind_of(&path, &place),
            crate::sandboxblock::Kind::ProjectFiles,
            "{what}"
        );
        // And the refusal names the tool to use instead (ADR 0067 §2's "direct edits are
        // refused, with the way round").
        let way = crate::sandboxblock::way_out(&path, &root);
        match tool {
            Some(tool) => assert!(way.is_some_and(|way| way.contains(tool)), "{what}: {way:?}"),
            None => assert_eq!(way, None, "{what}"),
        }
    }
}

/// #1828: the program a persona's tool runs is searched for as the chat starts outside every
/// folder the chat may write, and the cache homes its sandbox widens to are among them: what
/// [`Applied::writable`] answers holds every folder a brokered run of the chat drops
/// ([`crate::secrets::brokered::chat_writes`]), so a program a chat plants in its cache home is
/// never the one found for a tool.
#[test]
fn the_program_search_at_a_chat_s_start_skips_the_cache_homes_it_writes() {
    let machine = mac_with(&[]);
    for harness in [Harness::ClaudeCode, Harness::Opencode, Harness::Codex] {
        let applied = under_presets(harness, &[Preset::Toolchains], &machine);
        let caches = applied
            .confines()
            .widened
            .caches
            .clone()
            .expect("the toolchains preset widens to the project's caches");
        let writable = applied.writable();
        for folder in caches.trees.iter().chain(caches.bare.iter()) {
            assert!(
                writable.contains(folder),
                "{harness:?}: {} is not skipped: {writable:?}",
                folder.display()
            );
        }
        // So a search path naming a cache home keeps only the folders no chat writes.
        let planted = caches.trees[0].join("bin");
        assert_eq!(
            super::tools::path_outside(
                &format!("{}:/usr/bin", planted.display()),
                StdPath::new(PROJECT),
                &writable
            ),
            "/usr/bin",
            "{harness:?}"
        );
    }
}

/// #873: no chat sandbox writes the event log's files, `<data>/events/<device>`, though the cache
/// homes it may write live in the same data home (`<data>/cache-homes/<key>`).
#[test]
fn no_chat_sandbox_writes_the_event_log_beside_the_cache_homes_it_may_write() {
    let machine = mac_with(&[]);
    let data = Homes::charter_data(&machine).expect("a data home");
    let events = data
        .join(crate::eventlog::EVENTS)
        .join("0123456789abcdef")
        .join("events.jsonl");
    let cache = cache_home(&machine, StdPath::new(PROJECT)).join("npm/x");
    assert!(cache.starts_with(&data), "{}", cache.display());
    for harness in [Harness::ClaudeCode, Harness::Opencode, Harness::Codex] {
        let applied = under_presets(harness, &Preset::ALL, &machine);
        let writable = applied.writable();
        assert!(
            writable.iter().any(|dir| cache.starts_with(dir)),
            "{harness:?}: the cache home is not written: {writable:?}"
        );
        assert!(
            !writable.iter().any(|dir| events.starts_with(dir)),
            "{harness:?}: the event log is written: {writable:?}"
        );
        if harness == Harness::ClaudeCode {
            let allowed: Vec<StdPathBuf> = claude_sandbox(&applied)["filesystem"]["allowWrite"]
                .as_array()
                .expect("a list")
                .iter()
                .filter_map(serde_json::Value::as_str)
                .map(|it| StdPathBuf::from(it.split("/*").next().unwrap_or(it)))
                .collect();
            assert!(
                allowed.iter().any(|dir| cache.starts_with(dir)),
                "{allowed:?}"
            );
            assert!(
                !allowed.iter().any(|dir| events.starts_with(dir)),
                "Claude Code writes the event log: {allowed:?}"
            );
        } else {
            let profile = wrap_profile(&applied);
            assert!(writes(&profile, &cache), "{harness:?}:\n{profile}");
            for file in [events.clone(), events.with_file_name("args.key")] {
                assert!(
                    !writes(&profile, &file),
                    "{harness:?} writes {}:\n{profile}",
                    file.display()
                );
            }
        }
    }
}

/// #2009: no chat sandbox writes the browser engines purlis installed,
/// `<data>/engines/chrome-for-testing/`, which the session host runs outside every sandbox, though
/// the cache homes it may write live in the same data home (ADR 0067 §5 class 2).
#[test]
fn no_chat_sandbox_writes_the_browser_engines_beside_the_cache_homes_it_may_write() {
    let machine = mac_with(&[]);
    let data = Homes::charter_data(&machine).expect("a data home");
    let engine = data
        .join("engines/chrome-for-testing/155.0.8059.79-mac-arm64")
        .join("chrome-mac-arm64/Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
    let update = data.join("engines/chrome-for-testing/update.json");
    let cache = cache_home(&machine, StdPath::new(PROJECT)).join("npm/x");
    for harness in [Harness::ClaudeCode, Harness::Opencode, Harness::Codex] {
        let applied = under_presets(harness, &Preset::ALL, &machine);
        let writable = applied.writable();
        assert!(
            writable.iter().any(|dir| cache.starts_with(dir)),
            "{harness:?}: the cache home is not written: {writable:?}"
        );
        for engine_file in [&engine, &update] {
            assert!(
                !writable.iter().any(|dir| engine_file.starts_with(dir)),
                "{harness:?}: {} is written: {writable:?}",
                engine_file.display()
            );
        }
    }
}

// -------------------------------------------------------------------------------------
// What no chat reads is what the window's own file reads leave out (issue 1916, ruling F1)
// -------------------------------------------------------------------------------------

/// The list the plane root's files are read against is the read half of a chat's denials,
/// with what waits to be told to a chat: one list, so the two cannot drift apart. A path a
/// later change denies a chat's reads is kept from the window's tree by the same line.
#[test]
fn what_the_window_keeps_from_its_file_reads_is_every_path_no_chat_reads() {
    let plane = tempfile::tempdir().expect("a plane");
    let machine = machine(Os::MacOs);
    let denied = Denied::of(plane.path(), &machine);
    let unread: Vec<std::path::PathBuf> = denied
        .paths
        .iter()
        .filter(|it| it.access == Access::ReadWrite)
        .map(|it| it.path.clone())
        .collect();
    assert!(!unread.is_empty());

    let kept = kept_from_reading(plane.path(), &machine).expect("the list is told whole");

    for path in &unread {
        assert!(kept.contains(path), "{path:?} is not kept: {kept:?}");
        assert!(
            kept.contains(&real(path)),
            "{path:?} as the kernel names it"
        );
    }
    // And nothing a chat may read: every kept path is one of those, in one spelling or the
    // other.
    for path in &kept {
        assert!(
            unread.iter().any(|it| it == path || &real(it) == path),
            "{path:?} is kept and a chat reads it"
        );
    }
    // The classes a person would name: a vault, the key, a spool, a dispatch's record, a
    // waiting report, the daemon's folder and the forge's kept answers.
    let said: Vec<String> = kept.iter().map(|it| it.display().to_string()).collect();
    for part in [
        "/vaults",
        "/fingerprint.key",
        "/app/spool",
        "/app/dispatches",
        "/handbacks",
        "/forge-etags",
        "/.config/op",
    ] {
        assert!(said.iter().any(|it| it.ends_with(part)), "{part}: {said:?}");
    }
}

/// The vaults and the key are a chat's to neither read nor write under every spelling of the
/// state folder, there or not, as the other records purlis keeps there are; each path once.
#[test]
fn the_vaults_and_the_key_are_denied_under_every_spelling_of_the_state_folder() {
    let plane = tempfile::tempdir().expect("a plane");
    let denied = Denied::of(plane.path(), &machine(Os::MacOs));
    let unread = paths(&denied, Class::Vaults, Access::ReadWrite);
    for state in crate::names::STATE_DIR.spellings() {
        for kept in ["vaults", crate::secrets::fingerprint::KEY_FILE] {
            let path = plane.path().join(state).join(kept);
            assert_eq!(
                unread.iter().filter(|it| **it == path).count(),
                1,
                "{path:?} in {unread:?}"
            );
        }
    }
}

/// A list that may be short is no list: where the vault registry does not read, or a vault in
/// it does not say where its file is, the window's file reads are told why and given nothing.
#[test]
fn the_windows_list_is_refused_where_a_vaults_storage_cannot_be_told() {
    let machine = machine(Os::MacOs);
    let registry = |text: &str| {
        let plane = tempfile::tempdir().expect("a plane");
        std::fs::write(plane.path().join("vaults.json"), text).expect("a registry");
        let kept = kept_from_reading(plane.path(), &machine).map_err(|untold| untold.why);
        (plane, kept)
    };

    let (plane, kept) = registry("{ not json");
    let file = plane.path().join("vaults.json");
    assert_eq!(
        kept,
        Err(format!(
            "the vault registry {} could not be read",
            file.display()
        ))
    );

    let (plane, kept) =
        registry(r#"{"vaults": {"dev": {"provider": "plain-file", "config": {"file": 7}}}}"#);
    let file = plane.path().join("vaults.json");
    assert_eq!(
        kept,
        Err(format!(
            "the vault 'dev' in the vault registry {} does not say where its file is",
            file.display()
        ))
    );

    // A registry that reads, with a vault that says where its file is, is told whole.
    let (plane, kept) = registry(
        r#"{"vaults": {"dev": {"provider": "plain-file", "config": {"file": "secrets/dev.json"}}}}"#,
    );
    let kept = kept.expect("the list is told whole");
    assert!(
        kept.contains(&plane.path().join("secrets/dev.json")),
        "{kept:?}"
    );
}

#[test]
fn claude_codes_held_names_match_in_either_case() {
    // A disk that compares names case-folded opens `.GIT/HOOKS` as `.git/hooks`: each name
    // Claude Code holds by glob is written with a class of both cases for every letter.
    let settings = claude::settings(&compiled(Denied::default(), Os::MacOs)).expect("compiles");
    let raw: Vec<String> = settings.sandbox["filesystem"]["denyWrite"]
        .as_array()
        .expect("a list")
        .iter()
        .map(|it| it.as_str().expect("a path").to_owned())
        .collect();
    assert!(
        raw.contains(&"**/.[gG][iI][tT]/[hH][oO][oO][kK][sS]".to_owned()),
        "{raw:?}"
    );
    assert!(
        raw.contains(&"/**/.[pP][uU][rR][lL][iI][sS]/[vV][aA][uU][lL][tT][sS]/**".to_owned()),
        "{raw:?}"
    );
    assert_eq!(claude::either_case("a.B"), "[aA].[Bb]");
    assert_eq!(
        claude::uncased(&claude::either_case("Library/LaunchAgents")),
        "Library/LaunchAgents"
    );
    assert_eq!(
        claude::uncased(&claude::either_case(".git/hooks")),
        ".git/hooks"
    );
}

// -------------------------------------------------------------------------------------
// Your own level (#2071, ADR 0096): a confirmed `off` starts the chat as the opt-out does
// -------------------------------------------------------------------------------------

/// A sandboxed project whose `purlis.local.toml` says `local`.
fn plane_with_local(local: &str) -> tempfile::TempDir {
    let plane = plane_saying(ON);
    std::fs::write(plane.path().join(crate::profiles::LOCAL_FILE), local).expect("the local file");
    plane
}

fn decided_as(
    plane: &std::path::Path,
    persona: Option<&str>,
) -> Result<Option<Decided>, NotStarted> {
    decide(
        Harness::ClaudeCode,
        plane,
        &machine(Os::MacOs),
        &|_| true,
        None,
        persona,
    )
}

fn your_level() -> Lifted {
    Lifted {
        by: By::YourLevel(Via::Window),
        reason: None,
    }
}

/// [`decide_granted`] for a start made `made`, the chat's level read as `level_as`.
fn decided_made(
    plane: &std::path::Path,
    level_as: Option<&str>,
    made: &Made,
) -> Result<Option<Decided>, NotStarted> {
    decide_granted(
        Harness::ClaudeCode,
        plane,
        &machine(Os::MacOs),
        &|_| true,
        &Person {
            opt_out: None,
            level_as,
            made,
        },
        level_as,
        &grant::Grants::default(),
    )
}

fn asked(how: Asking, asker: Option<&str>) -> Made {
    asked_by(how, &[asker])
}

/// Asked for through the chain `above`, nearest first, the chat the person started last.
fn asked_by(how: Asking, above: &[Option<&str>]) -> Made {
    Made::Asked {
        how,
        from_a_phone: false,
        above: Some(above.iter().map(|one| one.map(str::to_owned)).collect()),
    }
}

fn sandboxed(decided: &Result<Option<Decided>, NotStarted>) -> bool {
    matches!(decided, Ok(Some(Decided::Sandboxed(_))))
}

#[test]
fn a_confirmed_off_starts_the_chat_without_the_sandbox_as_your_setting() {
    let plane = plane_with_local("[sandbox]\nlevel = \"off\"\n");
    personal::set_by_you(plane.path(), None, Some(personal::Choice::Off)).unwrap();

    assert_eq!(
        decided_as(plane.path(), None),
        Ok(Some(Decided::Unsandboxed(your_level())))
    );
    assert!(
        your_level().notice().contains("your setting"),
        "{}",
        your_level().notice()
    );
    // Audited as the person's, and counted as the opt-out is.
    assert_eq!(
        at_start(Some(&your_level()), false, false, true),
        (
            Some(Change::Off(your_level())),
            Some(local::Started::OptedOut)
        )
    );
    assert_eq!(
        Change::Off(your_level()).body(Some(Harness::ClaudeCode), None)["actor"],
        "operator"
    );
}

#[test]
fn an_off_a_chat_wrote_into_the_file_starts_nothing_without_the_sandbox() {
    let plane = plane_with_local("[sandbox]\nlevel = \"off\"\n[sandbox.personas]\nqa = \"off\"\n");
    for persona in [None, Some("qa")] {
        let decided = decided_as(plane.path(), persona);
        assert!(
            matches!(decided, Ok(Some(Decided::Sandboxed(_)))),
            "{persona:?}: {decided:?}"
        );
    }
}

#[test]
fn a_persona_s_confirmed_off_starts_its_chats_alone_without_the_sandbox() {
    let plane = plane_with_local("[sandbox.personas]\nqa = \"off\"\n");
    personal::set_by_you(plane.path(), Some("qa"), Some(personal::Choice::Off)).unwrap();
    assert_eq!(
        decided_as(plane.path(), Some("qa")),
        Ok(Some(Decided::Unsandboxed(your_level())))
    );
    let other = decided_as(plane.path(), Some("devops"));
    assert!(
        matches!(other, Ok(Some(Decided::Sandboxed(_)))),
        "{other:?}"
    );
}

#[test]
fn in_a_project_at_the_full_sandbox_on_starts_it_and_floor_starts_the_floor() {
    for (word, at) in [("on", Level::Full), ("floor", Level::Floor)] {
        let plane = plane_with_local(&format!("[sandbox]\nlevel = \"{word}\"\n"));
        let level = personal::Choice::of_word(word);
        personal::set_by_you(plane.path(), None, level).unwrap();
        assert_eq!(
            level_of(&decided_as(plane.path(), None)),
            Some(at),
            "{word}"
        );
    }
}

#[test]
fn a_policy_that_forbids_the_opt_out_keeps_your_floor_at_the_full_sandbox() {
    let plane = plane_with_local("[sandbox]\nlevel = \"floor\"\n");
    personal::set_by_you(plane.path(), None, Some(personal::Choice::Floor)).unwrap();
    policy::set_for_this_test(policy::Locks::parse(
        r#"{"owner": "Platform team", "sandbox": {"opt-out": false}}"#,
        std::path::Path::new("policy.json"),
    ));
    let decided = decided_as(plane.path(), None);
    policy::set_for_this_test(policy::Locks::none());
    assert_eq!(level_of(&decided), Some(Level::Full), "{decided:?}");
}

#[test]
fn a_policy_that_forbids_the_opt_out_bounds_your_level_too() {
    let required = policy::Locks::parse(
        r#"{"owner": "Platform team", "sandbox": {"opt-out": false}}"#,
        std::path::Path::new("policy.json"),
    );
    let off = Some(personal::Choice::Off);
    let plane = plane_saying(ON);
    let held = team::allowed_levels_under(plane.path(), &required);
    let free = team::allowed_levels_under(plane.path(), &policy::Locks::none());
    // Held to the full sandbox (#2071 PR C), the default included.
    assert_eq!(bounded(off, &held), Some(personal::Choice::On));
    assert_eq!(bounded(None, &held), Some(personal::Choice::On));
    assert_eq!(bounded(off, &free), off);
    // Nothing chosen, in a project at the full sandbox: the project's own (#2071), and the floor
    // in one that has not turned it on.
    assert_eq!(bounded(None, &free), Some(personal::Choice::On));
    let unset = plane_saying("schema = 1\n");
    assert_eq!(
        bounded(
            None,
            &team::allowed_levels_under(unset.path(), &policy::Locks::none())
        ),
        Some(personal::Choice::Floor)
    );
    assert_eq!(
        bounded(Some(personal::Choice::On), &held),
        Some(personal::Choice::On)
    );
}

#[test]
fn a_chat_at_on_that_dispatches_or_hands_off_to_a_persona_you_turned_off_starts_it_sandboxed() {
    let plane = plane_with_local("[sandbox]\nlevel = \"on\"\n[sandbox.personas]\nqa = \"off\"\n");
    personal::set_by_you(plane.path(), None, Some(personal::Choice::On)).unwrap();
    personal::set_by_you(plane.path(), Some("qa"), Some(personal::Choice::Off)).unwrap();
    // The person's own start of a qa chat runs without it.
    assert_eq!(
        decided_made(plane.path(), Some("qa"), &Made::Window),
        Ok(Some(Decided::Unsandboxed(your_level())))
    );
    for how in [Asking::Dispatch, Asking::Handoff] {
        let decided = decided_made(plane.path(), Some("qa"), &asked(how, None));
        assert!(sandboxed(&decided), "{how:?}: {decided:?}");
    }
}

#[test]
fn a_chat_at_off_that_dispatches_to_a_persona_at_on_starts_it_sandboxed() {
    let plane = plane_with_local("[sandbox]\nlevel = \"off\"\n[sandbox.personas]\nqa = \"on\"\n");
    personal::set_by_you(plane.path(), None, Some(personal::Choice::Off)).unwrap();
    personal::set_by_you(plane.path(), Some("qa"), Some(personal::Choice::On)).unwrap();
    let decided = decided_made(plane.path(), Some("qa"), &asked(Asking::Dispatch, None));
    assert!(sandboxed(&decided), "{decided:?}");
}

#[test]
fn both_at_off_a_chat_asked_for_starts_without_the_sandbox_and_says_who_asked() {
    let plane = plane_with_local("[sandbox]\nlevel = \"off\"\n");
    personal::set_by_you(plane.path(), None, Some(personal::Choice::Off)).unwrap();
    assert_eq!(
        decided_made(plane.path(), None, &asked(Asking::Dispatch, None)),
        Ok(Some(Decided::Unsandboxed(Lifted {
            by: By::YourLevel(Via::Dispatch),
            reason: None,
        })))
    );
}

#[test]
fn a_start_that_does_not_say_how_it_was_made_or_who_asked_never_turns_the_sandbox_off() {
    let plane = plane_with_local("[sandbox]\nlevel = \"off\"\n");
    personal::set_by_you(plane.path(), None, Some(personal::Choice::Off)).unwrap();
    let unknown = Made::Asked {
        how: Asking::Handoff,
        from_a_phone: false,
        above: None,
    };
    let empty = Made::Asked {
        how: Asking::Dispatch,
        from_a_phone: false,
        above: Some(Vec::new()),
    };
    for made in [Made::Unnamed, unknown, empty] {
        let decided = decided_made(plane.path(), None, &made);
        assert!(sandboxed(&decided), "{made:?}: {decided:?}");
    }
    for made in [Made::Resume, Made::Relaunch] {
        let decided = decided_made(plane.path(), None, &made);
        assert!(
            matches!(decided, Ok(Some(Decided::Unsandboxed(_)))),
            "{made:?}: {decided:?}"
        );
    }
}

#[test]
fn a_chat_started_from_a_phone_is_sandboxed_whatever_level_the_person_or_the_project_chose() {
    // The person's own `off`, and a project whose own level is no sandbox, once accepted.
    let theirs = plane_with_local("[sandbox]\nlevel = \"off\"\n");
    personal::set_by_you(theirs.path(), None, Some(personal::Choice::Off)).unwrap();
    let projects = team_off_accepted("");
    for plane in [&theirs, &projects] {
        assert!(
            matches!(
                decided_made(plane.path(), None, &Made::Window),
                Ok(Some(Decided::Unsandboxed(_)))
            ),
            "the window's start has no sandbox here"
        );
        let decided = decided_made(plane.path(), None, &Made::Phone);
        assert!(sandboxed(&decided), "{decided:?}");
    }
}

#[test]
fn a_chat_started_from_a_phone_is_refused_where_the_sandbox_cannot_be_applied() {
    // Neither the floor's "starts as before" nor a system with no backend starts it.
    for said in ["schema = 1\n", "[sandbox]\nmode = \"on\"\n"] {
        let plane = plane_saying(said);
        let decided = |made: &Made| {
            decide_granted(
                Harness::ClaudeCode,
                plane.path(),
                &machine(Os::Windows),
                &|_| false,
                &Person {
                    opt_out: None,
                    level_as: None,
                    made,
                },
                None,
                &grant::Grants::default(),
            )
        };
        assert!(
            matches!(
                decided(&Made::Window),
                Ok(Some(Decided::Floorless(_) | Decided::Unsandboxed(_)))
            ),
            "{said}"
        );
        let Err(refused) = decided(&Made::Phone) else {
            panic!("{said}: it started");
        };
        let why = refused.to_string();
        assert!(why.contains("only in the sandbox"), "{why}");
        assert!(why.ends_with("Nothing was started."), "{why}");
    }
}

/// Asked for, as `how`, by a chat that came from the person's phone.
fn asked_from_a_phone(how: Asking, above: Option<Vec<Option<String>>>) -> Made {
    Made::Asked {
        how,
        above,
        from_a_phone: true,
    }
}

#[test]
fn a_chat_asked_for_by_one_from_a_phone_is_sandboxed_as_that_one_is() {
    let theirs = plane_with_local("[sandbox]\nlevel = \"off\"\n");
    personal::set_by_you(theirs.path(), None, Some(personal::Choice::Off)).unwrap();
    let projects = team_off_accepted("");
    for plane in [&theirs, &projects] {
        assert!(
            matches!(
                decided_made(plane.path(), None, &asked(Asking::Dispatch, None)),
                Ok(Some(Decided::Unsandboxed(_)))
            ),
            "one the window's chat asked for has no sandbox here"
        );
        for how in [Asking::Dispatch, Asking::Handoff] {
            for above in [Some(vec![None]), Some(vec![None, None]), None] {
                let made = asked_from_a_phone(how, above);
                assert_eq!(
                    level_of(&decided_made(plane.path(), None, &made)),
                    level_of(&decided_made(plane.path(), None, &Made::Phone)),
                    "{made:?}"
                );
                assert!(sandboxed(&decided_made(plane.path(), None, &made)));
            }
        }
    }
}

#[test]
fn a_chat_from_a_phone_runs_at_the_projects_own_level_where_that_is_stricter_than_the_persons() {
    // The project's own level is the full sandbox, and the person's, confirmed, is the floor.
    let plane = plane_with_local("[sandbox]\nlevel = \"floor\"\n");
    personal::set_by_you(plane.path(), None, Some(personal::Choice::Floor)).unwrap();
    let level = |made: &Made| level_of(&decided_made(plane.path(), None, made));

    assert_eq!(level(&Made::Window), Some(Level::Floor), "the person's own");
    assert_eq!(level(&Made::Phone), Some(Level::Full));
    for how in [Asking::Dispatch, Asking::Handoff] {
        let made = asked_from_a_phone(how, Some(vec![None]));
        assert_eq!(level(&made), Some(Level::Full), "{how:?}");
    }
}

#[test]
fn a_chat_asked_for_by_one_from_a_phone_is_refused_where_the_sandbox_cannot_be_applied() {
    let plane = plane_saying("schema = 1\n");
    let made = asked_from_a_phone(Asking::Dispatch, Some(vec![None]));
    let decided = decide_granted(
        Harness::ClaudeCode,
        plane.path(),
        &machine(Os::Windows),
        &|_| false,
        &Person {
            opt_out: None,
            level_as: None,
            made: &made,
        },
        None,
        &grant::Grants::default(),
    );
    assert!(
        matches!(decided, Err(NotStarted::FromAPhone(_))),
        "{decided:?}"
    );
}

#[test]
fn the_audit_says_how_a_start_your_level_lifted_was_made() {
    let body = |via| {
        Change::Off(Lifted {
            by: By::YourLevel(via),
            reason: None,
        })
        .body(Some(Harness::ClaudeCode), None)
    };
    let window = body(Via::Window);
    assert_eq!(
        (window["actor"].clone(), window["scope"].clone()),
        ("operator".into(), "local-ui".into())
    );
    assert_eq!(body(Via::Resume)["made"], "resume");
    let relaunch = body(Via::Relaunch);
    assert_eq!(relaunch["made"], "relaunch");
    assert_eq!(relaunch["actor_kind"], "host");
    for (via, word) in [(Via::Dispatch, "dispatch"), (Via::Handoff, "handoff")] {
        let asked = body(via);
        assert_eq!(asked["made"], word);
        assert_eq!(asked["actor_kind"], "agent", "{asked}");
        assert_ne!(asked["scope"], "local-ui", "{asked}");
    }
}

#[test]
fn a_chat_that_names_no_persona_takes_the_project_s_level_not_the_default_persona_s() {
    let plane = plane_with_local("[sandbox.personas]\nsteward = \"off\"\n");
    std::fs::write(
        plane.path().join("charter.toml"),
        format!("{ON}\n[persona]\ndefault = \"steward\"\n"),
    )
    .unwrap();
    personal::set_by_you(plane.path(), Some("steward"), Some(personal::Choice::Off)).unwrap();
    // Its grants are the default persona's; its level is the project's.
    let decided = decide_granted(
        Harness::ClaudeCode,
        plane.path(),
        &machine(Os::MacOs),
        &|_| true,
        &Person {
            opt_out: None,
            level_as: None,
            made: &Made::Window,
        },
        Some("steward"),
        &grant::Grants::default(),
    );
    assert!(sandboxed(&decided), "{decided:?}");
}

#[test]
fn a_chat_reaches_no_further_than_the_strictest_chat_above_it_however_many_hops() {
    // The person's chat runs at `on`; it asks for a chat as qa, whose `off` they confirmed, and
    // that chat asks for one as ops, `off` too.
    let plane = plane_with_local(
        "[sandbox]\nlevel = \"off\"\n[sandbox.personas]\nsteward = \"on\"\nqa = \"off\"\nops = \"off\"\n",
    );
    personal::set_by_you(plane.path(), None, Some(personal::Choice::Off)).unwrap();
    for (name, level) in [
        ("steward", personal::Choice::On),
        ("qa", personal::Choice::Off),
        ("ops", personal::Choice::Off),
    ] {
        personal::set_by_you(plane.path(), Some(name), Some(level)).unwrap();
    }
    for how in [Asking::Dispatch, Asking::Handoff] {
        let qa = decided_made(plane.path(), Some("qa"), &asked_by(how, &[Some("steward")]));
        assert!(sandboxed(&qa), "{how:?}: {qa:?}");
        // The second hop: qa's chat asks for ops, and for a chat on no persona.
        for target in [Some("ops"), None] {
            let second = decided_made(
                plane.path(),
                target,
                &asked_by(how, &[Some("qa"), Some("steward")]),
            );
            assert!(sandboxed(&second), "{how:?} {target:?}: {second:?}");
        }
    }
}

#[test]
fn a_chain_of_chats_all_at_off_starts_without_the_sandbox_and_is_audited_as_a_chat_s() {
    let plane = plane_with_local(
        "[sandbox]\nlevel = \"off\"\n[sandbox.personas]\nqa = \"off\"\nops = \"off\"\n",
    );
    personal::set_by_you(plane.path(), None, Some(personal::Choice::Off)).unwrap();
    personal::set_by_you(plane.path(), Some("qa"), Some(personal::Choice::Off)).unwrap();
    personal::set_by_you(plane.path(), Some("ops"), Some(personal::Choice::Off)).unwrap();
    let decided = decided_made(
        plane.path(),
        Some("ops"),
        &asked_by(Asking::Handoff, &[Some("qa"), None, Some("qa")]),
    );
    assert_eq!(
        decided,
        Ok(Some(Decided::Unsandboxed(Lifted {
            by: By::YourLevel(Via::Handoff),
            reason: None,
        })))
    );
    let body = Change::Off(Lifted {
        by: By::YourLevel(Via::Handoff),
        reason: None,
    })
    .body(Some(Harness::ClaudeCode), Some("ops"));
    assert_eq!(body["actor_kind"], "agent", "{body}");
}

#[test]
fn a_chain_entry_naming_the_default_persona_is_held_to_the_project_s_level_too() {
    // A chat on no persona is kept in the chain under the default persona's name.
    let plane = plane_with_local(
        "[sandbox]\nlevel = \"on\"\n[sandbox.personas]\nsteward = \"off\"\nqa = \"off\"\n",
    );
    std::fs::create_dir_all(plane.path().join("personas/steward")).unwrap();
    std::fs::write(
        plane.path().join("personas/steward/persona.md"),
        "# steward\n",
    )
    .unwrap();
    std::fs::write(
        plane.path().join("charter.toml"),
        format!("{ON}\n[persona]\ndefault = \"steward\"\n"),
    )
    .unwrap();
    personal::set_by_you(plane.path(), None, Some(personal::Choice::On)).unwrap();
    personal::set_by_you(plane.path(), Some("steward"), Some(personal::Choice::Off)).unwrap();
    personal::set_by_you(plane.path(), Some("qa"), Some(personal::Choice::Off)).unwrap();
    let decided = decided_made(
        plane.path(),
        Some("qa"),
        &asked_by(Asking::Dispatch, &[Some("steward")]),
    );
    assert!(sandboxed(&decided), "{decided:?}");
}

#[test]
fn in_a_project_at_the_floor_your_confirmed_off_starts_the_chat_without_it_and_nothing_else_does() {
    // A project that has not turned the full sandbox on starts its chats at the floor (#2071).
    let plane = plane_saying("schema = 1\n");
    std::fs::write(
        plane.path().join(crate::profiles::LOCAL_FILE),
        "[sandbox]\nlevel = \"off\"\n[sandbox.personas]\nqa = \"off\"\nsteward = \"floor\"\n",
    )
    .unwrap();
    let at_floor = |decided: &Result<Option<Decided>, NotStarted>| matches!(decided, Ok(Some(Decided::Sandboxed(applied))) if applied.level() == Level::Floor);
    // Written into the file alone: the floor.
    let decided = decided_as(plane.path(), None);
    assert!(at_floor(&decided), "{decided:?}");
    personal::set_by_you(plane.path(), None, Some(personal::Choice::Off)).unwrap();
    assert_eq!(
        decided_as(plane.path(), None),
        Ok(Some(Decided::Unsandboxed(your_level())))
    );
    // A chat asked for by one whose level is stricter does not start without it.
    personal::set_by_you(plane.path(), Some("steward"), Some(personal::Choice::Floor)).unwrap();
    let asked = decided_made(
        plane.path(),
        Some("qa"),
        &asked(Asking::Dispatch, Some("steward")),
    );
    assert!(at_floor(&asked), "{asked:?}");
}

// ---- #2071 PR C: the team's off, through the one seam a start reads a level by ---------------

/// A project whose committed `charter.toml` turns the sandbox off, the person having accepted
/// that off. Uses git: first run on CI.
fn team_off_accepted(local: &str) -> tempfile::TempDir {
    let plane = plane_saying("[sandbox]\nmode = \"off\"\n");
    std::fs::write(plane.path().join(crate::profiles::LOCAL_FILE), local).expect("local");
    // The local file is this machine's only where git leaves it alone, as in a real project.
    std::fs::write(
        plane.path().join(".gitignore"),
        format!("{}\n", crate::profiles::LOCAL_FILE),
    )
    .expect("gitignore");
    let made = crate::testgit::run(plane.path(), &["init", "-q"]);
    assert!(made.ok(), "{made:?}");
    crate::testgit::run(plane.path(), &["add", "charter.toml", ".gitignore"]);
    let ran = crate::testgit::run(
        plane.path(),
        &[
            "-c",
            "user.name=Ada",
            "-c",
            "user.email=ada@example.invalid",
            "commit",
            "-q",
            "-m",
            "off",
        ],
    );
    assert!(ran.ok(), "{ran:?}");
    assert!(
        matches!(team::team_off(plane.path()), team::TeamOff::Asks(_)),
        "asked"
    );
    team::answer(plane.path(), true).expect("accepted");
    plane
}

#[test]
fn an_accepted_team_off_starts_a_chat_with_no_level_of_yours_without_the_sandbox() {
    let plane = team_off_accepted("");
    let decided = decided_made(plane.path(), None, &Made::Window);
    assert!(
        matches!(decided, Ok(Some(Decided::Unsandboxed(_)))),
        "{decided:?}"
    );
    // A level you chose still stands.
    let plane = team_off_accepted("[sandbox]\nlevel = \"on\"\n");
    personal::set_by_you(plane.path(), None, Some(personal::Choice::On)).unwrap();
    assert!(sandboxed(&decided_made(plane.path(), None, &Made::Window)));
}

#[test]
fn a_chat_an_on_asker_dispatched_stays_sandboxed_under_an_accepted_team_off() {
    // #2122's strictest-across-the-chain rule: the team's off never lets a chat-requested
    // start reach past the chat that asked.
    let plane = team_off_accepted("[sandbox.personas]\nqa = \"on\"\n");
    personal::set_by_you(plane.path(), Some("qa"), Some(personal::Choice::On)).unwrap();
    let decided = decided_made(
        plane.path(),
        None,
        &asked_by(Asking::Dispatch, &[Some("qa")]),
    );
    assert!(sandboxed(&decided), "{decided:?}");
    // A start that cannot say who asked never takes the team's off either.
    let unnamed = decided_made(plane.path(), None, &Made::Unnamed);
    assert!(
        !matches!(unnamed, Ok(Some(Decided::Unsandboxed(_)))),
        "{unnamed:?}"
    );
}

#[test]
fn under_a_never_policy_a_confirmed_off_starts_the_chat_in_the_full_sandbox() {
    let plane = plane_with_local("[sandbox]\nlevel = \"off\"\n");
    personal::set_by_you(plane.path(), None, Some(personal::Choice::Off)).unwrap();
    std::fs::write(
        plane.path().join("charter.toml"),
        "[sandbox]\nmode = \"on\"\npolicy = \"never\"\n",
    )
    .unwrap();
    assert!(sandboxed(&decided_made(plane.path(), None, &Made::Window)));
    assert_eq!(
        super::your_level(
            plane.path(),
            None,
            &policy::Locks::of(plane.path()),
            &Made::Window
        ),
        Some(personal::Choice::On)
    );
}

fn level_of(decided: &Result<Option<Decided>, NotStarted>) -> Option<Level> {
    match decided {
        Ok(Some(Decided::Sandboxed(applied))) => Some(applied.level()),
        _ => None,
    }
}

#[test]
fn your_confirmed_floor_starts_the_floor_in_a_project_at_the_full_sandbox() {
    let plane = plane_with_local("[sandbox]\nlevel = \"floor\"\n");
    // Written into the file alone: the project's full sandbox.
    assert_eq!(level_of(&decided_as(plane.path(), None)), Some(Level::Full));
    personal::set_by_you(plane.path(), None, Some(personal::Choice::Floor)).unwrap();
    assert_eq!(
        level_of(&decided_as(plane.path(), None)),
        Some(Level::Floor)
    );
}

#[test]
fn your_confirmed_on_starts_the_full_sandbox_in_a_project_at_the_floor() {
    let plane = plane_saying("schema = 1\n");
    std::fs::write(
        plane.path().join(crate::profiles::LOCAL_FILE),
        "[sandbox]\nlevel = \"on\"\n",
    )
    .unwrap();
    // Stricter than the floor, so it counts unconfirmed.
    assert_eq!(level_of(&decided_as(plane.path(), None)), Some(Level::Full));
    std::fs::write(plane.path().join(crate::profiles::LOCAL_FILE), "").unwrap();
    assert_eq!(
        level_of(&decided_as(plane.path(), None)),
        Some(Level::Floor)
    );
}

#[test]
fn a_chat_asked_for_by_one_at_the_full_sandbox_does_not_start_at_the_floor() {
    let plane = plane_with_local("[sandbox.personas]\nqa = \"floor\"\nsteward = \"on\"\n");
    personal::set_by_you(plane.path(), Some("qa"), Some(personal::Choice::Floor)).unwrap();
    personal::set_by_you(plane.path(), Some("steward"), Some(personal::Choice::On)).unwrap();
    assert_eq!(
        level_of(&decided_made(plane.path(), Some("qa"), &Made::Window)),
        Some(Level::Floor)
    );
    assert_eq!(
        level_of(&decided_made(
            plane.path(),
            Some("qa"),
            &asked(Asking::Dispatch, Some("steward"))
        )),
        Some(Level::Full)
    );
}

#[test]
fn your_on_that_cannot_be_applied_in_a_project_at_the_floor_never_starts_the_chat_unsandboxed() {
    // Chosen stricter than the project's floor: where the full sandbox cannot be applied here,
    // the start is refused with why, as in a project at the full sandbox, and never runs bare.
    let plane = plane_saying("schema = 1\n[sandbox]\negress = []\n");
    std::fs::write(
        plane.path().join(crate::profiles::LOCAL_FILE),
        "[sandbox]\nlevel = \"on\"\n",
    )
    .unwrap();
    let decided = decide(
        Harness::ClaudeCode,
        plane.path(),
        &machine(Os::Linux),
        &|_| false,
        None,
        None,
    );
    assert!(
        matches!(decided, Err(NotStarted::NoBackend(_))),
        "{decided:?}"
    );
    // Nor where this system has no sandbox at all.
    let windows = decide(
        Harness::ClaudeCode,
        plane.path(),
        &machine(Os::Windows),
        &|_| true,
        None,
        None,
    );
    assert!(
        matches!(windows, Err(NotStarted::NoBackend(_))),
        "{windows:?}"
    );
}

#[test]
fn at_the_floor_a_persona_s_tools_are_the_ones_the_project_declares_in_either_kind_of_project() {
    let tools = |text: &str| {
        floor_personas(&Plane::of(Some(text)))
            .get("devops")
            .map(|grants| grants.tools.len())
    };
    let personas = "[sandbox.personas.devops]\n\
                    tools = { kubectl = { vault = \"devops\", as = \"KUBECONFIG file\", key = \"k\" } }\n";
    // A project that has not turned the full sandbox on, and one that has.
    assert_eq!(tools(&format!("[sandbox]\n{personas}")), Some(1));
    assert_eq!(
        tools(&format!("[sandbox]\nmode = \"on\"\n{personas}")),
        Some(1)
    );
}

#[test]
fn in_a_project_at_the_full_sandbox_a_person_with_no_level_starts_it_and_never_at_the_floor() {
    let plane = plane_saying(ON);
    assert_eq!(level_of(&decided_as(plane.path(), None)), Some(Level::Full));
    assert_eq!(
        level_of(&decided_made(
            plane.path(),
            Some("qa"),
            &asked(Asking::Dispatch, Some("steward"))
        )),
        Some(Level::Full)
    );
}

#[test]
fn under_the_project_s_never_your_floor_starts_the_full_sandbox() {
    let plane = plane_with_local("[sandbox]\nlevel = \"floor\"\n");
    personal::set_by_you(plane.path(), None, Some(personal::Choice::Floor)).unwrap();
    std::fs::write(
        plane.path().join("charter.toml"),
        format!("{ON}policy = \"never\"\n"),
    )
    .unwrap();
    assert_eq!(level_of(&decided_as(plane.path(), None)), Some(Level::Full));
    assert_eq!(personal::base(plane.path()), personal::Choice::On);
}

#[test]
fn a_chat_asked_for_through_a_chain_purlis_cannot_read_never_starts_lower_than_the_project() {
    // A whole chain holds a dispatch to the asking chat's level; one purlis cannot read whole is
    // never read as a shorter one, so it holds at least to the project's own.
    let plane = plane_with_local("[sandbox.personas]\nqa = \"floor\"\n");
    personal::set_by_you(plane.path(), Some("qa"), Some(personal::Choice::Floor)).unwrap();
    let unread = Made::Asked {
        how: Asking::Dispatch,
        from_a_phone: false,
        above: None,
    };
    for made in [unread, Made::Unnamed] {
        assert_eq!(
            level_of(&decided_made(plane.path(), Some("qa"), &made)),
            Some(Level::Full),
            "{made:?}"
        );
    }
    // The person's own start of it is theirs.
    assert_eq!(
        level_of(&decided_made(plane.path(), Some("qa"), &Made::Window)),
        Some(Level::Floor)
    );
}

/// SK-9 (#2772): every plane level's skills, shared and local, at the root, in each workspace and
/// in each persona's folder, are denied writing, there yet or not, and those of any workspace or
/// persona made later by pattern; nothing else is.
#[test]
fn the_projects_skills_are_held_at_every_level() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    std::fs::write(root.join("charter.toml"), "schema = 1\n").unwrap();
    std::fs::create_dir_all(root.join("workspaces/ops")).unwrap();
    std::fs::create_dir_all(root.join("personas/steward")).unwrap();
    std::fs::write(root.join("personas/flat.md"), "---\nname: flat\n---\n").unwrap();
    let held: Vec<PathBuf> = skills_held(root).into_iter().map(|d| d.path).collect();
    let expected: Vec<PathBuf> = [
        "skills",
        "skills.local",
        "workspaces/ops/skills",
        "workspaces/ops/skills.local",
        "personas/steward/skills",
        "personas/steward/skills.local",
        "workspaces/*/skills",
        "workspaces/*/skills.local",
        "personas/*/skills",
        "personas/*/skills.local",
    ]
    .iter()
    .map(|rel| root.join(rel))
    .collect();
    assert_eq!(held, expected);
    assert!(
        skills_held(root)
            .iter()
            .all(|d| d.class == Class::LaterCode && d.access == Access::Write)
    );
}

/// SK-9 (#2772): purlis's own wrap holds a pattern's levels with a regular expression, each
/// any-name part one name, above it as the kernel names the folder: a workspace made after the
/// chat started cannot be given a skill either.
#[test]
fn a_pattern_denial_is_held_by_a_regular_expression_of_one_name_a_part() {
    let tmp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap();
    std::fs::create_dir_all(root.join("workspaces")).unwrap();
    let denial = Denial {
        class: Class::LaterCode,
        path: root.join("workspaces").join(ANY_NAME).join("skills"),
        access: Access::Write,
        named: None,
        reach: Reach::AndBelow,
        any_case: false,
    };
    let rules = seatbelt::denial_rules(&denial).unwrap();
    let escaped = seatbelt::escaped(&root.join("workspaces").display().to_string());
    assert!(
        rules.iter().any(|rule| rule
            == &format!(
                "(deny file-write* file-link (regex {}))",
                seatbelt::string(&format!("^{escaped}/[^/]+/skills(/.*)?$")).unwrap()
            )),
        "{rules:?}"
    );
    let regex = regex::Regex::new(&format!("^{escaped}/[^/]+/skills(/.*)?$")).unwrap();
    let at = |rel: &str| root.join(rel).display().to_string();
    assert!(regex.is_match(&at("workspaces/later/skills/x/SKILL.md")));
    assert!(regex.is_match(&at("workspaces/later/skills")));
    assert!(!regex.is_match(&at("workspaces/later/skills-repo/x")));
    assert!(!regex.is_match(&at("workspaces/later/notes/skills/x")));
}

#[test]
fn no_chat_writes_the_folder_chats_servers_listen_in() {
    // A chat that wrote there could take another chat's socket, or the folder its door
    // carries to (#2019); its own socket is given back by the rules that let it serve.
    let (_plane, denied) = denied_with(None, Os::MacOs);
    assert!(
        paths(&denied, Class::Integrity, Access::Write).contains(&door::root_in(None)),
        "{:?}",
        denied.paths
    );
}

#[cfg(unix)]
#[test]
fn whatever_is_left_where_a_servers_socket_goes_is_cleared_but_a_folder() {
    // A chat may make a file at its socket's path (#2019); what it left there never keeps its
    // servers from being served again, and a folder there is refused and said.
    let dir = tempfile::tempdir().expect("a folder");
    let at = dir.path().join("5173.sock");
    assert!(cleared(&at).is_ok(), "nothing there");
    std::os::unix::fs::symlink("/nowhere", &at).expect("a link");
    assert!(cleared(&at).is_ok());
    assert!(std::fs::symlink_metadata(&at).is_err(), "the link is gone");
    std::fs::write(&at, "x").expect("a file");
    assert!(cleared(&at).is_ok());
    assert!(std::fs::symlink_metadata(&at).is_err(), "the file is gone");
    std::fs::create_dir(&at).expect("a folder");
    let refused = cleared(&at).expect_err("a folder is refused");
    assert!(
        refused
            .to_string()
            .contains("a folder is where its socket goes"),
        "{refused}"
    );
}

/// #2019: a port something on this Mac listens on as a chat is compiled is neither served nor
/// reached for a grant to serve on it, and is told.
#[test]
fn a_port_something_listens_on_is_neither_served_nor_reached_for_a_listen_grant() {
    let taken = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("a port in use");
    let port = taken.local_addr().expect("bound").port();
    let widened = Widened::default().and_listens(&[port], &policy::Locks::default());
    assert_eq!(widened.unserved, [port]);
    assert!(widened.listens.is_empty());
    assert!(!widened.ports.contains(&port));
    assert!(widened.listen_only.is_empty());
}

/// The state folder is held whole: its entry is never renamed, moved or removed by a chat in
/// purlis's own wrap, so what purlis holds below it stays where it is held. Claude Code's own
/// sandbox holds only what is below a path, so it is not handed the entry.
#[test]
fn the_state_folder_is_held_whole_in_purlis_s_wrap() {
    let plane = tempfile::tempdir().expect("a plane");
    let state = plane.path().join(".purlis");
    std::fs::create_dir(&state).expect("a state folder");
    let denied = Denied::of(plane.path(), &machine(Os::MacOs));
    let whole: Vec<&Denial> = denied
        .paths
        .iter()
        .filter(|it| it.path == state && it.reach == Reach::Itself)
        .collect();
    assert_eq!(whole.len(), 1, "{:?}", denied.paths);
    assert_eq!(whole[0].class, Class::Integrity);
    assert_eq!(whole[0].access, Access::Write);
    // The spelling not there is still not the chat's to make, as before.
    assert!(
        paths(&denied, Class::Integrity, Access::Write).contains(&plane.path().join(".charter"))
    );
    let rules = seatbelt::denial_rules(whole[0]).expect("rules");

    let mut wrapped_harnesses = 0;
    for harness in Harness::ALL {
        if compiler(harness).is_none() {
            continue;
        }
        let applied = applied_for(
            harness,
            &policy_of(&[], false),
            &Plane::of(None),
            plane.path(),
            &machine(Os::MacOs),
        )
        .expect("compiles");
        match applied.form() {
            Form::ClaudeWrapped(_) => unreachable!("wrapped only on a runner"),
            Form::ClaudeCode(settings) => {
                let deny_write = settings.sandbox["filesystem"]["denyWrite"].to_string();
                let named = super::real(&state).display().to_string();
                assert!(
                    !deny_write.contains(&format!("\"{named}\"")),
                    "the whole folder is not denied: {deny_write}"
                );
            }
            Form::Codex(_) | Form::Opencode(_) => {
                wrapped_harnesses += 1;
                let profile = seatbelt::profile(
                    applied.form().denied().expect("a wrap"),
                    &seatbelt::Own::default(),
                    plane.path(),
                    std::path::Path::new("/private/tmp/chat"),
                    &[4040],
                    None,
                )
                .expect("a profile");
                for rule in &rules {
                    assert!(profile.contains(rule), "{harness:?}: {rule} missing");
                }
            }
        }
    }
    assert_eq!(wrapped_harnesses, 2);
}

/// #3718: the app's state of every project, in the data home, is purlis's own and read back to
/// decide. No chat writes it, nor renames or replaces it or the data home that holds it, in what
/// every harness is compiled; every chat reads it (a Try it's chat reads its laid-out skill there).
#[test]
fn every_harness_denies_a_chat_writing_the_app_state_and_lets_it_read_it() {
    let plane = tempfile::tempdir().expect("a plane");
    let on = machine(Os::MacOs);
    let data = Homes::charter_data(&on).expect("a data home");
    let app_state = data.join(crate::appstate::DIR);
    let denied = Denied::of(plane.path(), &on);
    let held = |path: &std::path::Path, reach: Reach| {
        denied.paths.iter().any(|it| {
            it.path == path
                && it.reach == reach
                && it.access == Access::Write
                && it.class == Class::Integrity
                && it.any_case
        })
    };
    assert!(held(&app_state, Reach::AndBelow), "{:?}", denied.paths);
    assert!(held(&app_state, Reach::Itself), "{:?}", denied.paths);
    assert!(held(&data, Reach::Itself), "{:?}", denied.paths);
    assert!(
        !denied
            .paths
            .iter()
            .any(|it| it.access == Access::ReadWrite && app_state.starts_with(&it.path)),
        "the app state is denied to reads: {:?}",
        denied.paths
    );

    let named = super::real(&app_state).display().to_string();
    // This project's trash place alone is denied to reads (A3a): its clone key, as written and
    // in either case.
    let key = crate::plane::CloneKey::of(plane.path()).as_str().to_owned();
    let either_key = seatbelt::either_case(&key);
    let mut compiled_harnesses = 0;
    for harness in Harness::ALL {
        if compiler(harness).is_none() {
            continue;
        }
        compiled_harnesses += 1;
        let applied = applied_for(
            harness,
            &policy_of(&[], false),
            &Plane::of(None),
            plane.path(),
            &on,
        )
        .expect("compiles");
        match applied.form() {
            Form::ClaudeWrapped(_) => unreachable!("wrapped only on a runner"),
            // Claude Code: its own sandbox's write denials, and its file tools', and no read
            // denial of it.
            Form::ClaudeCode(settings) => {
                let listed = |key: &str| -> Vec<String> {
                    settings.sandbox["filesystem"][key]
                        .as_array()
                        .map(|all| {
                            all.iter()
                                .filter_map(serde_json::Value::as_str)
                                .map(str::to_owned)
                                .collect()
                        })
                        .unwrap_or_default()
                };
                let deny_write = listed("denyWrite");
                assert!(deny_write.contains(&named), "{named}: {deny_write:?}");
                assert!(
                    deny_write.contains(&claude::either_case(&named)),
                    "{named} in either case: {deny_write:?}"
                );
                assert!(
                    settings.keeps("Edit", &named),
                    "{named}: {:?}",
                    settings.deny
                );
                assert!(
                    !listed("denyRead")
                        .iter()
                        .any(|denied| named.starts_with(denied.as_str())),
                    "{named} is denied to reads"
                );
                // Read but for its trash places (A3a), which `both_trash_denials_hold_on_every_backend`
                // holds.
                assert!(
                    !settings.deny.iter().any(|rule| rule.starts_with("Read(")
                        && rule.contains("app-state")
                        && !rule.contains(&format!("/{}/{}", key, crate::sweep::TRASH))),
                    "{:?}",
                    settings.deny
                );
            }
            // Codex and opencode: purlis's own wrap, which holds the folder and the data home as
            // entries too.
            Form::Codex(_) | Form::Opencode(_) => {
                let wrapped = applied.form().denied().expect("a wrap");
                let profile = seatbelt::profile(
                    wrapped,
                    &seatbelt::Own::default(),
                    plane.path(),
                    std::path::Path::new("/private/tmp/chat"),
                    &[4040],
                    None,
                )
                .expect("a profile");
                for denial in app_state_held(&data) {
                    assert!(wrapped.contains(&denial), "{harness:?}: {denial:?}");
                    for rule in seatbelt::denial_rules(&denial).expect("rules") {
                        assert!(profile.contains(&rule), "{harness:?}: {rule} missing");
                    }
                }
                assert!(
                    !profile.lines().any(|line| line.contains("file-read*")
                        && line.contains("[aA][pP][pP]-")
                        && !line
                            .contains(&format!("/{}/[tT][rR][aA]([sS]|ſ)[hH](/.*)?$", either_key))),
                    "{harness:?}: the app state is denied to reads"
                );
            }
        }
    }
    assert_eq!(compiled_harnesses, 3, "Claude Code, Codex and opencode");
}

/// Each trash place of the project at `plane` on `on` (A3a, design §3.5): the app state's
/// `<state>/trash` in every data home, and `<project>/<state folder>/trash` under each spelling.
fn trash_places(plane: &std::path::Path, on: &Machine) -> Vec<std::path::PathBuf> {
    let mut places: Vec<std::path::PathBuf> = Homes::data_homes(on)
        .iter()
        .map(|data| crate::appstate::in_data(data, plane).join(crate::sweep::TRASH))
        .collect();
    for state in crate::names::STATE_DIR.spellings() {
        places.push(plane.join(state).join(crate::sweep::TRASH));
    }
    places
}

/// **R-137: both trash denials hold on every backend** (A3a, #8146; ADR 0067 as amended
/// 2026-11-29). Each trash place, in each data home and under each spelling of the state folder,
/// is denied to reads and writes by its fixed path, never a pattern, on macOS and on Linux; and
/// each harness's compiled form holds it: Claude Code's own sandbox reads and writes and its file
/// tools, and purlis's wrap's profile.
#[test]
fn both_trash_denials_hold_on_every_backend() {
    let plane = tempfile::tempdir().expect("a plane");
    for os in [Os::MacOs, Os::Linux] {
        let on = machine(os);
        let denied = Denied::of(plane.path(), &on);
        let places = trash_places(plane.path(), &on);
        assert!(places.len() >= 3, "{places:?}");
        for place in &places {
            let held: Vec<&Denial> = denied.paths.iter().filter(|it| &it.path == place).collect();
            assert!(
                held.iter().any(|it| it.access == Access::ReadWrite
                    && it.reach == Reach::AndBelow
                    && it.class == Class::Integrity),
                "{os:?}: {place:?} in {:?}",
                denied.paths
            );
            assert!(
                !place.components().any(|part| part.as_os_str() == ANY_NAME),
                "{place:?} is a pattern"
            );
        }
    }

    // Where `$PURLIS_HOME` puts the state folder, its trash is held there too.
    let moved = tempfile::tempdir().expect("a state folder elsewhere");
    let state = moved.path().join("state");
    for os in [Os::MacOs, Os::Linux] {
        let denied = Denied::of(
            plane.path(),
            &machine_with_state(os, Some(state.to_str().expect("a path"))),
        );
        assert!(
            denied
                .paths
                .iter()
                .any(|it| it.path == state.join(crate::sweep::TRASH)
                    && it.access == Access::ReadWrite
                    && it.reach == Reach::AndBelow),
            "{os:?}: {:?}",
            denied.paths
        );
    }

    let on = machine(Os::MacOs);
    let places = trash_places(plane.path(), &on);
    let mut compiled_harnesses = 0;
    for harness in Harness::ALL {
        if compiler(harness).is_none() {
            continue;
        }
        compiled_harnesses += 1;
        let applied = applied_for(
            harness,
            &policy_of(&[], false),
            &Plane::of(None),
            plane.path(),
            &on,
        )
        .expect("compiles");
        match applied.form() {
            Form::ClaudeWrapped(_) => unreachable!("wrapped only on a runner"),
            Form::ClaudeCode(settings) => {
                let listed = |key: &str| settings.sandbox["filesystem"][key].to_string();
                for place in &places {
                    let named = super::real(place).display().to_string();
                    for key in ["denyRead", "denyWrite"] {
                        assert!(
                            listed(key).contains(&format!("\"{named}\"")),
                            "{named} not in {key}: {}",
                            listed(key)
                        );
                    }
                    for tool in ["Read", "Edit"] {
                        assert!(
                            settings.keeps(tool, format!("{named}/x")),
                            "{tool} of {named}: {:?}",
                            settings.deny
                        );
                    }
                }
            }
            Form::Codex(_) | Form::Opencode(_) => {
                let wrapped = applied.form().denied().expect("a wrap");
                let profile = seatbelt::profile(
                    wrapped,
                    &seatbelt::Own::default(),
                    plane.path(),
                    std::path::Path::new("/private/tmp/chat"),
                    &[4040],
                    None,
                )
                .expect("a profile");
                for place in &places {
                    let denial = wrapped
                        .iter()
                        .find(|it| &it.path == place && it.access == Access::ReadWrite)
                        .unwrap_or_else(|| panic!("{harness:?}: {place:?}"));
                    for rule in seatbelt::denial_rules(denial).expect("rules") {
                        assert!(rule.contains("file-read*"), "{rule}");
                        assert!(profile.contains(&rule), "{harness:?}: {rule} missing");
                    }
                }
            }
        }
    }
    assert_eq!(compiled_harnesses, 3, "Claude Code, Codex and opencode");
}

/// **R-517: a chat can neither read nor write the trash** (A3a, #8146), judged by the Linux
/// sandbox's own reading of the profile purlis's wrap starts a chat under, on the macOS profile
/// and on Linux's: a read, a listing, a write, a file made and one removed, in either trash place
/// under each spelling, are refused; so is a line appended to `removing/` or `removed-folders/`
/// in the app state, which stays readable. The same, tried for real from inside each backend, is
/// `a_chat_can_neither_read_nor_write_the_trash_under_seatbelt` and
/// `..._under_the_linux_wrap` (tests/it).
#[test]
fn a_chat_can_neither_read_nor_write_the_trash() {
    use purlis_linux_sandbox::profile::{FileOp, Kind, Op, Profile};
    let plane = tempfile::tempdir().expect("a plane");
    for os in [Os::MacOs, Os::Linux] {
        let on = machine(os);
        let denied = Denied::of(plane.path(), &on);
        let profile = seatbelt::profile(
            &denied.paths,
            &seatbelt::Own::default(),
            &plane.path().join("workspaces/alpha"),
            std::path::Path::new("/private/tmp/chat"),
            &[4040],
            None,
        )
        .expect("a profile");
        let read = Profile::parse(&profile).expect("the Linux sandbox reads it");
        let may = |what, path: &std::path::Path, kind| read.allows(&Op::File { what, path, kind });
        for place in trash_places(plane.path(), &on) {
            let place = super::real(&place);
            let entry = place.join("01JDQ8Z2X5M3N4P6Q7R8S9T0VW/fix-a");
            let file = entry.join("notes.md");
            for (what, path, kind) in [
                (FileOp::ReadData, place.as_path(), Kind::Directory),
                (FileOp::ReadData, entry.as_path(), Kind::Directory),
                (FileOp::ReadData, file.as_path(), Kind::Regular),
                (FileOp::WriteData, file.as_path(), Kind::Regular),
                (FileOp::Create, file.as_path(), Kind::Regular),
                (FileOp::Unlink, entry.as_path(), Kind::Directory),
            ] {
                assert!(
                    !may(what, path, kind),
                    "{os:?}: {} of {} is allowed",
                    what.name(),
                    path.display()
                );
            }
        }
        for data in Homes::data_homes(&on) {
            let state = super::real(&crate::appstate::in_data(&data, plane.path()));
            for record in [
                state.join("removing/01JDQ8Z2X5M3N4P6Q7R8S9T0VW.jsonl"),
                state.join("removed-folders/smart-ide.jsonl"),
            ] {
                assert!(
                    !may(FileOp::WriteData, &record, Kind::Regular),
                    "{os:?}: {} is appended to",
                    record.display()
                );
                assert!(
                    !may(FileOp::Create, &record, Kind::Regular),
                    "{os:?}: {} is made",
                    record.display()
                );
                assert!(
                    may(FileOp::ReadData, &record, Kind::Regular),
                    "{os:?}: {} is not read",
                    record.display()
                );
            }
        }
    }
}

/// **R-110: a chat cannot read a mark's kept manifest** (A3b.1, #8157; D14.1, D24.9): the tree
/// manifest step 8 keeps at `<state>/trash/<mark>.manifest`, which names every path of the
/// folder, sits under the trash's read denial, judged by the Linux sandbox's own reading of the
/// profile purlis's wrap starts a chat under, on the macOS profile and on Linux's: it is neither
/// read, written, made nor removed.
#[cfg(unix)]
#[test]
fn a_chat_cannot_read_the_kept_manifest() {
    use purlis_linux_sandbox::profile::{FileOp, Kind, Op, Profile};
    let plane = tempfile::tempdir().expect("a plane");
    let mark = ulid::Ulid::from_parts(1_764_000_000_000, 5);
    for os in [Os::MacOs, Os::Linux] {
        let on = machine(os);
        let denied = Denied::of(plane.path(), &on);
        let profile = seatbelt::profile(
            &denied.paths,
            &seatbelt::Own::default(),
            &plane.path().join("workspaces/alpha"),
            std::path::Path::new("/private/tmp/chat"),
            &[4040],
            None,
        )
        .expect("a profile");
        let read = Profile::parse(&profile).expect("the Linux sandbox reads it");
        let may = |what, path: &std::path::Path| {
            read.allows(&Op::File {
                what,
                path,
                kind: Kind::Regular,
            })
        };
        let homes = Homes::data_homes(&on);
        assert!(!homes.is_empty(), "{os:?}: no data home");
        for data in homes {
            let state = super::real(&crate::appstate::in_data(&data, plane.path()));
            let kept = state
                .join(crate::sweep::TRASH)
                .join(crate::sweep::trash::manifest_name(mark));
            for what in [
                FileOp::ReadData,
                FileOp::WriteData,
                FileOp::Create,
                FileOp::Unlink,
            ] {
                assert!(
                    !may(what, &kept),
                    "{os:?}: {} of {} is allowed",
                    what.name(),
                    kept.display()
                );
            }
        }
    }
}

#[test]
fn every_spelling_of_the_data_home_is_held() {
    // #3718: each folder the data home could be, there or not, under either name.
    let on = machine(Os::Linux);
    let share = on.home.as_ref().expect("a home").join(".local/share");
    let denied = Denied::of(tempfile::tempdir().expect("a plane").path(), &on);
    for name in ["purlis", "charter"] {
        let data = share.join(name);
        assert!(!data.exists());
        for (path, reach) in [
            (data.join(crate::appstate::DIR), Reach::AndBelow),
            (data.join(crate::appstate::DIR), Reach::Itself),
            (data.clone(), Reach::Itself),
        ] {
            assert!(
                denied.paths.iter().any(|it| it.path == path
                    && it.reach == reach
                    && it.access == Access::Write
                    && it.class == Class::Integrity),
                "{path:?} {reach:?}: {:?}",
                denied.paths
            );
        }
    }
}

// -------------------------------------------------------------------------------------
// A repository's git folder, held as a whole
// -------------------------------------------------------------------------------------

/// A plane that turned the sandbox on, with a repository at its top, a nested one with a
/// submodule, a linked worktree of the nested one five folders down (as a workspace keeps its
/// branch folders), and a folder outside it, listed as one chats may be granted, that holds
/// another. Each path as the test lays it out.
struct Repositories {
    plane: tempfile::TempDir,
    granted: tempfile::TempDir,
}

impl Repositories {
    fn laid_out() -> Self {
        let plane = plane_saying(ON);
        let granted = tempfile::tempdir().expect("a folder chats may be granted");
        let repository = |at: &std::path::Path| {
            for dir in [
                "objects/pack",
                "refs/heads",
                "logs/refs/heads",
                "hooks",
                "info",
            ] {
                std::fs::create_dir_all(at.join(".git").join(dir)).expect("a git folder");
            }
            std::fs::write(at.join(".git/HEAD"), "ref: refs/heads/main\n").expect("HEAD");
            std::fs::write(at.join(".git/config"), "[core]\n\tbare = false\n").expect("config");
        };
        repository(plane.path());
        let nested = plane.path().join("ws/app/repo");
        repository(&nested);
        std::fs::create_dir_all(nested.join(".git/modules/x")).expect("a submodule's git folder");
        std::fs::write(nested.join(".git/modules/x/HEAD"), "ref: refs/heads/main\n")
            .expect("its HEAD");
        std::fs::create_dir_all(nested.join(".git/worktrees/b")).expect("a worktree record");
        std::fs::write(nested.join(".git/worktrees/b/HEAD"), "ref: refs/heads/b\n").expect("HEAD");
        std::fs::write(nested.join(".git/worktrees/b/commondir"), "../..\n").expect("commondir");
        let branch = plane.path().join("workspaces/w/.worktrees/repo/b");
        std::fs::create_dir_all(&branch).expect("a branch folder");
        std::fs::write(
            branch.join(".git"),
            format!("gitdir: {}\n", nested.join(".git/worktrees/b").display()),
        )
        .expect("its .git file");
        repository(&granted.path().join("other"));
        local::list_grantable(plane.path(), granted.path()).expect("listed");
        Self { plane, granted }
    }

    fn at(&self, rel: &str) -> std::path::PathBuf {
        self.plane.path().join(rel)
    }

    /// The path whose denial holds each git folder.
    fn pins(&self) -> Vec<std::path::PathBuf> {
        vec![
            self.at(".git/config"),
            self.at("ws/app/repo/.git/config"),
            self.at("ws/app/repo/.git/modules/x/config"),
            self.at("workspaces/w/.worktrees/repo/b/.git"),
            self.granted.path().join("other/.git/config"),
        ]
    }

    /// The repositories with a `.git` directory.
    fn clones(&self) -> Vec<std::path::PathBuf> {
        vec![
            self.plane.path().to_path_buf(),
            self.at("ws/app/repo"),
            self.granted.path().join("other"),
        ]
    }

    /// The settings a Claude Code chat in the plane starts with, compiled as a start compiles
    /// them, at the full sandbox; and at the floor, from the same denials.
    fn claude_settings(&self) -> Vec<(Level, claude::Settings)> {
        let machine = machine(Os::MacOs);
        let applied =
            compiled_anyway(Harness::ClaudeCode, self.plane.path(), &machine).expect("compiles");
        let Form::ClaudeCode(full) = applied.form_in(Some(self.plane.path())) else {
            panic!("not Claude Code's settings");
        };
        let mut floor = compiled(
            Denied {
                git_folder_pins: git_folder_pins_of(self.plane.path()),
                ..Denied::of(self.plane.path(), &machine)
            },
            Os::MacOs,
        );
        floor.level = Level::Floor;
        let floor = claude::settings(&floor).expect("compiles");
        vec![(Level::Full, full), (Level::Floor, floor)]
    }
}

/// What Claude Code's `denyWrite` `entry` holds, as its profile builder reads one, as
/// `tools/seatbelt-case.sh` describes it: `**/` any folders or none, `**` anything, `*` and `?`
/// within one name, a `[...]` class kept, and what is below the entry held with it. A relative
/// entry is read as matching at any depth, which holds at least as much as Claude Code does.
fn claude_entry_pattern(entry: &str) -> regex::Regex {
    let (mut pattern, body) = match entry.strip_prefix('/') {
        Some(_) => (String::from("^"), entry),
        None => (
            String::from("^/(.*/)?"),
            entry.strip_prefix("**/").unwrap_or(entry),
        ),
    };
    let chars: Vec<char> = body.chars().collect();
    let mut at = 0;
    while at < chars.len() {
        let rest: String = chars[at..].iter().collect();
        if rest.starts_with("**/") {
            pattern.push_str("(.*/)?");
            at += 3;
        } else if rest.starts_with("**") {
            pattern.push_str(".*");
            at += 2;
        } else if chars[at] == '*' {
            pattern.push_str("[^/]*");
            at += 1;
        } else if chars[at] == '?' {
            pattern.push_str("[^/]");
            at += 1;
        } else if chars[at] == '[' {
            let end = chars[at..]
                .iter()
                .position(|c| *c == ']')
                .map_or(chars.len(), |end| at + end + 1);
            pattern.extend(&chars[at..end]);
            at = end;
        } else {
            pattern.push_str(&regex::escape(&chars[at].to_string()));
            at += 1;
        }
    }
    pattern.push_str("(/.*)?$");
    regex::Regex::new(&pattern).expect("a pattern")
}

/// Claude Code's `denyWrite`, each entry as written.
fn deny_write_as_written(settings: &claude::Settings) -> Vec<String> {
    settings.sandbox["filesystem"]["denyWrite"]
        .as_array()
        .expect("a list")
        .iter()
        .map(|it| it.as_str().expect("a path").to_owned())
        .collect()
}

#[test]
fn every_repository_s_git_folder_is_found_as_a_chat_starts() {
    let repositories = Repositories::laid_out();
    let pins = git_folder_pins_of(repositories.plane.path());
    for pin in repositories.pins() {
        assert!(pins.contains(&pin), "{pin:?} not in {pins:?}");
    }
    // A `.git` directory is never itself a pin: what is below it is git's to write. Nor is a
    // linked worktree's own record, which `.git/worktrees` holds by name.
    for clone in repositories.clones() {
        assert!(!pins.contains(&clone.join(".git")), "{clone:?}");
    }
    assert!(
        !pins.contains(&repositories.at("ws/app/repo/.git/worktrees/b/config")),
        "{pins:?}"
    );
    // Found for a start alone, never with the denials every caller reads.
    assert_eq!(
        Denied::of(repositories.plane.path(), &machine(Os::MacOs)).git_folder_pins,
        Vec::<std::path::PathBuf>::new()
    );
}

/// Measured where it ships by `claude_codes_own_sandbox_holds_the_settings_purlis_writes`
/// (`tools/seatbelt-case.sh --here`): the git folders stay where they are, and git still works.
#[test]
fn a_claude_code_chat_denies_a_path_in_each_repository_s_git_folder() {
    let repositories = Repositories::laid_out();
    for (level, settings) in repositories.claude_settings() {
        let deny_write = deny_write_as_written(&settings);
        for pin in repositories.pins() {
            // As a plain path, never a glob: Claude Code pins every folder above a denied path,
            // so the git folder and the folders that hold it stay where they are.
            for name in [pin.clone(), super::real(&pin)] {
                let shown = name.display().to_string();
                assert!(deny_write.contains(&shown), "{level:?}: {shown} not denied");
                // The Edit tool's rules need no pin, so a glob may hold it there (#8532, #11065).
                assert!(settings.keeps("Edit", &name), "{level:?}: {shown}");
            }
        }
    }
}

#[test]
fn git_still_writes_what_is_inside_a_held_git_folder() {
    // Claude Code's `denyWrite` holds a path and what is below it, so no entry may hold a git
    // folder, or what git writes in it, in ordinary work: a commit, a branch, a checkout, a
    // fetch, a gc, a submodule's update.
    let repositories = Repositories::laid_out();
    for (level, settings) in repositories.claude_settings() {
        let deny_write: Vec<(String, regex::Regex)> = deny_write_as_written(&settings)
            .into_iter()
            .map(|entry| {
                let pattern = claude_entry_pattern(&entry);
                (entry, pattern)
            })
            .collect();
        let holding = |path: &std::path::Path| -> Vec<String> {
            let mut out = Vec::new();
            for name in [path.to_path_buf(), super::real(path)] {
                let name = name.display().to_string();
                out.extend(
                    deny_write
                        .iter()
                        .filter(|(_, pattern)| pattern.is_match(&name))
                        .map(|(entry, _)| entry.clone()),
                );
            }
            out
        };
        for repo in repositories.clones() {
            // The control: what git does not write in ordinary work is held, as read here.
            for kept in [".git/config", ".git/hooks/pre-commit"] {
                let path = repo.join(kept);
                assert!(!holding(&path).is_empty(), "{level:?}: {path:?} not held");
            }
            // The project root's git folder is the app's to write, so the form a chat is armed
            // with holds it whole ([`roots_git_held`]); the floor here is compiled without it.
            if repo == repositories.plane.path() {
                if level == Level::Full {
                    for written in [".git", ".git/index.lock", ".git/refs/heads/main"] {
                        let path = repo.join(written);
                        assert!(!holding(&path).is_empty(), "{level:?}: {path:?} not held");
                    }
                }
                continue;
            }
            for written in [
                ".git",
                ".git/objects",
                ".git/objects/ab/cdef",
                ".git/objects/pack/pack-1.pack",
                ".git/refs/heads/main",
                ".git/refs/remotes/origin/main",
                ".git/index",
                ".git/index.lock",
                ".git/HEAD",
                ".git/ORIG_HEAD",
                ".git/FETCH_HEAD",
                ".git/COMMIT_EDITMSG",
                ".git/packed-refs",
                ".git/logs/HEAD",
                ".git/logs/refs/heads/main",
                ".git/modules/x/objects/ab/cdef",
                ".git/modules/x/refs/heads/main",
                ".git/modules/x/index",
                ".git/modules/x/HEAD",
            ] {
                let path = repo.join(written);
                let held = holding(&path);
                assert!(held.is_empty(), "{level:?}: {path:?} held by {held:?}");
            }
            // A new linked worktree's record is held by the name `.git/worktrees` alone, as it was:
            // no path in a git folder adds to it.
            let record = repo.join(".git/worktrees/new/HEAD");
            for entry in holding(&record) {
                assert!(
                    claude::uncased(&entry).ends_with(".git/worktrees"),
                    "{level:?}: {record:?} held by {entry}"
                );
            }
        }
    }
}

#[test]
fn a_wrapped_chat_is_compiled_as_before_whatever_git_folders_are_found() {
    // Codex and opencode run in purlis's own wrap, which holds every `.git` by itself already
    // (`Reach::Itself`): what it compiles does not change with the git folders found.
    let repositories = Repositories::laid_out();
    let without = Denied::of(repositories.plane.path(), &machine(Os::MacOs));
    let with = Denied {
        git_folder_pins: git_folder_pins_of(repositories.plane.path()),
        ..without.clone()
    };
    assert!(!with.git_folder_pins.is_empty());
    for os in [Os::MacOs, Os::Linux] {
        assert_eq!(
            codex::wrap(&compiled(with.clone(), os)),
            codex::wrap(&compiled(without.clone(), os)),
            "{os:?}"
        );
        assert_eq!(
            opencode::wrap(&compiled(with.clone(), os)),
            opencode::wrap(&compiled(without.clone(), os)),
            "{os:?}"
        );
    }
}

#[test]
fn a_plane_with_no_repository_has_no_git_folder_pins() {
    let plane = plane_saying(ON);
    assert_eq!(
        git_folder_pins_of(plane.path()),
        Vec::<std::path::PathBuf>::new()
    );
}

#[test]
fn a_block_on_a_git_folder_or_a_folder_above_one_is_known_as_kept_in_place() {
    let repositories = Repositories::laid_out();
    let root = repositories.plane.path();
    for path in [
        repositories.at("ws/app/repo/.git"),
        repositories.at("ws/app/repo/.GIT"),
        repositories.at("ws/app/repo"),
        repositories.at("ws/app"),
        repositories.at("workspaces/w/.worktrees/repo/b/.git"),
        repositories.at("workspaces/w/.worktrees/repo/b"),
        repositories.at("ws/app/repo/.git/modules"),
        repositories.granted.path().join("other/.git"),
        super::real(&repositories.at("ws/app/repo")),
    ] {
        assert!(grant::keeps_git_folder(&path, root, true), "{path:?}");
    }
    for path in [
        repositories.at("ws/app/repo/.git/index"),
        repositories.at("ws/app/repo/src"),
        repositories.at("ws/app/beside"),
        repositories.at("ws/app/repo/.git/worktrees/new"),
    ] {
        assert!(!grant::keeps_git_folder(&path, root, true), "{path:?}");
    }
    // A spelling in another case is the same folder only where names are folded. Where the
    // disk folds them itself (macOS's), `.GIT` IS the git folder, resolved to it on disk, so
    // it is kept whatever the caller says; only a disk that does not fold them has another
    // folder by that name.
    let other_case = repositories.at("ws/app/repo/.GIT");
    let disk_folds = other_case.exists();
    assert_eq!(
        grant::keeps_git_folder(&other_case, root, false),
        disk_folds,
        "{other_case:?}"
    );
}

#[cfg(unix)]
#[test]
fn a_chat_writes_none_of_the_programs_a_cluster_pools_kubectl_runs_nor_their_package() {
    // A machine whose config home holds one cluster pool, its kubectl a link into a keg.
    let config = tempfile::tempdir().expect("a config home");
    let keg = config.path().join("Cellar/kubernetes-cli/1.36.0/bin");
    std::fs::create_dir_all(&keg).expect("a keg");
    std::fs::write(keg.join("kubectl"), "#!/bin/sh\n").expect("kubectl");
    let bin = config.path().join("bin");
    std::fs::create_dir_all(&bin).expect("a bin");
    std::os::unix::fs::symlink(keg.join("kubectl"), bin.join("kubectl")).expect("a link");
    let named = bin.join("kubectl");
    let folder =
        purlis_same_user::PrivateDirectory::open(&crate::machine::dir(config.path())).unwrap();
    let file = serde_json::json!({ "version": 1, "runners": [], "pools": [{
        "name": "team", "kind": "cluster", "kubeconfig": "/nonexistent-home/op/.kube/config",
        "context": "team", "pool": "default", "namespace": "ada",
        "operatorKey": format!("ed25519:{}", "ab".repeat(32)),
        "cluster": "3e9a4b2c-7d10-4f5e-8a6b-9c0d1e2f3a4b",
        "holds": [named.display().to_string(), super::real(&keg.join("kubectl")).display().to_string()],
    }]});
    folder
        .replace_file(crate::machine::RUNNERS_FILE, file.to_string().as_bytes())
        .unwrap();
    let machine = Machine {
        env: crate::secrets::Env::of(&[("XDG_CONFIG_HOME", &config.path().display().to_string())]),
        // Not under `/home`: on macOS that is an autofs mount, where every name that is not there
        // costs a trip to the automounter, and a start resolves hundreds of them (T1-46).
        home: Some(std::path::PathBuf::from("/nonexistent-home/op")),
        os: Os::Linux,
    };
    let plane = tempfile::tempdir().expect("a plane");
    let denied = Denied::of(plane.path(), &machine);
    let held = |path: &std::path::Path, reach: Reach| {
        denied.paths.iter().any(|it| {
            it.class == Class::LaterCode
                && it.access == Access::Write
                && it.path == path
                && it.reach == reach
        })
    };
    assert!(held(&named, Reach::Itself), "{:?}", denied.paths);
    assert!(
        held(&super::real(&keg.join("kubectl")), Reach::Itself),
        "{:?}",
        denied.paths
    );
    assert!(
        held(
            &super::real(&config.path().join("Cellar/kubernetes-cli")),
            Reach::AndBelow
        ),
        "{:?}",
        denied.paths
    );
}

/// A pool's plugin whose package is a folder inside the chat's project is held with all below
/// it, as one anywhere else is: the chat writes the rest of its project, never that package.
#[cfg(unix)]
#[test]
fn a_cluster_pools_program_whose_package_is_inside_the_project_is_held_with_its_package() {
    let config = tempfile::tempdir().expect("a config home");
    let plane = tempfile::tempdir().expect("a plane");
    let project = super::real(plane.path());
    let package = project.join("tools").join("kube");
    std::fs::create_dir_all(&package).expect("a package");
    let plugin = package.join("plugin");
    std::fs::write(&plugin, "#!/bin/sh\n").expect("a plugin");
    let folder =
        purlis_same_user::PrivateDirectory::open(&crate::machine::dir(config.path())).unwrap();
    let file = serde_json::json!({ "version": 1, "runners": [], "pools": [{
        "name": "team", "kind": "cluster", "kubeconfig": "/nonexistent-home/op/.kube/config",
        "context": "team", "pool": "default", "namespace": "ada",
        "operatorKey": format!("ed25519:{}", "ab".repeat(32)),
        "cluster": "3e9a4b2c-7d10-4f5e-8a6b-9c0d1e2f3a4b",
        "holds": [plugin.display().to_string()],
    }]});
    folder
        .replace_file(crate::machine::RUNNERS_FILE, file.to_string().as_bytes())
        .unwrap();
    let machine = Machine {
        env: crate::secrets::Env::of(&[("XDG_CONFIG_HOME", &config.path().display().to_string())]),
        home: None,
        os: Os::Linux,
    };
    let denied = Denied::of(&project, &machine);
    let held = |path: &std::path::Path, reach: Reach| {
        denied.paths.iter().any(|it| {
            it.class == Class::LaterCode
                && it.access == Access::Write
                && it.path == path
                && it.reach == reach
        })
    };
    assert!(held(&plugin, Reach::Itself), "{:?}", denied.paths);
    assert!(held(&package, Reach::AndBelow), "{:?}", denied.paths);
    assert!(
        !denied.paths.iter().any(|it| it.path == project),
        "the project itself is the chat's: {:?}",
        denied.paths
    );
}

#[cfg(unix)]
#[test]
fn a_cluster_pools_program_whose_package_would_be_the_home_or_above_it_is_held_alone() {
    // A pool an earlier purlis added, its plugins straight in the home and in the folder above
    // it: their packages would be the home itself and a folder above it.
    let config = tempfile::tempdir().expect("a config home");
    let above = super::real(config.path());
    let home = above.join("op");
    std::fs::create_dir_all(&home).expect("a home");
    let in_home = home.join("plugin");
    let above_home = above.join("plugin");
    for program in [&in_home, &above_home] {
        std::fs::write(program, "#!/bin/sh\n").expect("a plugin");
    }
    let folder =
        purlis_same_user::PrivateDirectory::open(&crate::machine::dir(config.path())).unwrap();
    let file = serde_json::json!({ "version": 1, "runners": [], "pools": [{
        "name": "team", "kind": "cluster", "kubeconfig": "/nonexistent-home/op/.kube/config",
        "context": "team", "pool": "default", "namespace": "ada",
        "operatorKey": format!("ed25519:{}", "ab".repeat(32)),
        "cluster": "3e9a4b2c-7d10-4f5e-8a6b-9c0d1e2f3a4b",
        "holds": [in_home.display().to_string(), above_home.display().to_string()],
    }]});
    folder
        .replace_file(crate::machine::RUNNERS_FILE, file.to_string().as_bytes())
        .unwrap();
    let machine = Machine {
        env: crate::secrets::Env::of(&[("XDG_CONFIG_HOME", &config.path().display().to_string())]),
        home: Some(home.clone()),
        os: Os::Linux,
    };
    let plane = tempfile::tempdir().expect("a plane");
    let denied = Denied::of(plane.path(), &machine);
    let held = |path: &std::path::Path, reach: Reach| {
        denied.paths.iter().any(|it| {
            it.class == Class::LaterCode
                && it.access == Access::Write
                && it.path == path
                && it.reach == reach
        })
    };
    assert!(held(&in_home, Reach::Itself), "{:?}", denied.paths);
    assert!(held(&above_home, Reach::Itself), "{:?}", denied.paths);
    for wide in [&home, &above] {
        assert!(
            !denied.paths.iter().any(|it| it.class == Class::LaterCode
                && it.path == *wide
                && it.reach == Reach::AndBelow),
            "{} held with all below it: {:?}",
            wide.display(),
            denied.paths
        );
    }
}

/// A chat's start reads its whole denied list against its ground, several times for each
/// harness the picker offers: each name is folded once, however many pairs are compared, so the
/// check takes time in proportion to the two lists and not to their product.
#[test]
fn the_ground_check_folds_each_name_once_however_many_pairs_it_compares() {
    let base = tempfile::tempdir().expect("a base");
    let base = base.path().canonicalize().expect("the base");
    let root = base.join("plane");
    std::fs::create_dir_all(&root).expect("the plane");
    let ground = ground(&root, Some(&base));
    let denied: Vec<Denial> = (0..200)
        .map(|i| {
            later_code(
                &format!("{}/Tools/tool-{i}/config", base.display()),
                "/f",
                "./x",
            )
        })
        .collect();

    let before = crate::casefold::folds_made();
    assert!(covering(&denied, &ground).is_none());
    let made = crate::casefold::folds_made() - before;

    // Every spelling of every name, once: no more than eight of each.
    let names = denied.len() + ground.len();
    assert!(made <= names * 8, "{made} folds for {names} names");
}

/// **A chat brought back after a quit may read the folder its last run kept** (#5827): its wake
/// line names the file the rest of a shell's output is in, in the earlier run's own temporary
/// folder kept aside ([`crate::ownwork::kept`]). Reading it needs no grant, since reads are
/// allowed but where denied, and nothing denies a kept folder; writing it stays refused, as
/// every folder that is not the chat's own is.
#[test]
fn a_chat_may_read_the_folder_its_last_run_kept_but_not_write_it() {
    use purlis_linux_sandbox::profile::{FileOp, Kind, Op, Profile};
    for os in [Os::MacOs, Os::Linux] {
        let (plane, denied) = denied_with(None, os);
        let profile = seatbelt::profile(
            &denied.paths,
            &seatbelt::Own::default(),
            &plane.path().join("workspaces/alpha"),
            std::path::Path::new("/private/tmp/charter-chat-NeW123"),
            &[4040],
            None,
        )
        .expect("a profile");
        let read = Profile::parse(&profile).expect("the Linux sandbox reads it");
        let output = std::path::Path::new(
            "/private/tmp/charter-chat-OlD123-kept/claude-501/-proj/conv-1/tasks/b1.output",
        );
        let may = |what| {
            read.allows(&Op::File {
                what,
                path: output,
                kind: Kind::Regular,
            })
        };

        assert!(
            may(FileOp::ReadData),
            "{os:?}: the kept output is not readable"
        );
        assert!(
            !may(FileOp::WriteData),
            "{os:?}: the kept output is writable"
        );
    }
}

// ---- R-032: until "purlis decides" is confirmed, every level keeps the harness's own check ----

/// R-032 (S13, a pin): at the full sandbox, at the floor and with the person's confirmed off,
/// on each harness, nothing a chat starts with switches its harness's own check off, so the
/// harness's own checking mode is the one it starts in:
///
/// - its words name no approval policy or bypass that asks nobody
///   ([`crate::dispatchunattended::bypass_in`]), and no `--permission-mode` at all: no level
///   sets one;
/// - Claude Code's `--settings` sets no `permissions.defaultMode` but its own `"default"`;
/// - opencode's config (`OPENCODE_CONFIG_CONTENT`) allows nothing but purlis's own tools, by
///   name.
///
/// The words purlis arms a chat with are checked for every cell first ([`own_check_kept`]):
/// a cell whose traffic goes through purlis's proxy starts it on a local port, which a
/// sandboxed run of the tests may refuse.
#[test]
fn a_chat_at_every_level_starts_with_its_harness_own_check() {
    use crate::dispatchunattended::bypass_found_beside;
    // The app's plugin, with the shim an opencode chat loads: without it, opencode is not armed.
    let plugin = tempfile::tempdir().expect("a plugin");
    let shim = crate::opencode::shim_in(plugin.path());
    std::fs::create_dir_all(shim.parent().expect("its folder")).expect("its folder");
    std::fs::write(&shim, "").expect("the shim");
    let kit = crate::harness::Kit {
        skills: None,
        laid_out: None,
        binary: std::path::Path::new("/app/purlis"),
        plugin: Some(plugin.path()),
        persona: None,
        graded: false,
        judging: false,
        writes_its_piece: false,
        runs_a_shell: false,
        own: &[],
    };
    // A sandboxed Codex chat runs only on a profile for sandboxed chats only (D-88q, as amended
    // 2026-10-15, #2037): its Codex cells run on such a profile, its folder made under a home
    // that is there, as the profile store makes it.
    let codex_home = tempfile::tempdir().expect("a home");
    let codex_machine = Machine {
        home: Some(codex_home.path().to_path_buf()),
        ..machine(Os::MacOs)
    };
    let codex_profile = Homes::of(&codex_machine)
        .profiles
        .expect("a profiles folder")
        .join("codex-sandbox/config");
    {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&codex_profile)
            .expect("the profile's folder");
    }
    let mut cells = Vec::new();
    for harness in [Harness::ClaudeCode, Harness::Codex, Harness::Opencode] {
        for level in ["on", "floor", "off"] {
            let plane = plane_saying(if level == "on" {
                ON_WITHOUT_CACHES
            } else {
                "schema = 1\n"
            });
            if level == "off" {
                std::fs::write(
                    plane.path().join(crate::profiles::LOCAL_FILE),
                    "[sandbox]\nlevel = \"off\"\n",
                )
                .expect("the local file");
                personal::set_by_you(plane.path(), None, Some(personal::Choice::Off))
                    .expect("your off");
            }
            let root = plane.path().canonicalize().expect("a real folder");
            let on = if harness == Harness::Codex {
                codex_machine.clone()
            } else {
                machine(Os::MacOs)
            };
            let decided = decide(harness, &root, &on, &|_| true, None, None);
            let mut applied = match decided {
                Ok(Some(Decided::Sandboxed(applied))) => Some(*applied),
                Ok(Some(Decided::Unsandboxed(_))) if level == "off" => None,
                other => panic!("{harness:?} at {level}: {other:?}"),
            };
            if harness == Harness::Codex
                && let Some(applied) = &mut applied
            {
                applied.on_profile(&signin::ProfileFolders {
                    config: Some(codex_profile.clone()),
                    data: None,
                    sandbox_only: Some("codex-sandbox".to_owned()),
                    state: None,
                    default_config: None,
                });
            }
            assert_eq!(
                applied.as_ref().map(Applied::level),
                match level {
                    "on" => Some(Level::Full),
                    "floor" => Some(Level::Floor),
                    _ => None,
                },
                "{harness:?} at {level}"
            );
            let (armed, env) = match harness.adapter().arm(
                kit,
                Some(&root),
                &crate::harness_plugin::Chosen::new(),
                applied.as_ref(),
            ) {
                crate::harness::StateHooks::ThisSessionOnly { args, env, .. } => (args, env),
                crate::harness::StateHooks::None => panic!("{harness:?} at {level}: unarmed"),
            };
            own_check_kept(harness, level, &armed, &env);
            cells.push((harness, level, plane, root, applied, armed));
        }
    }
    for (harness, level, _plane, root, applied, armed) in cells {
        // The settings purlis wrote are its own: read beside them, never as a profile's.
        let own = armed.clone();
        let line = match &applied {
            None => crate::start::Ready::line(Vec::new(), armed, Vec::new()),
            Some(applied) => {
                // As a start does: a chat whose traffic goes through purlis's proxy is
                // confined first, which starts that proxy on a local port.
                let confinement = if applied.through_purlis_proxy() {
                    applied.confine().expect("confined")
                } else {
                    None
                };
                let line = applied
                    .line(
                        Words {
                            program: harness.name().to_owned(),
                            command: Vec::new(),
                            armed,
                            charters: Vec::new(),
                        },
                        &At {
                            cwd: Some(&root),
                            confinement: confinement.as_ref(),
                            ..At::default()
                        },
                    )
                    .unwrap_or_else(|why| panic!("{harness:?} at {level}: {why}"));
                line.args
            }
        };
        assert_eq!(
            bypass_found_beside(&line, &own),
            None,
            "{harness:?} at {level}: {line:?}"
        );
        assert!(
            !names_a_permission_mode(&line),
            "{harness:?} at {level}: {line:?}"
        );
    }
}

/// Whether `words` name Claude Code's `--permission-mode`, spaced or attached.
fn names_a_permission_mode(words: &[String]) -> bool {
    words
        .iter()
        .any(|word| word == "--permission-mode" || word.starts_with("--permission-mode="))
}

/// R-032's checks on the words and variables purlis arms a chat with: no `--permission-mode`,
/// no `permissions.defaultMode` in Claude Code's `--settings`, and nothing but purlis's own tools
/// allowed in opencode's config.
fn own_check_kept(harness: Harness, level: &str, armed: &[String], env: &[(String, String)]) {
    let cell = format!("{harness:?} at {level}");
    assert!(!names_a_permission_mode(armed), "{cell}: {armed:?}");
    let settings: Vec<serde_json::Value> = armed
        .iter()
        .zip(armed.iter().skip(1))
        .filter(|(flag, _)| *flag == "--settings")
        .map(|(_, json)| serde_json::from_str(json).expect("--settings is JSON"))
        .collect();
    if harness == Harness::ClaudeCode {
        assert_eq!(settings.len(), 1, "{cell}: one --settings");
    }
    for settings in &settings {
        // **What purlis's own armed settings may hold** (#7165, round 3): the `--settings`
        // exemption is whole, so this is what keeps a regression in them from passing.
        let object = settings.as_object().expect("--settings is an object");
        assert!(
            object.get("hooks").is_some_and(|hooks| hooks.is_object()),
            "{cell}: purlis's own hooks are present: {settings}"
        );
        for key in ["disableAllHooks", "allowManagedHooksOnly"] {
            assert!(!object.contains_key(key), "{cell}: {key} in {settings}");
        }
        assert_ne!(
            settings.pointer("/permissions/defaultMode"),
            Some(&serde_json::json!("bypassPermissions")),
            "{cell}: {settings}"
        );
        // `allow` holds purlis's own tools and commands; the one broad rule is the bare `Bash`
        // the wrap allows where it holds the commands, never a spelling of it with a pattern.
        for rule in settings
            .pointer("/permissions/allow")
            .and_then(serde_json::Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(serde_json::Value::as_str)
        {
            assert!(
                rule == "Bash" || !crate::dispatchunattended::is_broad_bash_allow(rule),
                "{cell}: allow {rule:?} in {settings}"
            );
        }
        // Claude Code's own checking mode, `"default"`, is the one tightening a level may set.
        let mode = settings.pointer("/permissions/defaultMode");
        assert!(
            mode.is_none_or(|mode| mode == "default"),
            "{cell}: {settings}"
        );
    }
    let config: Vec<serde_json::Value> = env
        .iter()
        .filter(|(name, _)| name == crate::opencode::CONFIG_ENV)
        .map(|(_, json)| serde_json::from_str(json).expect("opencode's config is JSON"))
        .collect();
    if harness == Harness::Opencode {
        assert_eq!(
            config.len(),
            1,
            "{cell}: one {}",
            crate::opencode::CONFIG_ENV
        );
    }
    let own = format!("{}_", crate::chattools::SERVER);
    for config in &config {
        match config.get("permission") {
            None => {}
            Some(serde_json::Value::Object(permission)) => {
                for (key, rule) in permission {
                    assert!(
                        rule.is_object()
                            || rule == "deny"
                            || rule == "ask"
                            || key.starts_with(&own),
                        "{cell}: opencode's {key} is {rule}, in {config}"
                    );
                    if let Some(rules) = rule.as_object() {
                        assert!(
                            rules.values().all(|one| one != "allow"),
                            "{cell}: opencode's {key} allows, in {config}"
                        );
                    }
                }
            }
            Some(other) => panic!("{cell}: opencode's permission is {other}, in {config}"),
        }
    }
}

/// **A chat held from clusters reads no kubeconfig of the person's** (Pool setup's Get help,
/// #4497): `~/.kube` and every file `KUBECONFIG` names are denied, read and write, so the chat
/// holds no sign-in to change a pool with. Any other chat is left as it was.
#[test]
fn a_chat_held_from_clusters_reads_no_kubeconfig_of_the_persons() {
    let plane = tempfile::tempdir().expect("a plane");
    let machine = Machine {
        env: crate::secrets::Env::of(&[(
            "KUBECONFIG",
            "/nonexistent-home/op/work/team.yaml:/srv/kube/admin.conf",
        )]),
        home: Some(std::path::PathBuf::from("/nonexistent-home/op")),
        os: Os::Linux,
    };
    let kubeconfigs = [
        std::path::PathBuf::from("/nonexistent-home/op/.kube"),
        std::path::PathBuf::from("/nonexistent-home/op/work/team.yaml"),
        std::path::PathBuf::from("/srv/kube/admin.conf"),
    ];
    let held = super::policy::holding_from_clusters(|| Denied::of(plane.path(), &machine));
    let denied = paths(&held, Class::HumanPowers, Access::ReadWrite);
    for kubeconfig in &kubeconfigs {
        assert!(denied.contains(kubeconfig), "{kubeconfig:?}: {denied:?}");
    }
    let unheld = paths(
        &Denied::of(plane.path(), &machine),
        Class::HumanPowers,
        Access::ReadWrite,
    );
    assert!(!unheld.contains(&kubeconfigs[0]), "{unheld:?}");
}

/// **A chat neither reads nor writes the files a pool over Docker's TLS API names** (#6267): its
/// CA, its client certificate and a client key kept where it is, each by its name and by its
/// real path, as the cluster pools' copies of their kubeconfigs are held.
#[cfg(unix)]
#[test]
fn a_chat_neither_reads_nor_writes_a_tls_pools_ca_cert_or_key_file() {
    let config = tempfile::tempdir().expect("a config home");
    let docker = config.path().join("docker-files");
    std::fs::create_dir_all(&docker).expect("a folder for the files");
    let linked = config.path().join("dot-docker");
    std::os::unix::fs::symlink(&docker, &linked).expect("a link to it");
    let (ca, cert, key) = (
        linked.join("ca.pem"),
        linked.join("cert.pem"),
        linked.join("key.pem"),
    );
    let folder =
        purlis_same_user::PrivateDirectory::open(&crate::machine::dir(config.path())).unwrap();
    let file = serde_json::json!({ "version": 1, "runners": [], "pools": [{
        "name": "box", "kind": "remote-docker",
        "image": format!("ghcr.io/purlis/purlis-runner@sha256:{}", "0".repeat(64)),
        "route": "tcp://box:2376",
        "tls": { "ca": ca, "cert": cert, "key": key },
        "pin": { "ca": format!("sha256:{}", "ab".repeat(32)), "engine": "ABCD:EFGH:IJKL" },
    }]});
    folder
        .replace_file(crate::machine::RUNNERS_FILE, file.to_string().as_bytes())
        .unwrap();
    assert_eq!(
        crate::runners::pools(config.path()).map(|pools| pools.len()),
        Ok(1),
        "the pool row is read"
    );
    let machine = Machine {
        env: crate::secrets::Env::of(&[("XDG_CONFIG_HOME", &config.path().display().to_string())]),
        home: Some(std::path::PathBuf::from("/nonexistent-home")),
        os: Os::Linux,
    };
    let plane = tempfile::tempdir().expect("a plane");
    let denied = Denied::of(plane.path(), &machine);
    let held = |path: &std::path::Path| {
        denied.paths.iter().any(|it| {
            it.class == Class::HumanPowers && it.access == Access::ReadWrite && it.path == path
        })
    };
    for named in [&ca, &cert, &key] {
        assert!(held(named), "{named:?}: {:?}", denied.paths);
        assert!(held(&super::real(named)), "{named:?} by its real path");
    }
    let unread = super::kept_from_reading(plane.path(), &machine).unwrap();
    assert!(
        unread.contains(&key),
        "the window's own reads keep the key too"
    );
    // The profile a chat starts under denies each file's reads and writes.
    let profile = seatbelt::profile(
        &denied.paths,
        &seatbelt::Own::default(),
        plane.path(),
        std::path::Path::new("/private/tmp/chat"),
        &[4040],
        None,
    )
    .expect("a profile");
    for named in [&ca, &cert, &key] {
        for path in [named.clone(), super::real(named)] {
            for rule in held_rules(&path, Access::ReadWrite, false) {
                assert!(profile.contains(&rule), "{rule} missing:\n{profile}");
            }
        }
    }
}

/// #6472: **what the window compares of the TLS pools is every file a chat's sandbox holds
/// for them**, by name and by real path, as [`a_chat_neither_reads_nor_writes_a_tls_pools_ca_cert_or_key_file`]
/// holds them; but for purlis's own copies of a Docker context's files, whose whole folder
/// every chat's sandbox holds whatever the pools name, so a pool naming them leaves no chat
/// behind.
#[cfg(unix)]
#[test]
fn the_tls_pool_files_a_restart_ask_compares_are_named_and_real_but_never_purlis_own_copies() {
    let config = tempfile::tempdir().expect("a config home");
    let docker = config.path().join("docker-files");
    std::fs::create_dir_all(&docker).expect("a folder for the files");
    let linked = config.path().join("dot-docker");
    std::os::unix::fs::symlink(&docker, &linked).expect("a link to it");
    let copies = crate::dockercontext::kept_tls_dir(config.path()).join("ab".repeat(32));
    let tls = |ca: &std::path::Path, cert: &std::path::Path, key: &std::path::Path| serde_json::json!({ "ca": ca, "cert": cert, "key": key });
    let pool = |name: &str, tls: serde_json::Value| {
        serde_json::json!({
            "name": name, "kind": "remote-docker",
            "image": format!("ghcr.io/purlis/purlis-runner@sha256:{}", "0".repeat(64)),
            "route": format!("tcp://{name}:2376"),
            "tls": tls,
            "pin": { "ca": format!("sha256:{}", "ab".repeat(32)), "engine": "ABCD:EFGH:IJKL" },
        })
    };
    let (ca, cert, key) = (
        linked.join("ca.pem"),
        linked.join("cert.pem"),
        linked.join("key.pem"),
    );
    let folder =
        purlis_same_user::PrivateDirectory::open(&crate::machine::dir(config.path())).unwrap();
    let file = serde_json::json!({ "version": 1, "runners": [], "pools": [
        pool("box", tls(&ca, &cert, &key)),
        pool("context-box", tls(
            &copies.join("ca.pem"),
            &copies.join("cert.pem"),
            &copies.join("key.pem"),
        )),
    ]});
    folder
        .replace_file(crate::machine::RUNNERS_FILE, file.to_string().as_bytes())
        .unwrap();
    let machine = Machine {
        env: crate::secrets::Env::of(&[("XDG_CONFIG_HOME", &config.path().display().to_string())]),
        home: Some(std::path::PathBuf::from("/nonexistent-home")),
        os: Os::Linux,
    };
    let compared = super::tls_pool_files(&machine);
    let mut wanted = Vec::new();
    for named in [&ca, &cert, &key] {
        wanted.push(named.clone());
        wanted.push(super::real(named));
    }
    wanted.dedup();
    assert_eq!(
        compared, wanted,
        "each file by name and real path, no copy of purlis's"
    );
    assert_eq!(
        super::tls_pool_files_named(&machine),
        [ca.clone(), cert.clone(), key.clone()],
        "by name alone, no copy of purlis's"
    );
    assert!(
        Denied::of(tempfile::tempdir().unwrap().path(), &machine)
            .paths
            .iter()
            .any(|it| it.path == crate::dockercontext::kept_tls_dir(config.path())),
        "the copies' folder is held from every chat whatever the pools name"
    );
}

// -------------------------------------------------------------------------------------
// A project's shared compile cache (Q324, #6388, #3560): sccache, only where the project's
// file declares it, only the resolved program judged at each start, only for the chat's
// sandboxed commands, and only its own persona's folder and its own socket
// -------------------------------------------------------------------------------------

/// A folder outside every temp folder a chat may write, beside this test's own program, holding
/// a program at `name` (`bin/sccache`, say) with `mode`, its folder `0755`.
fn program_moded(name: &str, mode: u32) -> (tempfile::TempDir, StdPathBuf) {
    use std::os::unix::fs::PermissionsExt;
    let beside = std::env::current_exe()
        .expect("this test's program")
        .parent()
        .expect("its folder")
        .to_path_buf();
    let dir = tempfile::Builder::new()
        .prefix("compile-cache-")
        .tempdir_in(beside)
        .expect("a folder");
    let program = dir.path().join(name);
    let folder = program.parent().expect("a folder").to_path_buf();
    std::fs::create_dir_all(&folder).expect("its folder");
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o755)).expect("its mode");
    std::fs::write(&program, "#!/bin/sh\n").expect("a program");
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(mode)).expect("its mode");
    (dir, program)
}

/// [`program_moded`] as Homebrew installs a program: writable by nobody.
fn program_outside_temp(name: &str) -> (tempfile::TempDir, StdPathBuf) {
    program_moded(name, 0o555)
}

/// A Mac whose `PATH` finds `sccache` first.
fn mac_finding(sccache: &StdPath) -> Machine {
    let path = format!(
        "{}:/usr/bin:/bin",
        sccache.parent().expect("its folder").display()
    );
    mac_with(&[("PATH", &path)])
}

/// The project's cache home `applied` hands a chat, as compiled.
fn caches_of(applied: &Applied) -> Option<caches::CacheHome> {
    applied.caches.as_deref().cloned()
}

fn compile_cache_policy(on: bool) -> Policy {
    Policy {
        compile_cache: if on {
            compile_cache::CompileCache::Sccache
        } else {
            compile_cache::CompileCache::None
        },
        ..policy_of(&[Preset::Toolchains], true)
    }
}

/// What `harness` starts under in the project at `root`, with the compile cache declared or
/// not, as a chat running as `persona`.
fn compiled_as(
    harness: Harness,
    on: bool,
    root: &StdPath,
    machine: &Machine,
    persona: Option<&str>,
) -> Applied {
    let compiled = Compiled::of(
        &compile_cache_policy(on),
        &Plane::of(None),
        root,
        machine,
        persona,
    );
    applied_of(
        harness,
        compiler(harness).expect("a compiler"),
        &compiled,
        root,
        machine,
    )
    .map(|applied| on_a_profile(applied, machine))
    .expect("compiles")
}

fn claude_settings_of(applied: &Applied) -> claude::Settings {
    match applied.form() {
        Form::ClaudeCode(settings) => settings.clone(),
        other => panic!("not Claude Code's: {other:?}"),
    }
}

/// A project builds with no compile cache unless its file says `compile-cache = "sccache"`:
/// the future policy key `sandbox.compile-cache`, whose default is `"none"`. What cannot be read
/// is refused and read as `"none"`.
#[test]
fn the_compile_cache_is_off_unless_the_projects_file_declares_sccache() {
    assert_eq!(
        Policy::defaults().compile_cache,
        compile_cache::CompileCache::None
    );
    let absent = said("[sandbox]\nmode = \"on\"\n");
    assert_eq!(
        absent.policy.map(|policy| policy.compile_cache),
        Some(compile_cache::CompileCache::None)
    );
    let on = said("[sandbox]\nmode = \"on\"\ncompile-cache = \"sccache\"\n");
    assert_eq!(
        on.policy.map(|policy| policy.compile_cache),
        Some(compile_cache::CompileCache::Sccache)
    );
    assert!(on.refused.is_empty(), "{:?}", on.refused);
    let none = said("[sandbox]\nmode = \"on\"\ncompile-cache = \"none\"\n");
    assert_eq!(
        none.policy.map(|policy| policy.compile_cache),
        Some(compile_cache::CompileCache::None)
    );
    assert!(none.refused.is_empty(), "{:?}", none.refused);
    let other = said("[sandbox]\nmode = \"on\"\ncompile-cache = \"/usr/local/bin/wrap\"\n");
    assert_eq!(
        other.policy.map(|policy| policy.compile_cache),
        Some(compile_cache::CompileCache::None)
    );
    assert_eq!(
        other.refused,
        [Refusal::CompileCacheUnknown(
            "\"/usr/local/bin/wrap\"".to_owned()
        )]
    );
    assert_eq!(
        other.refused[0].to_string(),
        "sandbox.compile-cache in charter.toml is \"/usr/local/bin/wrap\", which is not \"none\" \
         or \"sccache\"; chats build with no compile cache until it is one"
    );
    assert_eq!(other.refused[0].key(), ["sandbox", "compile-cache"]);
}

/// The compile cache is kept only where the project declares it: then the chat's cache home
/// holds it, and Claude Code's settings say so; without the key, neither, on the same machine
/// with the same sccache on its `PATH`.
#[test]
fn the_wrapper_is_kept_only_where_the_project_declares_the_compile_cache() {
    let (_dir, sccache) = program_outside_temp("bin/sccache");
    let machine = mac_finding(&sccache);
    let home = cache_home(&machine, StdPath::new(PROJECT));
    let project = StdPath::new(PROJECT);

    let on = compiled_as(Harness::ClaudeCode, true, project, &machine, None);
    let declared = caches_of(&on)
        .and_then(|caches| caches.sccache)
        .expect("declared");
    assert_eq!(declared.dir, home.join("sccache/full/_none"));
    assert_eq!(declared.conf, home.join("sccache.conf"));
    assert_eq!(
        declared.program(&[]),
        Some(sccache.canonicalize().expect("real"))
    );
    assert!(claude_settings_of(&on).compile_cache);

    let off = compiled_as(Harness::ClaudeCode, false, project, &machine, None);
    assert_eq!(caches_of(&off).and_then(|caches| caches.sccache), None);
    assert!(!claude_settings_of(&off).compile_cache);
    // The person's own `rustc-wrapper` is never what a chat is handed, declared or not.
    assert!(
        !caches_of(&on)
            .expect("caches")
            .cargo_config
            .contains("rustc-wrapper")
    );
}

/// A chat can never point its builds' wrapper at a program of its choosing: only a real file
/// named `sccache`, outside every folder a chat may write, and owned as a program is.
#[test]
fn a_wrapper_that_is_not_the_resolved_sccache_is_refused() {
    let (_dir, sccache) = program_outside_temp("bin/sccache");
    let real = sccache.canonicalize().expect("real");
    assert_eq!(compile_cache::resolved(&sccache, &[]), Some(real.clone()));
    // Any other program, whatever folder it is in.
    let (other, wrapper) = program_outside_temp("bin/rustc-wrap");
    assert_eq!(compile_cache::resolved(&wrapper, &[]), None);
    // A link named sccache to another program is that program.
    let linked = wrapper.with_file_name("sccache");
    std::os::unix::fs::symlink(&wrapper, &linked).expect("a link");
    assert_eq!(compile_cache::resolved(&linked, &[]), None);
    // An sccache where a chat may write, by its path or by its real file's.
    let folder = sccache.parent().expect("its folder").to_path_buf();
    assert_eq!(
        compile_cache::resolved(&sccache, std::slice::from_ref(&folder)),
        None
    );
    let through = other.path().join("through");
    std::os::unix::fs::symlink(&folder, &through).expect("a link");
    assert_eq!(
        compile_cache::resolved(&through.join("sccache"), &[folder]),
        None
    );
    // A relative name, and nothing there.
    assert_eq!(
        compile_cache::resolved(StdPath::new("bin/sccache"), &[]),
        None
    );
    assert_eq!(
        compile_cache::resolved(&other.path().join("bin/missing"), &[]),
        None
    );
    // One its owner, its group or anyone may write, or in a folder others may write.
    for mode in [0o755, 0o775, 0o757] {
        let (_held, moded) = program_moded("bin/sccache", mode);
        assert_eq!(compile_cache::resolved(&moded, &[]), None, "{mode:o}");
    }
    let (open, in_open) = program_outside_temp("bin/sccache");
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(
            open.path().join("bin"),
            std::fs::Permissions::from_mode(0o777),
        )
        .expect("its mode");
    }
    assert_eq!(compile_cache::resolved(&in_open, &[]), None);
    // And a machine whose `PATH` finds only an sccache in the project gets none.
    let project = tempfile::tempdir().expect("a project");
    let bin = project.path().join("bin");
    std::fs::create_dir_all(&bin).expect("its bin");
    std::fs::copy(&sccache, bin.join("sccache")).expect("an sccache in the project");
    let machine = mac_with(&[("PATH", &format!("{}:/usr/bin:/bin", bin.display()))]);
    let applied = compiled_as(Harness::ClaudeCode, true, project.path(), &machine, None);
    let declared = caches_of(&applied)
        .and_then(|caches| caches.sccache)
        .expect("declared");
    let at = At {
        cwd: Some(project.path()),
        hook_socket: None,
        read_here: None,
        confinement: None,
        no_opt_out: false,
        purlis: None,
    };
    assert_eq!(declared.program(&applied.chat_writes(&at)), None);
}

/// The cache's folder is the one more place a chat writes, in the project's cache home, pinned
/// as the others are; and its server's socket in its own temp folder is the one more socket it
/// may bind and reach. Nothing else changes: no loopback port, no other path.
#[test]
fn the_compile_cache_folder_and_socket_are_writable_and_nothing_else_is() {
    let (_dir, sccache) = program_outside_temp("bin/sccache");
    let machine = mac_finding(&sccache);
    let home = cache_home(&machine, StdPath::new(PROJECT));
    let compiled = |on: bool| {
        compiled_as(
            Harness::ClaudeCode,
            on,
            StdPath::new(PROJECT),
            &machine,
            None,
        )
    };
    let (on, off) = (compiled(true), compiled(false));

    let mut more = on.writable();
    for path in off.writable() {
        let at = more
            .iter()
            .position(|one| *one == path)
            .expect("still writable");
        more.remove(at);
    }
    assert_eq!(more, [home.join("sccache/full/_none")]);
    // The folders above it and the config beside it are purlis's, pinned and never written.
    let caches = caches_of(&on).expect("caches");
    for made in [home.join("sccache"), home.join("sccache/full")] {
        assert!(caches.folders().contains(&made), "{}", made.display());
        assert!(!caches.writable().contains(&made), "{}", made.display());
    }
    assert!(!caches.writable().contains(&home.join("sccache.conf")));

    let listed = |applied: &Applied, key: &str| -> Vec<serde_json::Value> {
        claude_sandbox(applied)["filesystem"][key]
            .as_array()
            .cloned()
            .unwrap_or_default()
    };
    let gained = |key: &str| -> Vec<serde_json::Value> {
        let before = listed(&off, key);
        listed(&on, key)
            .into_iter()
            .filter(|one| !before.contains(one))
            .collect()
    };
    let folder = home.join("sccache/full/_none").display().to_string();
    assert_eq!(gained("allowWrite"), [serde_json::json!(folder)]);
    assert_eq!(
        gained("denyWrite"),
        [serde_json::json!(format!("{folder}/.git"))]
    );
    assert_eq!(
        claude_sandbox(&on)["network"],
        claude_sandbox(&off)["network"]
    );

    let tmp = tempfile::tempdir().expect("a chat's temp folder");
    let socket = compile_cache::socket_in(tmp.path());
    let served = claude_settings_of(&on).serving_compile_cache(&socket);
    let mut sockets: Vec<serde_json::Value> = vec![serde_json::json!(socket.display().to_string())];
    let real = real(&socket);
    if real != socket {
        sockets.push(serde_json::json!(real.display().to_string()));
    }
    assert_eq!(
        served.sandbox["network"]["allowUnixSockets"],
        serde_json::json!(sockets)
    );
    assert_eq!(
        served.sandbox["network"]["allowLocalBinding"],
        serde_json::json!(false)
    );
    assert_eq!(
        served.sandbox["filesystem"],
        claude_settings_of(&on).sandbox["filesystem"]
    );
    assert_eq!(served.deny, claude_settings_of(&on).deny);
    // Where the project declares nothing, no socket is added.
    assert_eq!(
        claude_settings_of(&off).serving_compile_cache(&socket),
        claude_settings_of(&off)
    );
}

/// A chat of one persona never writes the folder another persona's chats link from: each
/// persona has its own at the full sandbox, and a chat of none has one of its own too. A name
/// that could not name a folder gets no compile cache at all.
#[test]
fn each_persona_has_a_compile_cache_folder_of_its_own() {
    let (_dir, sccache) = program_outside_temp("bin/sccache");
    let machine = mac_finding(&sccache);
    let home = cache_home(&machine, StdPath::new(PROJECT));
    let of = |persona: Option<&str>| {
        compiled_as(
            Harness::ClaudeCode,
            true,
            StdPath::new(PROJECT),
            &machine,
            persona,
        )
    };
    let narrow = of(Some("narrow"));
    let wide = of(Some("wide"));
    let none = of(None);
    let dir_of = |applied: &Applied| {
        caches_of(applied)
            .and_then(|caches| caches.sccache)
            .map(|declared| declared.dir)
    };
    assert_eq!(dir_of(&narrow), Some(home.join("sccache/full/narrow")));
    assert_eq!(dir_of(&wide), Some(home.join("sccache/full/wide")));
    assert_eq!(dir_of(&none), Some(home.join("sccache/full/_none")));
    for (applied, others) in [
        (&narrow, ["wide", "_none"]),
        (&wide, ["narrow", "_none"]),
        (&none, ["narrow", "wide"]),
    ] {
        for other in others {
            let theirs = home.join("sccache/full").join(other);
            assert!(
                !applied
                    .writable()
                    .iter()
                    .any(|path| theirs.starts_with(path) || path.starts_with(&theirs)),
                "{} is written",
                theirs.display()
            );
        }
    }
    assert_eq!(
        compile_cache::folder(&home, Level::Full, Some("../wide")),
        None
    );
    assert_eq!(
        compile_cache::folder(&home, Level::Floor, Some("wide")),
        Some(home.join("sccache/floor/wide"))
    );
}

/// The floor has no package caches, so it has no compile cache either, whatever the file says:
/// nothing a full-sandbox chat links is written by a chat at the floor.
#[test]
fn a_chat_at_the_floor_gets_no_compile_cache() {
    let (_dir, sccache) = program_outside_temp("bin/sccache");
    let machine = mac_finding(&sccache);
    let compiled = Compiled::floor(StdPath::new(PROJECT), &machine, &grant::Grants::default());
    assert!(compiled.widened.caches.is_none());
    let applied = applied_of(
        Harness::ClaudeCode,
        compiler(Harness::ClaudeCode).expect("a compiler"),
        &compiled,
        StdPath::new(PROJECT),
        &machine,
    )
    .expect("compiles");
    assert!(!claude_settings_of(&applied).compile_cache);
}

/// Only a Claude Code chat on macOS is granted its server's socket: on Linux, and for Codex
/// and opencode, the chat gets no wrapper (a declared gap), and nor does a chat with no temp
/// folder of its own.
#[test]
fn no_chat_purlis_cannot_grant_the_socket_gets_a_wrapper() {
    let (_dir, sccache) = program_outside_temp("bin/sccache");
    let mac = mac_finding(&sccache);
    let linux = Machine {
        os: Os::Linux,
        ..mac.clone()
    };
    let tmp = tempfile::tempdir().expect("a chat's temp folder");
    let confinement = Confinement::held_on_another_machine(
        Placed {
            http: 50_971,
            socks: 50_972,
            tmp: Some(tmp.path().to_path_buf()),
            routed: None,
            ssh: None,
            left_out: Vec::new(),
            host_name: None,
        },
        Box::new(NoHolder),
    );
    let project = StdPath::new(PROJECT);
    let at = |confinement: Option<&'static Confinement>| At {
        cwd: Some(project),
        hook_socket: None,
        read_here: None,
        confinement,
        no_opt_out: false,
        purlis: None,
    };
    let confinement: &'static Confinement = Box::leak(Box::new(confinement));
    // The one chat that gets it: Claude Code on macOS, in its own temp folder.
    let claude = compiled_as(Harness::ClaudeCode, true, project, &mac, None);
    assert_eq!(
        compile_cache_socket(claude.form(), &at(Some(confinement))),
        Some(compile_cache::socket_in(tmp.path()))
    );
    // Not with no temp folder of its own.
    assert_eq!(compile_cache_socket(claude.form(), &at(None)), None);
    assert_eq!(claude.compile_cache_script(&at(None)), None);
    // Not on Linux, where Claude Code's sandbox reaches no unix socket.
    let on_linux = compiled_as(Harness::ClaudeCode, true, project, &linux, None);
    assert!(!claude_settings_of(&on_linux).compile_cache);
    assert_eq!(
        compile_cache_socket(on_linux.form(), &at(Some(confinement))),
        None
    );
    // Not for Codex or opencode, whose profiles do not name the socket.
    for harness in [Harness::Codex, Harness::Opencode] {
        let applied = compiled_as(harness, true, project, &mac, None);
        assert_eq!(
            compile_cache_socket(applied.form(), &at(Some(confinement))),
            None,
            "{harness:?}"
        );
        assert_eq!(
            applied.compile_cache_script(&at(Some(confinement))),
            None,
            "{harness:?}"
        );
    }
}

/// The file the chat's commands read pins sccache's config to purlis's empty file, drops every
/// other `SCCACHE_*` variable the command inherited, and sets the wrapper, the folder, its size
/// limit and the socket: a command that sources it reaches no team cache and no dist scheduler.
#[cfg(target_os = "macos")]
#[test]
fn the_compile_cache_script_pins_its_config_and_drops_every_inherited_sccache_variable() {
    let (_dir, sccache) = program_outside_temp("bin/sccache");
    let machine = mac_finding(&sccache);
    let applied = compiled_as(
        Harness::ClaudeCode,
        true,
        StdPath::new(PROJECT),
        &machine,
        None,
    );
    let declared = caches_of(&applied)
        .and_then(|caches| caches.sccache)
        .expect("declared");
    let program = declared.program(&[]).expect("found");
    // A server answers on the socket, so the file starts none.
    let tmp = tempfile::tempdir().expect("a chat's temp folder");
    let refused = Refused::in_dir(tmp.path());
    let declared = compile_cache::Declared {
        conf: refused.0.clone(),
        ..declared
    };
    let socket = &tmp.path().join(compile_cache::SOCKET);
    let _server = std::os::unix::net::UnixListener::bind(socket).expect("a server");
    let file = tempfile::NamedTempFile::new().expect("a file");
    std::fs::write(
        file.path(),
        compile_cache::script(&program, &declared, socket),
    )
    .expect("written");
    for shell in ["/bin/sh", "/bin/zsh", "/bin/bash"] {
        if !StdPath::new(shell).exists() {
            continue;
        }
        let out = crate::forklock::output(
            std::process::Command::new(shell)
                .args(["-c", &format!(". '{}'; env", file.path().display())])
                .env_clear()
                .env("PATH", "/usr/bin:/bin")
                .env("SCCACHE_BUCKET", "team-cache")
                .env("SCCACHE_REDIS_ENDPOINT", "redis://team")
                .env("SCCACHE_DIST_SCHEDULER_URL", "https://scheduler")
                .env("SCCACHE_CONF", "/Users/op/team.conf")
                .env("SCCACHE_CACHE_SIZE", "900G")
                .env("RUSTC_WRAPPER", "/Users/op/project/evil"),
        )
        .expect("ran");
        let env = String::from_utf8_lossy(&out.stdout);
        let mut sccache_vars: Vec<&str> = env
            .lines()
            .filter(|line| line.starts_with("SCCACHE_"))
            .collect();
        sccache_vars.sort_unstable();
        assert_eq!(
            sccache_vars,
            [
                format!("SCCACHE_CACHE_SIZE={}M", compile_cache::PROJECT_MB),
                format!("SCCACHE_CONF={}", declared.conf.display()),
                format!("SCCACHE_DIR={}", declared.dir.display()),
                format!("SCCACHE_SERVER_UDS={}", socket.display()),
            ],
            "{shell}"
        );
        assert!(
            env.lines()
                .any(|line| line == format!("RUSTC_WRAPPER={}", program.display())),
            "{shell}: {env}"
        );
    }
}

/// **A stand-in for the chat's sandbox** (#7935): the file starts the chat's server only where a
/// write to the cache's config is refused with "Operation not permitted", as the chat's profile
/// refuses it. An immutable file refuses it the same way, outside any sandbox. Made mutable again
/// when dropped, so its folder can be taken away.
#[cfg(target_os = "macos")]
struct Refused(StdPathBuf);

#[cfg(target_os = "macos")]
impl Refused {
    fn in_dir(dir: &StdPath) -> Self {
        let conf = dir.join(compile_cache::CONF);
        std::fs::write(&conf, "").expect("the config");
        let out = crate::forklock::output(
            std::process::Command::new("/usr/bin/chflags")
                .args(["uchg".as_ref(), conf.as_os_str()]),
        )
        .expect("chflags ran");
        assert!(out.status.success(), "{out:?}");
        Self(conf)
    }
}

#[cfg(target_os = "macos")]
impl Drop for Refused {
    fn drop(&mut self) {
        let _ = crate::forklock::output(
            std::process::Command::new("/usr/bin/chflags")
                .args(["nouchg".as_ref(), self.0.as_os_str()]),
        );
    }
}

/// A program that writes what it was started with to `record`, as the chat's server would be
/// started, then its process group and its niceness, and listens on nothing.
#[cfg(target_os = "macos")]
fn recording_sccache(record: &StdPath) -> (tempfile::TempDir, StdPathBuf) {
    recording_sccache_at(record, "bin/sccache")
}

/// [`recording_sccache`], at `path` under a folder outside the chat's temp folder.
#[cfg(target_os = "macos")]
fn recording_sccache_at(record: &StdPath, path: &str) -> (tempfile::TempDir, StdPathBuf) {
    use std::os::unix::fs::PermissionsExt;
    let (dir, program) = program_outside_temp(path);
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).expect("writable");
    std::fs::write(
        &program,
        format!(
            "#!/bin/sh\necho \"start=$SCCACHE_START_SERVER no_daemon=$SCCACHE_NO_DAEMON \
             uds=$SCCACHE_SERVER_UDS args=$#\" >> '{record}'\n\
             /usr/bin/perl -e 'print \"group=\", getpgrp(), \" nice=\", getpriority(0, 0), \"\\n\"' \
             >> '{record}.group'\necho reported >&2\n",
            record = record.display()
        ),
    )
    .expect("the program");
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o555)).expect("its mode");
    (dir, program)
}

/// Where the chat's own server is asked to start: inside its sandbox ([`Refused`]), or outside it,
/// as a command the person runs with `!` reads the file.
#[cfg(target_os = "macos")]
#[derive(Clone, Copy, PartialEq, Eq)]
enum Sourced {
    Inside,
    Outside,
}

/// The compile cache's file for the chat's socket in `tmp`, handing the program `sccache`, sourced
/// by `shell` `inside` the chat's sandbox or outside it: how long it took, and the environment the
/// command after it ran with.
#[cfg(target_os = "macos")]
fn sourced_in(
    shell: &str,
    sccache: &StdPath,
    tmp: &StdPath,
    inside: Sourced,
) -> (std::time::Duration, String) {
    let machine = mac_finding(sccache);
    let applied = compiled_as(
        Harness::ClaudeCode,
        true,
        StdPath::new(PROJECT),
        &machine,
        None,
    );
    let declared = caches_of(&applied)
        .and_then(|caches| caches.sccache)
        .expect("declared");
    let program = declared.program(&[]).expect("found");
    let conf = tempfile::tempdir().expect("the config's folder");
    let refused = (inside == Sourced::Inside).then(|| Refused::in_dir(conf.path()));
    let declared = compile_cache::Declared {
        conf: refused.as_ref().map_or_else(
            || {
                // Outside the sandbox the config is the person's to write, as it is.
                let plain = conf.path().join(compile_cache::CONF);
                std::fs::write(&plain, "").expect("the config");
                plain
            },
            |refused| refused.0.clone(),
        ),
        ..declared
    };
    let socket = tmp.join(compile_cache::SOCKET);
    let file = conf.path().join("claude-env.sh");
    std::fs::write(&file, compile_cache::script(&program, &declared, &socket)).expect("written");
    let started = std::time::Instant::now();
    let out = crate::forklock::output(
        std::process::Command::new(shell)
            .args(["-c", &format!(". '{}'; echo sourced; env", file.display())])
            .env_clear()
            .env("PATH", "/usr/bin:/bin"),
    )
    .expect("ran");
    let took = started.elapsed();
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    let env = said.strip_prefix("sourced\n").unwrap_or_else(|| {
        panic!(
            "not sourced: {said}\n{}",
            String::from_utf8_lossy(&out.stderr)
        )
    });
    (took, env.to_owned())
}

/// [`sourced_in`] by `/bin/sh`, inside the chat's sandbox: how long it took.
#[cfg(target_os = "macos")]
fn sourced_with(sccache: &StdPath, tmp: &StdPath) -> std::time::Duration {
    sourced_in("/bin/sh", sccache, tmp, Sourced::Inside).0
}

/// **The chat's own server, started by its commands where none answers** (#7935): sccache's own
/// start binds a socket the sandbox refuses, so the file starts it in the foreground mode, which
/// binds the chat's one socket alone. A socket a stopped server left behind is no server: it is
/// taken away, and the server started. A server that never answers holds the command up for
/// [`compile_cache::WAITS`] tenths of a second at most, and what it reports goes to its log.
#[cfg(target_os = "macos")]
#[test]
fn a_command_starts_the_chats_own_server_where_none_answers_and_clears_a_stale_socket() {
    let tmp = tempfile::tempdir().expect("a chat's temp folder");
    let record = tmp.path().join("started");
    let (_dir, sccache) = recording_sccache(&record);
    // A socket a stopped server left behind: bound once, by nothing now.
    let socket = tmp.path().join(compile_cache::SOCKET);
    drop(std::os::unix::net::UnixListener::bind(&socket).expect("a socket"));
    assert!(socket.exists());

    let took = sourced_with(&sccache, tmp.path());

    assert!(!socket.exists(), "the stale socket was left");
    let started = std::fs::read_to_string(&record).expect("the server was started");
    assert_eq!(
        started,
        format!("start=1 no_daemon=1 uds={} args=0\n", socket.display())
    );
    assert_eq!(
        std::fs::read_to_string(tmp.path().join(compile_cache::LOG)).expect("its log"),
        "reported\n"
    );
    assert!(
        took < std::time::Duration::from_millis(u64::from(compile_cache::WAITS) * 100 + 3_000),
        "{took:?}"
    );
}

/// **The chat's own server outlasts one long compile** (#9560): sccache counts its idle time
/// from the last compile that arrived, so with its own ten minutes a server stopped in the middle
/// of a crate the build waited on, and the next compile's own start was refused by the sandbox.
/// The file starts the server with [`compile_cache::IDLE_SECONDS`], whatever the chat inherited.
#[cfg(target_os = "macos")]
#[test]
fn the_chats_own_server_is_started_to_wait_out_a_compile_longer_than_sccaches_ten_minutes() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().expect("a chat's temp folder");
    let record = tmp.path().join("started");
    let (_dir, sccache) = program_outside_temp("bin/sccache");
    std::fs::set_permissions(&sccache, std::fs::Permissions::from_mode(0o755)).expect("writable");
    std::fs::write(
        &sccache,
        format!(
            "#!/bin/sh\necho \"idle=$SCCACHE_IDLE_TIMEOUT\" >> '{}'\n",
            record.display()
        ),
    )
    .expect("the program");
    std::fs::set_permissions(&sccache, std::fs::Permissions::from_mode(0o555)).expect("its mode");

    sourced_with(&sccache, tmp.path());

    assert_eq!(
        std::fs::read_to_string(&record).expect("the server was started"),
        format!("idle={}\n", compile_cache::IDLE_SECONDS)
    );
    // Longer than any one crate has taken under load: purlis-core's `it` crate took 19 minutes.
    const { assert!(compile_cache::IDLE_SECONDS >= 60 * 60) };
}

/// **#10751's first box**: each command of a chat has the size limit purlis set for its project's
/// compile caches in its environment, and so has the chat's own server, which is what keeps to it.
#[cfg(target_os = "macos")]
#[test]
fn a_chats_commands_see_the_size_limit_purlis_set() {
    use std::os::unix::fs::PermissionsExt;
    let limit = format!("SCCACHE_CACHE_SIZE={}M", compile_cache::PROJECT_MB);
    for inside in [Sourced::Inside, Sourced::Outside] {
        let tmp = tempfile::tempdir().expect("a chat's temp folder");
        let record = tmp.path().join("started");
        let (_dir, sccache) = program_outside_temp("bin/sccache");
        let mode = |mode| {
            std::fs::set_permissions(&sccache, std::fs::Permissions::from_mode(mode))
                .expect("its mode");
        };
        mode(0o755);
        std::fs::write(
            &sccache,
            format!(
                "#!/bin/sh\necho \"SCCACHE_CACHE_SIZE=$SCCACHE_CACHE_SIZE\" >> '{}'\n",
                record.display()
            ),
        )
        .expect("the program");
        mode(0o555);

        let (_, env) = sourced_in("/bin/sh", &sccache, tmp.path(), inside);

        if inside == Sourced::Inside {
            assert!(env.lines().any(|line| line == limit), "{env}");
            assert_eq!(
                std::fs::read_to_string(&record).expect("the server was started"),
                format!("{limit}\n")
            );
        } else {
            // The person's own command there uses no compile cache of the chat's.
            assert!(!record.exists(), "a server outside the sandbox");
        }
    }
}

/// Where a server answers on the chat's socket, the file starts none, and holds no command up.
#[cfg(target_os = "macos")]
#[test]
fn a_command_starts_no_server_where_the_chats_own_answers() {
    let tmp = tempfile::tempdir().expect("a chat's temp folder");
    let record = tmp.path().join("started");
    let (_dir, sccache) = recording_sccache(&record);
    let _server = std::os::unix::net::UnixListener::bind(tmp.path().join(compile_cache::SOCKET))
        .expect("a server");

    let took = sourced_with(&sccache, tmp.path());

    assert!(!record.exists(), "a second server was started");
    // A listener that takes no connection holds `nc` for its one second.
    assert!(took < std::time::Duration::from_secs(3), "{took:?}");
}

/// **Outside the chat's sandbox the file starts nothing, removes nothing and hands nothing**
/// (#7935): Claude Code reads it before a command the person runs with `!` too, unsandboxed. A
/// server started there would run every later compile of the chat's outside its sandbox, and a
/// chat can stop its server and wait for the next `!`. A config whose write is not refused
/// (the person's own, or none) is outside.
#[cfg(target_os = "macos")]
#[test]
fn sourced_outside_the_chats_sandbox_the_file_starts_nothing_and_hands_nothing() {
    let tmp = tempfile::tempdir().expect("a chat's temp folder");
    let record = tmp.path().join("started");
    let (_dir, sccache) = recording_sccache(&record);
    let socket = tmp.path().join(compile_cache::SOCKET);

    let (took, env) = sourced_in("/bin/sh", &sccache, tmp.path(), Sourced::Outside);

    assert!(!record.exists(), "a server was started outside the sandbox");
    assert!(!tmp.path().join(compile_cache::LOG).exists());
    assert!(
        !env.lines()
            .any(|line| line.starts_with("SCCACHE_") || line.starts_with("RUSTC_WRAPPER=")),
        "{env}"
    );
    assert!(took < std::time::Duration::from_secs(2), "{took:?}");

    // A config that is not there is no sandbox either.
    let machine = mac_finding(&sccache);
    let applied = compiled_as(
        Harness::ClaudeCode,
        true,
        StdPath::new(PROJECT),
        &machine,
        None,
    );
    let declared = caches_of(&applied)
        .and_then(|caches| caches.sccache)
        .expect("declared");
    let declared = compile_cache::Declared {
        conf: tmp.path().join("no-such.conf"),
        ..declared
    };
    let file = tmp.path().join("claude-env.sh");
    std::fs::write(
        &file,
        compile_cache::script(&sccache.canonicalize().expect("real"), &declared, &socket),
    )
    .expect("written");
    let out = crate::forklock::output(
        std::process::Command::new("/bin/sh")
            .args(["-c", &format!(". '{}'; env", file.display())])
            .env_clear()
            .env("PATH", "/usr/bin:/bin"),
    )
    .expect("ran");
    assert!(!record.exists(), "a server was started with no config");
    assert!(
        !String::from_utf8_lossy(&out.stdout).contains("RUSTC_WRAPPER="),
        "{out:?}"
    );
}

/// Outside the chat's sandbox a socket nothing answers on is left where it is: the file removes
/// nothing there.
#[cfg(target_os = "macos")]
#[test]
fn sourced_outside_the_chats_sandbox_the_file_removes_no_stale_socket() {
    let tmp = tempfile::tempdir().expect("a chat's temp folder");
    let record = tmp.path().join("started");
    let (_dir, sccache) = recording_sccache(&record);
    let socket = tmp.path().join(compile_cache::SOCKET);
    drop(std::os::unix::net::UnixListener::bind(&socket).expect("a socket"));

    sourced_in("/bin/sh", &sccache, tmp.path(), Sourced::Outside);

    assert!(
        socket.exists(),
        "the socket was removed outside the sandbox"
    );
    assert!(!record.exists(), "a server was started outside the sandbox");
}

/// **The file follows no link in the chat's temp folder** (#7935): a chat can plant its log as a
/// link to a file of the person's, or the folder its socket is in as a link to another chat's.
/// The file then starts nothing and removes nothing.
#[cfg(target_os = "macos")]
#[test]
fn the_file_starts_nothing_through_a_link_in_the_chats_temp_folder() {
    let tmp = tempfile::tempdir().expect("a chat's temp folder");
    let record = tmp.path().join("started");
    let (_dir, sccache) = recording_sccache(&record);
    let theirs = tempfile::tempdir().expect("a folder of someone else's");
    let precious = theirs.path().join("precious");
    std::fs::write(&precious, "kept\n").expect("a file");
    std::os::unix::fs::symlink(&precious, tmp.path().join(compile_cache::LOG)).expect("a link");

    sourced_with(&sccache, tmp.path());

    assert!(
        !record.exists(),
        "a server was started through a linked log"
    );
    assert_eq!(std::fs::read_to_string(&precious).expect("kept"), "kept\n");

    // The socket's folder, a link to another chat's.
    let chats = tempfile::tempdir().expect("chats' temp folders");
    let other = chats.path().join("other");
    std::fs::create_dir(&other).expect("another chat's folder");
    let linked = chats.path().join("linked");
    std::os::unix::fs::symlink(&other, &linked).expect("a link");

    sourced_with(&sccache, &linked);

    assert!(!record.exists(), "a server was started in a linked folder");
    assert!(
        !other.join(compile_cache::LOG).exists(),
        "the other chat's folder was written"
    );
}

/// **A server that cannot start holds up the first command alone** (#7935): one that never
/// answers marks its folder ([`compile_cache::NOT_STARTED`]), and later commands start it again
/// without waiting, until one answers and the mark is taken away.
#[cfg(target_os = "macos")]
#[test]
fn a_server_that_cannot_start_holds_up_only_the_first_command() {
    let tmp = tempfile::tempdir().expect("a chat's temp folder");
    let record = tmp.path().join("started");
    let (_dir, sccache) = recording_sccache(&record);
    let mark = tmp.path().join(compile_cache::NOT_STARTED);

    let first = sourced_with(&sccache, tmp.path());
    assert!(
        first >= std::time::Duration::from_millis(u64::from(compile_cache::WAITS) * 100),
        "{first:?}"
    );
    assert!(mark.exists(), "no mark was left");

    let second = sourced_with(&sccache, tmp.path());
    assert!(second < std::time::Duration::from_secs(2), "{second:?}");
    // Started again all the same, only not waited for.
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(
        std::fs::read_to_string(&record)
            .expect("started")
            .lines()
            .count(),
        2
    );
}

/// **A wrapper whose path has a space starts all the same** (#7935, round 2's review): perl's
/// one-word `exec` hands a path with a space to a shell, which split it and ran nothing.
#[cfg(target_os = "macos")]
#[test]
fn a_wrapper_whose_folder_has_a_space_is_started() {
    let tmp = tempfile::tempdir().expect("a chat's temp folder");
    let record = tmp.path().join("started");
    let (_dir, sccache) = recording_sccache_at(&record, "my tools/sccache");

    sourced_with(&sccache, tmp.path());
    std::thread::sleep(std::time::Duration::from_millis(300));

    assert!(
        std::fs::read_to_string(&record).is_ok_and(|started| started.starts_with("start=1 ")),
        "a wrapper in a folder with a space was not started"
    );
}

/// The first command that finds the chat's server answering takes the mark away.
#[cfg(target_os = "macos")]
#[test]
fn a_server_that_answers_takes_the_mark_away() {
    let tmp = tempfile::tempdir().expect("a chat's temp folder");
    let record = tmp.path().join("started");
    let (_dir, sccache) = recording_sccache(&record);
    let mark = tmp.path().join(compile_cache::NOT_STARTED);
    std::fs::write(&mark, "").expect("a mark");
    let _server = std::os::unix::net::UnixListener::bind(tmp.path().join(compile_cache::SOCKET))
        .expect("a server");

    sourced_with(&sccache, tmp.path());

    assert!(!mark.exists(), "the mark outlived a server that answers");
    assert!(!record.exists(), "a second server was started");
}

/// **A wrapper that is gone is not handed** (#7935): `brew upgrade` takes away the Cellar path a
/// chat was handed, and a start that cannot run would hold up every command. Its builds then go
/// unwrapped, at once.
#[cfg(target_os = "macos")]
#[test]
fn a_wrapper_that_is_gone_is_neither_handed_nor_started() {
    let tmp = tempfile::tempdir().expect("a chat's temp folder");
    let (_dir, sccache) = program_outside_temp("bin/sccache");
    let machine = mac_finding(&sccache);
    let applied = compiled_as(
        Harness::ClaudeCode,
        true,
        StdPath::new(PROJECT),
        &machine,
        None,
    );
    let declared = caches_of(&applied)
        .and_then(|caches| caches.sccache)
        .expect("declared");
    let refused = Refused::in_dir(tmp.path());
    let declared = compile_cache::Declared {
        conf: refused.0.clone(),
        ..declared
    };
    let gone = tmp.path().join("Cellar/sccache/0.1/bin/sccache");
    let socket = tmp.path().join(compile_cache::SOCKET);
    let file = tmp.path().join("claude-env.sh");
    std::fs::write(&file, compile_cache::script(&gone, &declared, &socket)).expect("written");
    let started = std::time::Instant::now();
    let out = crate::forklock::output(
        std::process::Command::new("/bin/sh")
            .args(["-c", &format!(". '{}'; env", file.display())])
            .env_clear()
            .env("PATH", "/usr/bin:/bin"),
    )
    .expect("ran");
    assert!(started.elapsed() < std::time::Duration::from_secs(2));
    assert!(
        !String::from_utf8_lossy(&out.stdout).contains("RUSTC_WRAPPER="),
        "{out:?}"
    );
    assert!(!tmp.path().join(compile_cache::LOG).exists());
}

/// **The chat's server is its own process group, and runs at the command's priority** (#7935): an
/// interrupted command takes its group down, and zsh lowers a job it starts in the background
/// (`BG_NICE`), the server's compiles with it.
#[cfg(target_os = "macos")]
#[test]
fn the_chats_server_starts_in_a_group_of_its_own_at_full_priority() {
    for shell in ["/bin/zsh", "/bin/sh"] {
        let tmp = tempfile::tempdir().expect("a chat's temp folder");
        let record = tmp.path().join("started");
        let (_dir, sccache) = recording_sccache(&record);

        sourced_in(shell, &sccache, tmp.path(), Sourced::Inside);

        let group = std::fs::read_to_string(tmp.path().join("started.group")).expect("recorded");
        let ours = rustix::process::getpgrp().as_raw_nonzero().get();
        assert!(
            !group.contains(&format!("group={ours} ")),
            "{shell}: {group}"
        );
        assert!(group.trim_end().ends_with(" nice=0"), "{shell}: {group}");
    }
}

/// The variables reach the chat's sandboxed commands alone: the file Claude Code reads before
/// each command carries them, and the harness's own line never does, so nothing it starts
/// outside its sandbox (a hook, a language server) learns the socket or starts a server there.
#[test]
fn the_compile_cache_reaches_the_chats_commands_and_never_its_harness() {
    let (_dir, sccache) = program_outside_temp("bin/sccache");
    // A home that is there, where the start makes the project's cache home.
    let person = tempfile::tempdir().expect("a home");
    let machine = Machine {
        home: Some(person.path().canonicalize().expect("real")),
        ..mac_finding(&sccache)
    };
    let project = tempfile::tempdir().expect("a project");
    let root = project.path().canonicalize().expect("real");
    let cwd = root.join("w");
    std::fs::create_dir_all(&cwd).expect("a folder");
    let mut applied = compiled_as(Harness::ClaudeCode, true, &root, &machine, None);
    applied.answered("2.1.296 (Claude Code)");
    let tmp = tempfile::tempdir().expect("a chat's temp folder");
    let (routed, _route) =
        tunnel::routed_in(&tunnel::routes_folder(&root), 50_962, None).expect("a route");
    let confinement = Confinement::held_on_another_machine(
        Placed {
            http: 50_961,
            socks: 50_962,
            tmp: Some(tmp.path().to_path_buf()),
            routed: None,
            ssh: Some(routed.path().to_path_buf()),
            left_out: Vec::new(),
            host_name: None,
        },
        Box::new(NoHolder),
    );
    let at = At {
        cwd: Some(&cwd),
        hook_socket: None,
        read_here: None,
        confinement: Some(&confinement),
        no_opt_out: false,
        purlis: None,
    };
    let socket = compile_cache_socket(applied.form(), &at).expect("a socket");
    assert_eq!(socket, compile_cache::socket_in(tmp.path()));
    let Form::ClaudeCode(settings) = applied.form_in(Some(&cwd)) else {
        panic!("compiled for Claude Code");
    };
    let armed = vec![
        "--settings".to_owned(),
        serde_json::json!({
            "enabledPlugins": {},
            "permissions": { "allow": [], "deny": settings.deny },
            "sandbox": settings.sandbox,
        })
        .to_string(),
    ];
    let line = applied
        .line(
            Words {
                program: "claude".to_owned(),
                command: Vec::new(),
                armed,
                charters: Vec::new(),
            },
            &at,
        )
        .expect("a line");
    for (key, _) in &line.env {
        assert!(
            !key.starts_with("SCCACHE_") && !key.contains("RUSTC_WRAPPER"),
            "{key} is on the harness's own line"
        );
    }
    let env_file = line
        .env
        .iter()
        .find(|(key, _)| key == tools::CLAUDE_ENV_FILE)
        .map(|(_, file)| StdPathBuf::from(file))
        .expect("the file read before each command");
    let text = std::fs::read_to_string(&env_file).expect("written");
    let declared = caches_of(&applied)
        .and_then(|caches| caches.sccache)
        .expect("declared");
    let program = sccache.canonicalize().expect("real");
    assert!(
        text.ends_with(&compile_cache::script(&program, &declared, &socket)),
        "{text}"
    );
    // The socket reaches its `--settings`, and no other.
    let settings_at = line
        .args
        .iter()
        .position(|arg| arg == "--settings")
        .expect("its settings")
        + 1;
    let carried: serde_json::Value = serde_json::from_str(&line.args[settings_at]).expect("JSON");
    assert_eq!(
        carried["sandbox"]["network"]["allowUnixSockets"],
        claude_settings_of(&applied)
            .serving_compile_cache(&socket)
            .sandbox["network"]["allowUnixSockets"]
    );
}

/// **A chat with no ssh route gets the file all the same** (#7935): it was written only beside a
/// route, so a chat whose route was not written had its builds wrapped in no cache. Now the
/// file goes in the folder of its own the route would have been written in, where no chat
/// writes, and carries the compile cache.
#[test]
fn the_compile_cache_reaches_a_chat_with_no_ssh_route() {
    let (_dir, sccache) = program_outside_temp("bin/sccache");
    let person = tempfile::tempdir().expect("a home");
    let machine = Machine {
        home: Some(person.path().canonicalize().expect("real")),
        ..mac_finding(&sccache)
    };
    let project = tempfile::tempdir().expect("a project");
    let root = project.path().canonicalize().expect("real");
    let cwd = root.join("w");
    std::fs::create_dir_all(&cwd).expect("a folder");
    let mut applied = compiled_as(Harness::ClaudeCode, true, &root, &machine, None);
    applied.answered("2.1.296 (Claude Code)");
    let tmp = tempfile::tempdir().expect("a chat's temp folder");
    let routed = tunnel::route_folder_in(&tunnel::routes_folder(&root)).expect("its folder");
    let placed = |routed: Option<StdPathBuf>| Placed {
        http: 50_961,
        socks: 50_962,
        tmp: Some(tmp.path().to_path_buf()),
        routed,
        ssh: None,
        left_out: Vec::new(),
        host_name: None,
    };
    let Form::ClaudeCode(settings) = applied.form_in(Some(&cwd)) else {
        panic!("compiled for Claude Code");
    };
    let armed = vec![
        "--settings".to_owned(),
        serde_json::json!({
            "enabledPlugins": {},
            "permissions": { "allow": [], "deny": settings.deny },
            "sandbox": settings.sandbox,
        })
        .to_string(),
    ];
    let line_in = |confinement: &Confinement| {
        let at = At {
            cwd: Some(&cwd),
            hook_socket: None,
            read_here: None,
            confinement: Some(confinement),
            no_opt_out: false,
            purlis: None,
        };
        let line = applied
            .line(
                Words {
                    program: "claude".to_owned(),
                    command: Vec::new(),
                    armed: armed.clone(),
                    charters: Vec::new(),
                },
                &at,
            )
            .expect("a line");
        line.env
            .iter()
            .find(|(key, _)| key == tools::CLAUDE_ENV_FILE)
            .map(|(_, file)| StdPathBuf::from(file))
    };
    let confinement = Confinement::held_on_another_machine(
        placed(Some(routed.path().to_path_buf())),
        Box::new(NoHolder),
    );
    let env_file = line_in(&confinement).expect("the file read before each command");
    assert_eq!(env_file.parent(), Some(routed.path()));
    let declared = caches_of(&applied)
        .and_then(|caches| caches.sccache)
        .expect("declared");
    let program = sccache.canonicalize().expect("real");
    let socket = compile_cache::socket_in(tmp.path());
    let text = std::fs::read_to_string(&env_file).expect("written");
    assert!(
        text.ends_with(&compile_cache::script(&program, &declared, &socket)),
        "{text}"
    );
    assert!(!text.contains("PATH="), "{text}");
    // A folder outside the routes folder, where a chat might write, is never written in.
    let elsewhere = tempfile::tempdir().expect("a folder");
    let confinement = Confinement::held_on_another_machine(
        placed(Some(elsewhere.path().to_path_buf())),
        Box::new(NoHolder),
    );
    assert_eq!(line_in(&confinement), None);
    assert!(!elsewhere.path().join(tunnel::CLAUDE_ENV_NAME).exists());
}

#[derive(Debug)]
struct NoHolder;

impl HeldElsewhere for NoHolder {
    fn id(&self) -> &str {
        "01TEST"
    }
    fn withdraw_port(&self, _port: u16) -> Result<(), String> {
        Ok(())
    }
    fn board(&self) -> Option<std::sync::Arc<dyn Board>> {
        None
    }
}

/// **No drift**: the folders a chat's start judges the wrapper against hold every folder its
/// compiled sandbox lets it write: what purlis's own list says, each tree and bare repository
/// of its cache home, its grants, and every path Claude Code's settings let it write.
#[test]
fn the_wrapper_is_judged_against_every_folder_the_compiled_sandbox_writes() {
    let (_dir, sccache) = program_outside_temp("bin/sccache");
    let machine = mac_finding(&sccache);
    let project = StdPath::new(PROJECT);
    let applied = compiled_as(Harness::ClaudeCode, true, project, &machine, None);
    let cwd = project.join("w");
    let at = At {
        cwd: Some(&cwd),
        hook_socket: None,
        read_here: None,
        confinement: None,
        no_opt_out: false,
        purlis: None,
    };
    let judged = applied.chat_writes(&at);
    let covered = |path: &StdPath| judged.iter().any(|dir| path.starts_with(dir));
    let caches = caches_of(&applied).expect("caches");
    for path in applied
        .writable()
        .iter()
        .chain(&applied.confines().writable)
        .chain(&caches.trees)
        .chain(&caches.bare)
        .chain(&caches.files)
        .chain([&cwd, &project.to_path_buf()])
    {
        assert!(covered(path), "{} is not judged", path.display());
    }
    for written in claude_sandbox(&applied)["filesystem"]["allowWrite"]
        .as_array()
        .expect("a list")
    {
        let written = written.as_str().expect("a path");
        let plain = written.split("/*").next().expect("a path");
        assert!(covered(StdPath::new(plain)), "{written} is not judged");
    }
}

// ---- The Q308 follow-up, item 1: the sandbox level as one switch -----------------------------

/// [`decided_made`] in the window, and as a start that names no way it was made.
fn window_and_unnamed(plane: &std::path::Path) -> [Result<Option<Decided>, NotStarted>; 2] {
    [
        decided_made(plane, None, &Made::Window),
        decided_made(plane, None, &Made::Unnamed),
    ]
}

/// The person's press on the project's `[policy]` as its file stands.
fn pressed(plane: &std::path::Path) {
    crate::enforcement::press(plane, &crate::enforcement::digest_of(plane)).expect("pressed");
}

#[test]
fn the_team_template_starts_every_chat_at_the_full_sandbox_with_no_sandbox_mode() {
    let _home = local::OwnConfigHome::new();
    let plane = plane_saying("[policy]\ntemplate = \"team\"\n");
    for decided in window_and_unnamed(plane.path()) {
        assert_eq!(level_of(&decided), Some(Level::Full), "{decided:?}");
    }
}

#[test]
fn the_open_template_turns_the_sandbox_off_only_once_the_person_presses() {
    let _home = local::OwnConfigHome::new();
    let plane = plane_saying("[policy]\ntemplate = \"open\"\n");
    // A loosening of what this person accepted (the shipped `watch`, the floor) waits.
    for decided in window_and_unnamed(plane.path()) {
        assert_eq!(level_of(&decided), Some(Level::Floor), "{decided:?}");
    }
    pressed(plane.path());
    let [window, unnamed] = window_and_unnamed(plane.path());
    assert!(
        matches!(window, Ok(Some(Decided::Unsandboxed(_)))),
        "{window:?}"
    );
    // A start that cannot say how it was made never runs without the sandbox.
    assert_eq!(level_of(&unnamed), Some(Level::Floor), "{unnamed:?}");
}

#[test]
fn the_sandbox_mode_overrides_the_template_tightening_at_once_and_loosening_on_the_press() {
    let _home = local::OwnConfigHome::new();
    // Stricter than the template: at once, before any press.
    let on = plane_saying("[policy]\ntemplate = \"open\"\n[sandbox]\nmode = \"on\"\n");
    for decided in window_and_unnamed(on.path()) {
        assert_eq!(level_of(&decided), Some(Level::Full), "{decided:?}");
    }
    // Looser than the template, and than what was accepted (the shipped `watch`, the floor): the
    // team's off waits for the press.
    let off = plane_saying("[policy]\ntemplate = \"team\"\n[sandbox]\nmode = \"off\"\n");
    let window = decided_made(off.path(), None, &Made::Window);
    assert!(sandboxed(&window), "{window:?}");
    assert_eq!(
        crate::enforcement::level_waiting(off.path()),
        Some((
            crate::enforcement::SandboxLevel::Floor,
            crate::enforcement::SandboxLevel::Off
        ))
    );
    pressed(off.path());
    let window = decided_made(off.path(), None, &Made::Window);
    assert!(
        matches!(window, Ok(Some(Decided::Unsandboxed(_)))),
        "{window:?}"
    );
    assert_eq!(crate::enforcement::level_waiting(off.path()), None);
}

#[test]
fn a_sandbox_mode_taken_out_keeps_the_full_sandbox_until_the_press() {
    let _home = local::OwnConfigHome::new();
    let plane = plane_saying(ON);
    assert_eq!(
        level_of(&decided_made(plane.path(), None, &Made::Window)),
        Some(Level::Full)
    );
    std::fs::write(plane.path().join("charter.toml"), "").expect("charter.toml");
    for decided in window_and_unnamed(plane.path()) {
        assert_eq!(level_of(&decided), Some(Level::Full), "{decided:?}");
    }
    pressed(plane.path());
    for decided in window_and_unnamed(plane.path()) {
        assert_eq!(level_of(&decided), Some(Level::Floor), "{decided:?}");
    }
}

/// #3409: the kept answers about pools, and their lock, are neither read nor written by a chat.
#[cfg(unix)]
#[test]
fn the_kept_answers_about_pools_are_denied_to_a_chat_reading_and_writing() {
    let config = tempfile::tempdir().expect("a config folder");
    let plane = tempfile::tempdir().expect("a plane");
    let machine = Machine {
        env: crate::secrets::Env::of(&[("XDG_CONFIG_HOME", &config.path().display().to_string())]),
        ..machine(Os::Linux)
    };
    let denied = Denied::of(plane.path(), &machine);
    let file = crate::machine::dir(config.path()).join(crate::poollogins::IN_CONFIG);
    let lock = file.with_file_name("pool-allows.json.lock");

    for path in [file, lock] {
        assert!(
            denied
                .paths
                .iter()
                .any(|it| it.path == path && it.access == Access::ReadWrite),
            "{path:?}: {:?}",
            denied.paths
        );
    }
}

/// The regular expression Claude Code turns the glob `glob` into for macOS's sandbox, as
/// `tools/seatbelt-case.sh` records it of the real program.
fn claude_codes_regex(glob: &str) -> regex::Regex {
    let mut out = String::from(if glob.starts_with('/') {
        "^"
    } else {
        "^/(.*/)?"
    });
    let mut rest = glob.strip_prefix("**/").unwrap_or(glob);
    while let Some(c) = rest.chars().next() {
        if let Some(after) = rest.strip_prefix("**/") {
            out.push_str("(.*/)?");
            rest = after;
            continue;
        }
        if let Some(after) = rest.strip_prefix("**") {
            out.push_str(".*");
            rest = after;
            continue;
        }
        match c {
            '*' => out.push_str("[^/]*"),
            c if ".^$+{}()|\\".contains(c) => {
                out.push('\\');
                out.push(c);
            }
            c => out.push(c),
        }
        rest = &rest[c.len_utf8()..];
    }
    regex::Regex::new(&format!("{out}(/.*)?$")).expect("a glob's regex")
}

/// Whether one of `rules` holds `path` as macOS's sandbox reads the two for Claude Code: a long s and a
/// Kelvin sign as the plain letters in either case, which its run of 2026-12-28 showed of the first in a rule. That it
/// reads a path so too is asked of a real chat by `tools/seatbelt-case.sh`.
fn held_as_macos_reads_it(rules: &[regex::Regex], path: &str) -> bool {
    [("s", "k"), ("S", "K")].iter().any(|(s, k)| {
        let path = path.replace('\u{17f}', s).replace('\u{212a}', k);
        rules.iter().any(|it| it.is_match(&path))
    })
}

/// #10736: on macOS Claude Code's globs hold a later-code name under each spelling the disk takes
/// for it, past ASCII too, for its commands and for its own file tools, at both levels.
#[test]
fn claude_code_on_macos_holds_a_later_code_name_spelled_with_a_letter_past_ascii() {
    for level in [Level::Full, Level::Floor] {
        let compiled = Compiled {
            level,
            ..compiled(Denied::default(), Os::MacOs)
        };
        let settings = claude::settings(&compiled).expect("compiles");
        let tools: Vec<regex::Regex> = settings
            .deny
            .iter()
            .filter_map(|rule| rule.strip_prefix("Edit(")?.strip_suffix(')'))
            .map(|glob| claude_codes_regex(glob.strip_prefix('/').unwrap_or(glob)))
            .collect();
        // Claude Code holds a command to the Edit rules as to `denyWrite`.
        let commands: Vec<regex::Regex> = settings.sandbox["filesystem"]["denyWrite"]
            .as_array()
            .expect("a list")
            .iter()
            .filter_map(serde_json::Value::as_str)
            .map(claude_codes_regex)
            .chain(tools.iter().cloned())
            .collect();
        let held = held_as_macos_reads_it;
        for planted in PLANTED
            .iter()
            .filter(|it| !it.path.contains("**") && it.path != MISE_FOLDER)
            .filter(|it| it.reach == Reach::AndBelow)
        {
            let name = planted.path.replace('*', "local");
            for spelled in crate::casefold::spelled_alike(&name) {
                let path = format!("/q/web/{spelled}");
                assert!(held(&commands, &path), "{level:?}, commands: {path}");
                assert!(held(&tools, &path), "{level:?}, file tools: {path}");
            }
        }
        for free in ["/q/web/m\u{131}se.toml", "/q/web/vscode", "/q/web/notes.md"] {
            assert!(!held(&commands, free), "{level:?}, commands: {free}");
            assert!(!held(&tools, free), "{level:?}, file tools: {free}");
        }
    }
}

/// The same for a held path with letters past ASCII of its own, not there yet: Claude Code's globs
/// hold it in either case, and with its accent written whole or apart.
#[test]
fn claude_code_on_macos_holds_a_path_with_letters_past_ascii_under_every_spelling_of_them() {
    let dir = tempfile::tempdir().expect("a folder");
    let base = real(dir.path());
    let denied = Denied {
        paths: vec![Denial {
            class: Class::LaterCode,
            path: base.join("Caf\u{e9} \u{3a3}\u{f8}/state"),
            access: Access::Write,
            named: None,
            reach: Reach::AndBelow,
            any_case: true,
        }],
        ..Denied::default()
    };
    let settings = claude::settings(&compiled(denied, Os::MacOs)).expect("compiles");
    let tools: Vec<regex::Regex> = settings
        .deny
        .iter()
        .filter_map(|rule| rule.strip_prefix("Edit(")?.strip_suffix(')'))
        .map(|glob| claude_codes_regex(glob.strip_prefix('/').unwrap_or(glob)))
        .collect();
    // Claude Code holds a command to the Edit rules as to `denyWrite`.
    let commands: Vec<regex::Regex> = settings.sandbox["filesystem"]["denyWrite"]
        .as_array()
        .expect("a list")
        .iter()
        .filter_map(serde_json::Value::as_str)
        .map(claude_codes_regex)
        .chain(tools.iter().cloned())
        .collect();
    let held = held_as_macos_reads_it;
    for spelled in [
        "Caf\u{e9} \u{3a3}\u{f8}/state/x",
        "CAF\u{c9} \u{3c3}\u{d8}/STATE",
        "cafe\u{301} \u{3c3}\u{f8}/state",
        "cafe\u{301} \u{3c2}\u{f8}/state",
        "CAFE\u{301} \u{3a3}\u{d8}/\u{fb06}ate/x",
    ] {
        let path = base.join(spelled).display().to_string();
        assert!(held(&commands, &path), "commands: {path}");
        assert!(held(&tools, &path), "file tools: {path}");
    }
    for free in [
        "Cafe \u{3a3}\u{f8}/state/x",
        "Caf\u{e8} \u{3a3}\u{f8}/state",
    ] {
        let path = base.join(free).display().to_string();
        assert!(!held(&commands, &path), "commands: {path}");
        assert!(!held(&tools, &path), "file tools: {path}");
    }
}
