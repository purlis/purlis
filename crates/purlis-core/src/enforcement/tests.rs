// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;
use crate::sandbox::local::OwnConfigHome;
use crate::sandbox::policy::Locks;

const CHAT: &str = "01JABCDEFGHJKMNPQRSTVWXYZ0";

fn said(text: &str) -> Settings {
    Settings::from_text(Some(text))
}

/// A plane whose committed file says `committed`, and whose local file says `local`.
fn plane(committed: &str, local: Option<&str>) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("a folder");
    std::fs::write(dir.path().join("charter.toml"), committed).expect("the committed file");
    if let Some(local) = local {
        std::fs::write(dir.path().join("charter.local.toml"), local).expect("the local file");
    }
    dir
}

#[test]
fn a_project_that_says_nothing_runs_the_watch_template() {
    for settings in [
        Settings::from_text(None),
        said(""),
        said("[plane]\nmode = \"commit\"\n"),
    ] {
        assert_eq!(settings.template, Template::Watch);
        for family in Family::ALL {
            let want = match family {
                Family::Secrets | Family::Vaults | Family::GuardsCredential => Mode::Enforce,
                // An unapproved profile or declaration still asks (Q329).
                Family::Trust => Mode::Enforce,
                // The person's own credential files are theirs at the floor (Q325).
                Family::CredentialFiles | Family::GuardsIssues => Mode::Off,
                // The floor is a wrap, and `ports` takes no log (Q328).
                Family::Sandbox | Family::Ports => Mode::Enforce,
                _ => Mode::Log,
            };
            assert_eq!(settings.mode(family), want, "{}", family.key());
        }
    }
    assert_eq!(Template::Watch.sandbox_level(), Some(SandboxLevel::Floor));
}

#[test]
fn each_template_runs_each_family_as_the_ruling_says() {
    let secret = [Family::Secrets, Family::Vaults, Family::GuardsCredential];
    for family in Family::ALL.into_iter().filter(|f| {
        !matches!(
            f,
            Family::Sandbox | Family::CredentialFiles | Family::GuardsIssues
        )
    }) {
        assert_eq!(Template::Open.mode(family), Mode::Off, "{}", family.key());
        assert_eq!(
            Template::Strict.mode(family),
            Mode::Enforce,
            "{}",
            family.key()
        );
        let hold = if secret.contains(&family)
            || family == Family::GuardsMerge
            || family == Family::Ports
            || family == Family::Trust
        {
            Mode::Enforce
        } else {
            Mode::Log
        };
        assert_eq!(Template::Hold.mode(family), hold, "{}", family.key());
        let team = if secret.contains(&family)
            || family == Family::Ports
            || family.added_by_q308b()
            || matches!(
                family,
                Family::GuardsMerge | Family::GuardsRelease | Family::GuardsSave
            ) {
            Mode::Enforce
        } else {
            Mode::Log
        };
        assert_eq!(Template::Team.mode(family), team, "{}", family.key());
    }
    for template in Template::ALL {
        assert_eq!(
            said(&format!("[policy]\ntemplate = \"{}\"\n", template.word())).template,
            template
        );
    }
    assert_eq!(Template::Open.sandbox_level(), Some(SandboxLevel::Off));
    assert_eq!(Template::Hold.sandbox_level(), Some(SandboxLevel::Floor));
    assert_eq!(Template::Team.sandbox_level(), Some(SandboxLevel::Full));
    // Strict is today's purlis: `[sandbox]` decides, the floor unless its mode is on (Q316).
    assert_eq!(Template::Strict.sandbox_level(), None);
}

/// Q325: the person's own credential files are held at the floor by `team` and `strict` alone;
/// `open`, `watch` and `hold` leave the person's tools working there.
#[test]
fn credential_files_are_enforced_by_team_and_strict_alone() {
    for (template, mode) in [
        (Template::Open, Mode::Off),
        (Template::Watch, Mode::Off),
        (Template::Hold, Mode::Off),
        (Template::Team, Mode::Enforce),
        (Template::Strict, Mode::Enforce),
    ] {
        assert_eq!(
            Template::mode(template, Family::CredentialFiles),
            mode,
            "{}",
            template.word()
        );
    }
    assert_eq!(Family::CredentialFiles.key(), "secrets.credential_files");
    assert!(Family::CredentialFiles.switchable());
}

/// Q325: a project turns the class on at the floor with `secrets.credential_files = "enforce"`,
/// as a dotted key, a `[policy.secrets]` table, or a quoted key beside `secrets` itself. It takes
/// off or enforce: `log` is enforced, and said.
#[test]
fn a_project_turns_credential_files_on_by_its_key() {
    for text in [
        "[policy]\nsecrets.credential_files = \"enforce\"\n",
        "[policy.secrets]\ncredential_files = \"enforce\"\n",
        "[policy]\nsecrets = \"log\"\n\"secrets.credential_files\" = \"enforce\"\n",
    ] {
        let settings = said(text);
        assert_eq!(
            settings.mode(Family::CredentialFiles),
            Mode::Enforce,
            "{text}"
        );
        assert!(
            settings.refused.is_empty(),
            "{text}: {:?}",
            settings.refused
        );
    }
    // The `secrets` family stays the template's where only the key under it is said.
    let settings = said("[policy]\nsecrets.credential_files = \"enforce\"\n");
    assert_eq!(settings.mode(Family::Secrets), Mode::Enforce);
    assert_eq!(settings.template, Template::Watch);
    let logged = said("[policy]\nsecrets.credential_files = \"log\"\n");
    assert_eq!(logged.mode(Family::CredentialFiles), Mode::Enforce);
    assert_eq!(logged.refused.len(), 1, "{:?}", logged.refused);
    let off = said("[policy]\ntemplate = \"team\"\nsecrets.credential_files = \"off\"\n");
    assert_eq!(off.mode(Family::CredentialFiles), Mode::Off);
}

#[test]
fn a_family_overrides_its_template_and_the_guards_are_dotted_keys() {
    let settings =
        said("[policy]\ntemplate = \"open\"\nnetwork = \"enforce\"\nguards.merge = \"log\"\n");
    assert_eq!(settings.mode(Family::Network), Mode::Enforce);
    assert_eq!(settings.mode(Family::GuardsMerge), Mode::Log);
    assert_eq!(settings.mode(Family::GuardsGit), Mode::Off);
    assert!(settings.refused.is_empty(), "{:?}", settings.refused);
    let table = said("[policy.guards]\nrelease = \"off\"\n");
    assert_eq!(table.mode(Family::GuardsRelease), Mode::Off);
}

#[test]
fn a_bad_value_means_strict_and_is_said() {
    for text in [
        "[policy]\ntemplate = \"open\"\nnetwork = \"maybe\"\n",
        "[policy]\ntemplate = \"open\"\nwifi = \"off\"\n",
        "[policy]\ntemplate = \"lenient\"\n",
        "[policy\nthis is not toml",
    ] {
        let settings = said(text);
        assert_eq!(settings.template, Template::Strict, "{text:?}");
        for family in Family::ALL
            .into_iter()
            .filter(|f| *f != Family::GuardsIssues)
        {
            assert_eq!(
                settings.mode(family),
                Mode::Enforce,
                "{text:?} {}",
                family.key()
            );
        }
        assert!(!settings.refused.is_empty(), "{text:?}");
    }
}

#[test]
fn a_bad_value_is_said_one_sentence_each() {
    let settings = said("[policy]\ntemplate = \"lenient\"\nnetwork = \"maybe\"\nwifi = \"off\"\n");
    assert_eq!(settings.template, Template::Strict);
    assert_eq!(settings.mode(Family::Network), Mode::Enforce);
    assert_eq!(settings.mode(Family::GuardsGit), Mode::Enforce);
    assert_eq!(settings.refused.len(), 3, "{:?}", settings.refused);
    let not_a_table = said("policy = \"off\"\n");
    assert_eq!(not_a_table.template, Template::Strict);
    assert_eq!(not_a_table.refused.len(), 1);
}

#[test]
fn vaults_are_never_logged() {
    let settings = said("[policy]\ntemplate = \"watch\"\nvaults = \"log\"\n");
    assert_eq!(settings.mode(Family::Vaults), Mode::Enforce);
    assert_eq!(settings.refused.len(), 1, "{:?}", settings.refused);
    for template in Template::ALL {
        assert_ne!(
            template.mode(Family::Vaults),
            Mode::Log,
            "{}",
            template.word()
        );
    }
    assert_eq!(
        said("[policy]\nvaults = \"off\"\n").mode(Family::Vaults),
        Mode::Off
    );
}

#[test]
fn the_sandbox_is_no_key_of_policy() {
    let settings = said("[policy]\ntemplate = \"strict\"\nsandbox = \"off\"\n");
    assert_eq!(settings.mode(Family::Sandbox), Mode::Enforce);
    assert_eq!(settings.refused.len(), 1);
}

#[test]
fn a_family_not_yet_switchable_stays_enforced() {
    let open = said("[policy]\ntemplate = \"open\"\n");
    for family in Family::ALL {
        let want = if family.switchable() {
            Mode::Off
        } else {
            Mode::Enforce
        };
        assert_eq!(
            under(&open, &Locks::none(), family),
            want,
            "{}",
            family.key()
        );
    }
}

#[test]
fn an_admin_lock_wins_over_the_template() {
    let open = said("[policy]\ntemplate = \"open\"\n");
    let locks = Locks::locking_enforcement(Family::GuardsMerge);
    assert_eq!(under(&open, &locks, Family::GuardsMerge), Mode::Enforce);
    assert_eq!(under(&open, &locks, Family::GuardsGit), Mode::Off);
}

#[test]
fn an_existing_lock_keeps_its_own_family_enforced() {
    let open = said("[policy]\ntemplate = \"open\"\n");
    let text = r#"{"sandbox": {"hosts": ["api.example.com"], "socket-grants": false}}"#;
    let locks = Locks::parse(text, Path::new("/etc/purlis/policy.json"));
    assert_eq!(under(&open, &locks, Family::Network), Mode::Enforce);
    assert_eq!(under(&open, &locks, Family::Ports), Mode::Enforce);
    assert_eq!(under(&open, &locks, Family::GuardsGit), Mode::Off);
    // A policy file purlis refuses enforces every family.
    let refused = Locks::parse("not json", Path::new("/etc/purlis/policy.json"));
    for family in Family::ALL {
        assert_eq!(
            under(&open, &refused, family),
            Mode::Enforce,
            "{}",
            family.key()
        );
    }
}

#[test]
fn a_policy_reads_its_enforcement_list_and_refuses_a_word_it_does_not_know() {
    let path = Path::new("/etc/purlis/policy.json");
    let locks = Locks::parse(r#"{"enforcement": ["guards.release"]}"#, path);
    assert_eq!(locks.refused_because(), None);
    assert_eq!(
        locks.enforcement_floor(Family::GuardsRelease),
        Some(Mode::Enforce)
    );
    assert_eq!(locks.enforcement_floor(Family::Skills), None);
    assert!(
        Locks::parse(r#"{"enforcement": ["wifi"]}"#, path)
            .refused_because()
            .is_some()
    );
    assert!(
        Locks::parse(r#"{"enforcement": {"network": "log"}}"#, path)
            .refused_because()
            .is_some()
    );
}

#[test]
fn the_local_file_can_tighten_but_never_loosen() {
    let tighter = plane(
        "[policy]\ntemplate = \"watch\"\n",
        Some("[policy]\nguards.git = \"enforce\"\n"),
    );
    assert_eq!(
        Settings::read(tighter.path()).mode(Family::GuardsGit),
        Mode::Enforce
    );
    let looser = plane(
        "[policy]\ntemplate = \"strict\"\n",
        Some("[policy]\ntemplate = \"open\"\n"),
    );
    for family in Family::ALL
        .into_iter()
        .filter(|f| *f != Family::GuardsIssues)
    {
        assert_eq!(
            Settings::read(looser.path()).mode(family),
            Mode::Enforce,
            "{}",
            family.key()
        );
    }
}

#[test]
fn a_loosening_waits_for_the_persons_press_and_a_tightening_does_not() {
    let _home = OwnConfigHome::new();
    let root = plane("[policy]\ntemplate = \"strict\"\n", None);
    // The first start takes strict, which is tighter than the default, at once.
    assert_eq!(at_start(root.path()).mode(Family::GuardsGit), Mode::Enforce);
    // The committed file loosens to open: the next start is still strict, and the press waits.
    std::fs::write(
        root.path().join("charter.toml"),
        "[policy]\ntemplate = \"open\"\n",
    )
    .expect("the committed file");
    assert_eq!(at_start(root.path()).mode(Family::GuardsGit), Mode::Enforce);
    assert!(
        waiting(root.path())
            .iter()
            .any(|(family, was, now)| *family == Family::GuardsGit
                && *was == Mode::Enforce
                && *now == Mode::Off)
    );
    // The person presses: the next start runs open.
    press(root.path(), &digest_of(root.path())).expect("the press is kept");
    assert_eq!(at_start(root.path()).mode(Family::GuardsGit), Mode::Off);
    assert!(waiting(root.path()).is_empty());
}

#[test]
fn before_any_press_a_project_runs_no_looser_than_watch() {
    let _home = OwnConfigHome::new();
    let root = plane("[policy]\ntemplate = \"open\"\n", None);
    let resolved = at_start(root.path());
    assert_eq!(resolved.mode(Family::GuardsGit), Mode::Log);
    assert_eq!(resolved.mode(Family::Secrets), Mode::Enforce);
}

/// Every family enforced.
fn strict() -> Resolved {
    Resolved::all(Mode::Enforce)
}

#[test]
fn a_process_that_is_not_the_app_and_has_no_answer_runs_strict() {
    // The review of #6992, B2: no seal key in this thread, no answer from the app.
    let _home = OwnConfigHome::new();
    let root = plane("[policy]\ntemplate = \"open\"\n", None);
    at_start(root.path());
    press(root.path(), &digest_of(root.path())).expect("pressed in the app");
    crate::secrets::seal::set_for_this_test(None);
    set_in_the_app_for_this_test(false);
    let resolved = in_force(root.path());
    set_in_the_app_for_this_test(true);
    crate::secrets::seal::set_for_this_test(Some(vec![7; 32]));
    assert_eq!(resolved, strict());
}

#[test]
fn a_process_that_is_not_the_app_takes_the_apps_answer_and_never_the_folder_it_names() {
    let _home = OwnConfigHome::new();
    // The folder a process might name as its plane says strict; the app answered watch, and
    // its answer is all there is: the folder is never read.
    let named = plane("[policy]\ntemplate = \"strict\"\n", None);
    let watch = Resolved::of(&Settings::default(), &Locks::none());
    crate::secrets::seal::set_for_this_test(None);
    set_in_the_app_for_this_test(false);
    answered_by_the_app(Some(watch.clone()));
    let resolved = in_force(named.path());
    set_in_the_app_for_this_test(true);
    crate::secrets::seal::set_for_this_test(Some(vec![7; 32]));
    assert_eq!(resolved, watch);
    assert_eq!(resolved.mode(Family::GuardsGit), Mode::Log);
}

#[test]
fn a_process_that_is_not_the_app_takes_the_start_only_to_tighten() {
    // [`ENV`], the start's resolution, raises the app's answer and never lowers it; read through
    // the test's stand-in for the environment, so a test run inside a chat reads as CI (#8238).
    let _home = OwnConfigHome::new();
    let named = plane("[policy]\ntemplate = \"open\"\n", None);
    let watch = Resolved::of(&Settings::default(), &Locks::none());
    crate::secrets::seal::set_for_this_test(None);
    set_in_the_app_for_this_test(false);
    answered_by_the_app(Some(watch.clone()));
    set_started_for_this_test(Some("guards.git=enforce"));
    let tightened = in_force(named.path());
    set_started_for_this_test(Some("secrets=off"));
    let not_loosened = in_force(named.path());
    set_started_for_this_test(None);
    set_in_the_app_for_this_test(true);
    crate::secrets::seal::set_for_this_test(Some(vec![7; 32]));
    assert_eq!(watch.mode(Family::GuardsGit), Mode::Log);
    assert_eq!(tightened.mode(Family::GuardsGit), Mode::Enforce);
    assert_eq!(not_loosened.mode(Family::Secrets), Mode::Enforce);
}

#[test]
fn in_the_app_a_press_reaches_every_chat_at_once() {
    let _home = OwnConfigHome::new();
    let root = plane("[policy]\ntemplate = \"strict\"\n", None);
    at_start(root.path());
    std::fs::write(
        root.path().join("charter.toml"),
        "[policy]\ntemplate = \"open\"\n",
    )
    .expect("the committed file");
    // Loosened in the file, not pressed: still strict, and a tightening is never waited for.
    assert_eq!(in_force(root.path()).mode(Family::GuardsGit), Mode::Enforce);
    press(root.path(), &digest_of(root.path())).expect("pressed");
    assert_eq!(in_force(root.path()).mode(Family::GuardsGit), Mode::Off);
}

#[test]
fn a_press_on_a_file_that_changed_since_it_was_shown_accepts_nothing() {
    let _home = OwnConfigHome::new();
    let root = plane("[policy]\ntemplate = \"hold\"\n", None);
    at_start(root.path());
    let shown = digest_of(root.path());
    std::fs::write(
        root.path().join("charter.toml"),
        "[policy]\ntemplate = \"open\"\n",
    )
    .expect("changed after it was shown");
    assert!(press(root.path(), &shown).is_err());
    assert_eq!(
        accepted(root.path()).mode(Family::GuardsMerge),
        Mode::Enforce
    );
}

#[test]
fn the_committed_file_is_read_at_head_not_as_the_working_tree_has_it() {
    let _home = OwnConfigHome::new();
    let root = plane("[policy]\ntemplate = \"strict\"\n", None);
    let git = |args: &[&str]| {
        let mut git = std::process::Command::new("git");
        git.arg("-C")
            .arg(root.path())
            .args(args)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1");
        let ran = crate::forklock::output(&mut git).expect("git runs");
        assert!(ran.status.success(), "{args:?}: {ran:?}");
    };
    git(&["init", "-q"]);
    git(&["add", "charter.toml"]);
    git(&[
        "-c",
        "user.name=t",
        "-c",
        "user.email=t@example.invalid",
        "commit",
        "-q",
        "-m",
        "p",
    ]);
    // Loosened in the working tree, never committed: not the project's.
    std::fs::write(
        root.path().join("charter.toml"),
        "[policy]\ntemplate = \"open\"\n",
    )
    .expect("the working tree");
    assert_eq!(Settings::read(root.path()).template, Template::Strict);
}

#[test]
fn the_resolved_policy_reads_back_as_it_was_spelled_and_a_missing_family_is_enforced() {
    let resolved = Resolved::of(&said("[policy]\ntemplate = \"team\"\n"), &Locks::none());
    // The spelling carries no opt-in (`team` enforces `guards.merge`, so has none), so compare it.
    assert_eq!(
        Resolved::parse(&resolved.spelled()).spelled(),
        resolved.spelled()
    );
    assert_eq!(
        Resolved::parse("network=off").mode(Family::GuardsGit),
        Mode::Enforce
    );
    assert_eq!(
        Resolved::parse("network=off").mode(Family::Network),
        Mode::Off
    );
}

#[test]
fn a_logged_refusal_is_one_quiet_line_of_rule_family_chat_and_host() {
    let plane = tempfile::tempdir().expect("a folder");
    let allowed = judged(
        plane.path(),
        Some(CHAT),
        Family::Network,
        Mode::Log,
        "egress-refused",
        Some("example.com"),
        "refused",
    );
    assert_eq!(allowed, None);
    let log = read_log(plane.path(), CHAT);
    assert_eq!(log.len(), 1);
    assert_eq!(log[0].rule, "egress-refused");
    assert_eq!(log[0].family, "network");
    assert_eq!(log[0].chat, CHAT);
    assert_eq!(log[0].host.as_deref(), Some("example.com"));
    let line =
        std::fs::read_to_string(log_file(plane.path(), CHAT).expect("a file")).expect("the log");
    let keys: Vec<String> =
        serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(line.trim())
            .expect("one object")
            .keys()
            .cloned()
            .collect();
    assert_eq!(keys, ["at", "rule", "family", "chat", "host"]);
}

#[test]
fn an_off_refusal_allows_and_writes_nothing_and_an_enforced_one_refuses() {
    let plane = tempfile::tempdir().expect("a folder");
    let off = judged(
        plane.path(),
        Some(CHAT),
        Family::Skills,
        Mode::Off,
        "r",
        None,
        1,
    );
    assert_eq!(off, None);
    let enforced = judged(
        plane.path(),
        Some(CHAT),
        Family::Skills,
        Mode::Enforce,
        "r",
        None,
        1,
    );
    assert_eq!(enforced, Some(1));
    assert!(!log_dir(plane.path()).exists());
}

#[test]
fn secrets_under_watch_still_mask() {
    let _home = OwnConfigHome::new();
    let values = vec!["s3cr3t-value".to_owned()];
    for text in [
        "",
        "[policy]\ntemplate = \"watch\"\n",
        "[policy]\ntemplate = \"hold\"\n",
    ] {
        let root = plane(text, None);
        at_start(root.path());
        let masked = crate::secrets::masked_of(root.path(), (Some(CHAT), None), &values);
        assert_eq!(masked, values.as_slice(), "{text:?}");
        assert_eq!(
            crate::secrets::redact(b"token s3cr3t-value", masked),
            b"token ***"
        );
    }
}

#[test]
fn secrets_off_or_logged_stop_masking_only_once_the_person_pressed() {
    let _home = OwnConfigHome::new();
    let values = vec!["s3cr3t-value".to_owned()];
    for (mode, lines) in [(Mode::Off, 0), (Mode::Log, 1)] {
        let root = plane(&format!("[policy]\nsecrets = \"{}\"\n", mode.word()), None);
        // Not pressed: still masked, and nothing logged.
        at_start(root.path());
        assert_eq!(
            crate::secrets::masked_of(root.path(), (Some(CHAT), None), &values),
            values.as_slice()
        );
        press(root.path(), &digest_of(root.path())).expect("the press is kept");
        assert!(crate::secrets::masked_of(root.path(), (Some(CHAT), None), &values).is_empty());
        assert_eq!(read_log(root.path(), CHAT).len(), lines, "{}", mode.word());
    }
}

#[test]
fn an_acceptance_whose_seal_does_not_hold_counts_as_none() {
    let _home = OwnConfigHome::new();
    let root = plane("[policy]\ntemplate = \"open\"\n", None);
    at_start(root.path());
    press(root.path(), &digest_of(root.path())).expect("the press is kept");
    assert_eq!(accepted(root.path()).mode(Family::GuardsGit), Mode::Off);
    // Something other than the app writes an acceptance of its own beside the seal.
    let file = crate::sandbox::local::path(root.path());
    let text = std::fs::read_to_string(&file).expect("this machine's file");
    let mut doc: serde_json::Value = serde_json::from_str(&text).expect("JSON");
    doc["policy_accepted"]["guards.release"] = serde_json::json!("enforce");
    std::fs::write(&file, doc.to_string()).expect("written");
    assert!(crate::sandbox::local::policy_unsealed(root.path()));
    // One was kept, and this is not it: strict until the person presses again.
    assert_eq!(accepted(root.path()).mode(Family::GuardsGit), Mode::Enforce);
    assert_eq!(at_start(root.path()).mode(Family::GuardsGit), Mode::Enforce);
}

#[test]
fn a_process_that_cannot_seal_cannot_accept_a_loosening() {
    let _home = OwnConfigHome::new();
    let root = plane("[policy]\ntemplate = \"open\"\n", None);
    crate::secrets::seal::set_for_this_test(None);
    let pressed = press(root.path(), &digest_of(root.path()));
    crate::secrets::seal::set_for_this_test(Some(vec![7; 32]));
    assert!(pressed.is_err());
    assert_eq!(accepted(root.path()).mode(Family::GuardsGit), Mode::Log);
}

/// The machine file's text, and a way to put it back.
fn machine_file(root: &Path) -> std::path::PathBuf {
    crate::sandbox::local::path(root)
}

#[test]
fn an_acceptance_removed_after_one_was_kept_reads_as_strict() {
    // The review of #6992's M75 round, B1: deleting the sealed record never drops a forbid.
    let _home = OwnConfigHome::new();
    let root = plane("[policy]\ntemplate = \"open\"\n", None);
    press(root.path(), &digest_of(root.path())).expect("pressed");
    assert_eq!(in_force(root.path()).mode(Family::GuardsGit), Mode::Off);
    let file = machine_file(root.path());
    let mut doc: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&file).expect("kept")).expect("JSON");
    let object = doc.as_object_mut().expect("an object");
    object.remove("policy_accepted");
    object.remove("policy_seal");
    std::fs::write(&file, doc.to_string()).expect("written");
    assert_eq!(in_force(root.path()), broken_accepted());
}

#[test]
fn an_acceptance_removed_while_the_seal_key_does_not_read_is_broken_never_none() {
    // #7153: with no key nothing verifies, but the keyring's marker still says one was kept, so
    // a record taken away is broken, never the shipped default, and no accepted deny is dropped.
    let _home = OwnConfigHome::new();
    let root = plane("[policy]\ntemplate = \"open\"\n", None);
    press(root.path(), &digest_of(root.path())).expect("pressed");
    std::fs::remove_file(machine_file(root.path())).expect("the record gone");
    crate::secrets::seal::set_for_this_test(None);
    let record = crate::sandbox::local::policy_accepted_record(root.path());
    crate::secrets::seal::set_for_this_test(Some(vec![7; 32]));
    assert_eq!(record, crate::sandbox::local::PolicyAccepted::Broken);
}

#[test]
fn an_older_sealed_acceptance_put_back_reads_as_strict() {
    let _home = OwnConfigHome::new();
    let root = plane("[policy]\ntemplate = \"open\"\n", None);
    press(root.path(), &digest_of(root.path())).expect("pressed open");
    let file = machine_file(root.path());
    let open_copy = std::fs::read_to_string(&file).expect("kept");
    // The project tightens; the app keeps that as accepted.
    std::fs::write(
        root.path().join("charter.toml"),
        "[policy]\ntemplate = \"strict\"\n",
    )
    .expect("tightened");
    assert_eq!(in_force(root.path()).mode(Family::GuardsGit), Mode::Enforce);
    // Something puts back the older, sealed, looser copy, and loosens the file again.
    std::fs::write(&file, open_copy).expect("replayed");
    std::fs::write(
        root.path().join("charter.toml"),
        "[policy]\ntemplate = \"open\"\n",
    )
    .expect("loosened");
    assert_eq!(in_force(root.path()), broken_accepted());
}

#[test]
fn a_tightening_the_app_saw_holds_when_the_committed_file_goes_back() {
    let _home = OwnConfigHome::new();
    let root = plane("[policy]\ntemplate = \"watch\"\n", None);
    assert_eq!(in_force(root.path()).mode(Family::GuardsMerge), Mode::Log);
    // Tightened, seen once by the app (no chat start in between)...
    std::fs::write(
        root.path().join("charter.toml"),
        "[policy]\ntemplate = \"hold\"\n",
    )
    .expect("tightened");
    assert_eq!(
        in_force(root.path()).mode(Family::GuardsMerge),
        Mode::Enforce
    );
    // ...then rolled back: the forbid stays until the person presses.
    std::fs::write(
        root.path().join("charter.toml"),
        "[policy]\ntemplate = \"watch\"\n",
    )
    .expect("rolled back");
    assert_eq!(
        in_force(root.path()).mode(Family::GuardsMerge),
        Mode::Enforce
    );
}

#[test]
fn with_no_anchor_a_fresh_install_runs_the_shipped_default() {
    // The M75 review, round 2: no keyring anchor and no record is a fresh install.
    let _home = OwnConfigHome::new();
    let root = plane("[policy]\ntemplate = \"open\"\n", None);
    assert_eq!(
        crate::sandbox::local::policy_accepted_record(root.path()),
        crate::sandbox::local::PolicyAccepted::Never
    );
    assert_eq!(
        accepted(root.path()),
        Resolved::of(&Settings::default(), &Locks::none())
    );
}

#[test]
fn a_whole_machine_file_put_back_from_before_a_tightening_reads_as_strict() {
    // The M75 review, round 2: the anchor in the keyring is the newest the app has seen, so a
    // machine file restored whole from before a tightening is older than it.
    let _home = OwnConfigHome::new();
    let root = plane("[policy]\ntemplate = \"watch\"\n", None);
    press(root.path(), &digest_of(root.path())).expect("watch accepted");
    let file = machine_file(root.path());
    let before = std::fs::read_to_string(&file).expect("kept at watch");
    std::fs::write(
        root.path().join("charter.toml"),
        "[policy]\ntemplate = \"strict\"\n",
    )
    .expect("tightened");
    assert_eq!(in_force(root.path()).mode(Family::GuardsGit), Mode::Enforce);
    std::fs::write(&file, before).expect("restored from before");
    std::fs::write(
        root.path().join("charter.toml"),
        "[policy]\ntemplate = \"watch\"\n",
    )
    .expect("loosened");
    assert_eq!(in_force(root.path()), broken_accepted());
}

/// A pair nothing covers, as a cross-persona dispatch from `root` would be judged.
fn a_dispatch_across_personas(root: &Path) -> crate::dispatchgrant::Covers {
    crate::dispatchgrant::covers(
        Some("steward"),
        "devops",
        &crate::dispatchgrant::InForce::read(root, Vec::new()),
        &Locks::none(),
    )
}

#[test]
fn a_record_removed_under_its_anchor_refuses_every_dispatch_across_personas() {
    // The M75 review (instruction 63): `strict` alone would drop the forbids and nevers the lost
    // record carried, so a dispatch to another persona is refused until the person presses.
    let _home = OwnConfigHome::new();
    let root = plane("[policy]\ntemplate = \"open\"\n", None);
    press(root.path(), &digest_of(root.path())).expect("pressed");
    assert!(!broken(root.path()));
    let file = machine_file(root.path());
    let mut doc: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&file).expect("kept")).expect("JSON");
    let object = doc.as_object_mut().expect("an object");
    object.remove("policy_accepted");
    object.remove("policy_seal");
    std::fs::write(&file, doc.to_string()).expect("written");
    assert!(broken(root.path()));
    // Refused as strict mode's, by the unaccepted policy (ADR 0130 §7), never blamed on the
    // nevers, which the broken acceptance alone leaves unread.
    assert_eq!(
        a_dispatch_across_personas(root.path()),
        crate::dispatchgrant::Covers::NeversUnaccepted
    );
    // The press, on the committed file as it stands, mends it.
    press(root.path(), &digest_of(root.path())).expect("pressed again");
    assert!(!broken(root.path()));
    assert_ne!(
        a_dispatch_across_personas(root.path()),
        crate::dispatchgrant::Covers::Unread
    );
}

#[test]
fn a_git_folder_copied_aside_and_back_is_no_fresh_install() {
    // The M75 review, round 3: the clone key carries the identity of `.git`, so copying it aside
    // and back makes a new one. The anchor is keyed by the plane's real path, so the record that
    // clone key lacks is a record gone, not a fresh install.
    let _home = OwnConfigHome::new();
    let root = plane("[policy]\ntemplate = \"open\"\n", None);
    let git = |args: &[&str]| {
        let mut git = std::process::Command::new("git");
        git.current_dir(root.path())
            .args(args)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1");
        let ran = crate::forklock::output(&mut git).expect("git runs");
        assert!(ran.status.success(), "{args:?}: {ran:?}");
    };
    git(&["init", "-q"]);
    git(&["add", "charter.toml"]);
    git(&[
        "-c",
        "user.name=t",
        "-c",
        "user.email=t@example.invalid",
        "commit",
        "-q",
        "-m",
        "p",
    ]);
    press(root.path(), &digest_of(root.path())).expect("pressed");
    assert_eq!(in_force(root.path()).mode(Family::GuardsGit), Mode::Off);
    let before = crate::sandbox::local::clone_key(root.path());
    let dot_git = root.path().join(".git");
    let copy = root.path().join("g");
    let mut cp = std::process::Command::new("cp");
    cp.arg("-R").arg(&dot_git).arg(&copy);
    assert!(
        crate::forklock::output(&mut cp)
            .expect("cp runs")
            .status
            .success()
    );
    std::fs::rename(&dot_git, root.path().join("old")).expect("aside");
    std::fs::rename(&copy, &dot_git).expect("back");
    assert_ne!(
        crate::sandbox::local::clone_key(root.path()),
        before,
        "a new clone key"
    );
    assert!(broken(root.path()));
    assert_eq!(in_force(root.path()), broken_accepted());
    assert_eq!(
        a_dispatch_across_personas(root.path()),
        crate::dispatchgrant::Covers::NeversUnaccepted
    );
}

#[test]
fn a_press_after_the_local_file_changed_what_was_shown_accepts_nothing() {
    // The re-review of #6992, S2: the digest is of the modes resolved from HEAD, the local file
    // and the locks, so a change to any of them since the window showed it refuses the press.
    let _home = OwnConfigHome::new();
    let root = plane("[policy]\ntemplate = \"open\"\n", None);
    at_start(root.path());
    let shown = digest_of(root.path());
    std::fs::write(
        root.path().join("charter.local.toml"),
        "[policy]\nguards.git = \"enforce\"\n",
    )
    .expect("the local file");
    assert!(press(root.path(), &shown).is_err());
    assert_eq!(accepted(root.path()).mode(Family::GuardsGit), Mode::Log);
    // What the window shows now is what a press accepts.
    let standing = standing(root.path());
    press(root.path(), &standing.digest).expect("pressed on what was shown");
    assert_eq!(accepted(root.path()).mode(Family::GuardsGit), Mode::Enforce);
    assert_eq!(accepted(root.path()).mode(Family::GuardsMerge), Mode::Off);
}

#[test]
fn a_head_git_cannot_read_is_strict_and_never_the_working_tree_file() {
    // The re-review of #6992: a repository whose `HEAD` git cannot read (here, one with no
    // commit) is enforced, whatever its working tree's file says.
    let _home = OwnConfigHome::new();
    let root = plane("[policy]\ntemplate = \"open\"\n", None);
    let ran = crate::forklock::output(
        std::process::Command::new("git")
            .arg("-C")
            .arg(root.path())
            .args(["init", "-q"])
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1"),
    )
    .expect("git runs");
    assert!(ran.status.success(), "{ran:?}");
    let settings = Settings::read(root.path());
    assert_eq!(settings.template, Template::Strict);
    assert!(!settings.refused.is_empty());
    // A plane that is no repository at all reads its file as it stands.
    let plain = plane("[policy]\ntemplate = \"open\"\n", None);
    assert_eq!(Settings::read(plain.path()).template, Template::Open);
}

#[test]
fn a_chats_log_stops_growing_at_its_most_lines() {
    // The re-review of #6992, S3: a chat cannot fill the disk through its log.
    let root = tempfile::tempdir().expect("a folder");
    let path = log_file(root.path(), CHAT).expect("a log file");
    std::fs::create_dir_all(path.parent().expect("its folder")).expect("its folder");
    std::fs::write(&path, "{}\n".repeat(MOST_LINES)).expect("a full log");
    write_line(root.path(), CHAT, Family::GuardsGit, "A3", None);
    let kept = std::fs::read_to_string(&path).expect("the log");
    assert_eq!(kept.lines().count(), MOST_LINES);
}

#[test]
fn a_sealed_acceptance_whose_anchor_is_gone_is_broken() {
    // The re-review of #6992: the app keeps the anchor before the record, so a sealed record
    // the keyring has no anchor for was not kept as it stands.
    let _home = OwnConfigHome::new();
    let root = plane("[policy]\ntemplate = \"open\"\n", None);
    press(root.path(), &digest_of(root.path())).expect("pressed");
    assert_eq!(in_force(root.path()).mode(Family::GuardsGit), Mode::Off);
    crate::secrets::seal::forget_kept_for_this_test();
    assert!(broken(root.path()));
    assert_eq!(in_force(root.path()), broken_accepted());
}

#[test]
fn a_seal_key_another_program_made_breaks_every_acceptance_until_the_next_press() {
    // The re-review of #6992, S4: a key the app does not own may be known to whoever made it.
    let _home = OwnConfigHome::new();
    let never = plane("[policy]\ntemplate = \"open\"\n", None);
    crate::secrets::seal::set_foreign_for_this_test(true);
    let found = (broken(never.path()), in_force(never.path()));
    crate::secrets::seal::set_foreign_for_this_test(false);
    assert!(found.0, "a project never pressed is broken too");
    assert_eq!(found.1, broken_accepted());
}

// ---- The Q308 follow-up, item 1: the sandbox level ------------------------------------------

#[test]
fn the_sandbox_level_is_the_sandbox_mode_else_the_templates() {
    for (text, level) in [
        ("", SandboxLevel::Floor),
        ("[policy]\ntemplate = \"open\"\n", SandboxLevel::Off),
        ("[policy]\ntemplate = \"hold\"\n", SandboxLevel::Floor),
        ("[policy]\ntemplate = \"team\"\n", SandboxLevel::Full),
        // Strict leaves it to `[sandbox]`, as before Q308: the floor where it names no mode.
        ("[policy]\ntemplate = \"strict\"\n", SandboxLevel::Floor),
        (
            "[policy]\ntemplate = \"strict\"\n[sandbox]\nmode = \"on\"\n",
            SandboxLevel::Full,
        ),
        (
            "[policy]\ntemplate = \"open\"\n[sandbox]\nmode = \"on\"\n",
            SandboxLevel::Full,
        ),
        (
            "[policy]\ntemplate = \"team\"\n[sandbox]\nmode = \"off\"\n",
            SandboxLevel::Off,
        ),
        // `never` refuses the team's off, and a mode purlis cannot read is `on`.
        (
            "[sandbox]\nmode = \"off\"\npolicy = \"never\"\n",
            SandboxLevel::Full,
        ),
        ("[sandbox]\nmode = \"maybe\"\n", SandboxLevel::Full),
        // A bad `[policy]` value is strict, and `[sandbox]` still decides.
        ("[policy]\ntemplate = \"lenient\"\n", SandboxLevel::Floor),
    ] {
        let settings = said(text);
        assert_eq!(settings.level(), level, "{text:?}");
        assert_eq!(
            settings.mode(Family::Sandbox),
            mode_of_level(level),
            "{text:?}"
        );
        assert_eq!(
            Resolved::of(&settings, &Locks::none()).level(),
            level,
            "{text:?}"
        );
    }
}

#[test]
fn the_local_file_can_raise_the_level_but_never_lower_it() {
    let raised = plane(
        "[policy]\ntemplate = \"watch\"\n",
        Some("[policy]\ntemplate = \"team\"\n"),
    );
    assert_eq!(Settings::read(raised.path()).level(), SandboxLevel::Full);
    let lowered = plane(
        "[policy]\ntemplate = \"team\"\n",
        Some("[policy]\ntemplate = \"open\"\n[sandbox]\nmode = \"off\"\n"),
    );
    assert_eq!(Settings::read(lowered.path()).level(), SandboxLevel::Full);
}

#[test]
fn a_lock_on_the_sandbox_keeps_a_wrap_whatever_the_template() {
    let open = said("[policy]\ntemplate = \"open\"\n");
    let locks = Locks::locking_enforcement(Family::Sandbox);
    let resolved = Resolved::of(&open, &locks);
    assert_eq!(resolved.level(), SandboxLevel::Floor);
    assert_eq!(resolved.mode(Family::Sandbox), Mode::Enforce);
}

#[test]
fn the_level_reads_back_as_spelled_and_an_acceptance_from_before_it_is_the_floor() {
    let team = Resolved::of(&said("[policy]\ntemplate = \"team\"\n"), &Locks::none());
    assert!(
        team.spelled().contains("sandbox=full"),
        "{}",
        team.spelled()
    );
    assert_eq!(Resolved::parse(&team.spelled()).spelled(), team.spelled());
    // #6992 kept the sandbox as a mode: `enforce` was a wrap, at least the floor.
    assert_eq!(
        Resolved::parse("sandbox=enforce").level(),
        SandboxLevel::Floor
    );
    assert_eq!(Resolved::parse("sandbox=off").level(), SandboxLevel::Off);
    // A level it cannot read is the strictest.
    assert_eq!(Resolved::parse("network=off").level(), SandboxLevel::Full);
}

#[test]
fn a_process_that_is_not_the_app_never_runs_a_level_looser_than_the_file_says() {
    let _home = OwnConfigHome::new();
    let named = plane("[policy]\ntemplate = \"open\"\n", None);
    let open = Resolved::of(&said("[policy]\ntemplate = \"open\"\n"), &Locks::none());
    let team = Resolved::of(&said("[policy]\ntemplate = \"team\"\n"), &Locks::none());
    crate::secrets::seal::set_for_this_test(None);
    set_in_the_app_for_this_test(false);
    answered_by_the_app(Some(open));
    let under_open = sandbox_level(named.path(), || SandboxLevel::Full);
    answered_by_the_app(Some(team));
    let under_team = sandbox_level(named.path(), || SandboxLevel::Floor);
    answered_by_the_app(None);
    let unanswered = sandbox_level(named.path(), || SandboxLevel::Off);
    set_in_the_app_for_this_test(true);
    crate::secrets::seal::set_for_this_test(Some(vec![7; 32]));
    assert_eq!(under_open, SandboxLevel::Full);
    assert_eq!(under_team, SandboxLevel::Full);
    // No answer is strict: never below the floor, whatever the file says.
    assert_eq!(unanswered, SandboxLevel::Floor);
}

#[test]
fn a_loosened_level_waits_for_the_press_and_the_window_is_told_it_by_its_words() {
    let _home = OwnConfigHome::new();
    let root = plane("[policy]\ntemplate = \"team\"\n", None);
    assert_eq!(at_start(root.path()).level(), SandboxLevel::Full);
    std::fs::write(
        root.path().join("charter.toml"),
        "[policy]\ntemplate = \"watch\"\n",
    )
    .expect("loosened");
    assert_eq!(at_start(root.path()).level(), SandboxLevel::Full);
    let standing = standing(root.path());
    assert_eq!(
        standing.level,
        Some((SandboxLevel::Full, SandboxLevel::Floor))
    );
    assert!(
        standing
            .waiting
            .iter()
            .all(|(family, _, _)| *family != Family::Sandbox)
    );
    press(root.path(), &standing.digest).expect("pressed");
    assert_eq!(at_start(root.path()).level(), SandboxLevel::Floor);
    assert_eq!(level_waiting(root.path()), None);
}

#[test]
fn ports_are_never_logged_the_kernel_tells_nothing_it_let_through() {
    // Ruling Q328: `ports` is off or enforce; `log` is enforced, and said.
    let settings = said("[policy]\ntemplate = \"open\"\nports = \"log\"\n");
    assert_eq!(settings.mode(Family::Ports), Mode::Enforce);
    assert!(!settings.refused.is_empty());
    // Only `ports` is enforced: the rest of the project's policy stands (the review of #7105).
    assert_eq!(settings.template, Template::Open);
    assert_eq!(settings.mode(Family::Network), Mode::Off);
    assert_eq!(settings.mode(Family::GuardsGit), Mode::Off);
    // A value purlis cannot read still makes the whole policy strict.
    let unread = said("[policy]\ntemplate = \"open\"\nports = \"loud\"\n");
    assert_eq!(unread.template, Template::Strict);
    for template in Template::ALL {
        assert_ne!(
            template.mode(Family::Ports),
            Mode::Log,
            "{}",
            template.word()
        );
    }
    assert_eq!(
        said("[policy]\nports = \"off\"\n").mode(Family::Ports),
        Mode::Off
    );
}

#[test]
fn a_team_off_answer_the_project_never_committed_never_lowers_the_accepted_level() {
    // The review of #7105: the team's-off answer is kept unsealed, so it lowers the sealed level
    // only for an off the project committed and still says, which this person accepted.
    let _home = OwnConfigHome::new();
    let root = plane("[policy]\ntemplate = \"team\"\n", None);
    press(root.path(), &digest_of(root.path())).expect("pressed");
    assert_eq!(accepted(root.path()).level(), SandboxLevel::Full);
    crate::sandbox::local::answer_team_off(
        root.path(),
        crate::sandbox::local::TeamOffAnswer {
            accepted: true,
            rest: Default::default(),
        },
    )
    .expect("an answer written beside the seal");
    assert_eq!(accepted(root.path()).level(), SandboxLevel::Full);
    assert_eq!(at_start(root.path()).level(), SandboxLevel::Full);
}

#[test]
fn a_broken_acceptance_runs_the_full_sandbox_never_the_floor() {
    // The review of #7105: a broken acceptance is never looser than the full sandbox it may have
    // kept.
    let _home = OwnConfigHome::new();
    let root = plane("[policy]\ntemplate = \"team\"\n", None);
    press(root.path(), &digest_of(root.path())).expect("pressed");
    crate::secrets::seal::forget_kept_for_this_test();
    assert!(broken(root.path()));
    assert_eq!(accepted(root.path()).level(), SandboxLevel::Full);
    assert_eq!(accepted(root.path()), broken_accepted());
}

/// **The `vaults` family** (item 4 of the Q308 follow-up): off or enforce only. `open`, or
/// `vaults = "off"` once the person pressed, opens a registered vault to a chat of any persona;
/// `strict`, `watch`, `hold` and `team` keep a vault to the personas it is tagged for.
#[test]
fn vaults_off_opens_a_registered_vault_and_watch_hold_and_team_keep_it_enforced() {
    use crate::secrets::{Ctx, Env, brokered};
    let _home = OwnConfigHome::new();
    for (text, opened) in [
        ("[policy]\ntemplate = \"strict\"\n", false),
        ("[policy]\ntemplate = \"watch\"\n", false),
        ("[policy]\ntemplate = \"hold\"\n", false),
        ("[policy]\ntemplate = \"team\"\n", false),
        ("[policy]\ntemplate = \"strict\"\nvaults = \"off\"\n", true),
        ("[policy]\ntemplate = \"open\"\n", true),
    ] {
        let root = plane(text, None);
        std::fs::write(
            root.path().join("vaults.json"),
            serde_json::json!({ "vaults": {
                "prod": {"provider": "plain-file", "config": {"file": "prod.json"}, "persona": "devops"},
            }})
            .to_string(),
        )
        .expect("the registry");
        at_start(root.path());
        press(root.path(), &digest_of(root.path())).expect("the press is kept");
        assert_eq!(
            mode(root.path(), Family::Vaults) == Mode::Off,
            opened,
            "{text}"
        );
        let ctx = Ctx::new(root.path(), Env::of(&[]));
        assert_eq!(
            brokered::authorise(&ctx, Some("steward"), "prod").is_ok(),
            opened,
            "{text}"
        );
        // Its own persona, always; a vault the project does not register, never.
        assert_eq!(brokered::authorise(&ctx, Some("devops"), "prod"), Ok(()));
        assert!(
            brokered::authorise(&ctx, Some("devops"), "nope").is_err(),
            "{text}"
        );
    }
}

/// A plane whose project lets masking and the vaults check go, pressed: and the chain that
/// dispatched a chat enforced both (the review of #7113).
fn loosened_plane() -> tempfile::TempDir {
    let root = plane("[policy]\nsecrets = \"off\"\nvaults = \"off\"\n", None);
    at_start(root.path());
    press(root.path(), &digest_of(root.path())).expect("the press is kept");
    root
}

const STRICT_CHAIN: &str = "secrets=enforce,vaults=enforce";

#[test]
fn a_dispatched_chat_s_output_is_masked_where_its_chain_masked_it() {
    let _home = OwnConfigHome::new();
    let values = vec!["s3cr3t-value".to_owned()];
    let root = loosened_plane();
    assert!(crate::secrets::masked_of(root.path(), (Some(CHAT), None), &values).is_empty());
    assert_eq!(
        crate::secrets::masked_of(root.path(), (Some(CHAT), Some(STRICT_CHAIN)), &values),
        values.as_slice()
    );
}

#[test]
fn a_dispatched_chat_s_vaults_are_checked_where_its_chain_checked_them() {
    let _home = OwnConfigHome::new();
    let root = loosened_plane();
    let ctx = crate::secrets::Ctx::new(root.path(), crate::secrets::Env::of(&[]));
    assert!(crate::secrets::brokered::vaults_off(&ctx));
    assert!(!crate::secrets::brokered::vaults_off(
        &ctx.under_chain(Some(STRICT_CHAIN))
    ));
}

#[test]
fn every_family_q308b_added_switches_under_open_and_keeps_its_template_defaults() {
    // Q308b, item 7 of the follow-up: the nine families switch, each at its template's mode.
    let nine = Family::ALL
        .into_iter()
        .filter(|family| family.added_by_q308b())
        .collect::<Vec<_>>();
    assert_eq!(nine.len(), 9);
    for family in nine {
        assert!(family.switchable(), "{}", family.key());
        // Q329: `trust` is enforced under every template but `open`.
        let floor = if family == Family::Trust {
            Mode::Enforce
        } else {
            Mode::Log
        };
        for (template, want) in [
            ("open", Mode::Off),
            ("watch", floor),
            ("hold", floor),
            ("team", Mode::Enforce),
            ("strict", Mode::Enforce),
        ] {
            let settings = said(&format!("[policy]\ntemplate = \"{template}\"\n"));
            assert_eq!(
                under(&settings, &Locks::none(), family),
                want,
                "{template} {}",
                family.key()
            );
        }
        let off = said(&format!(
            "[policy]\ntemplate = \"strict\"\n{} = \"off\"\n",
            family.key()
        ));
        assert_eq!(
            under(&off, &Locks::none(), family),
            Mode::Off,
            "{}",
            family.key()
        );
        // An administrator's lock still wins.
        assert_eq!(
            under(&off, &Locks::locking_enforcement(family), family),
            Mode::Enforce,
            "{}",
            family.key()
        );
    }
}

#[test]
fn the_rules_of_the_nine_families_are_known_to_their_own_family_alone() {
    // The app keeps a line a chat's process hands over only for a rule it knows (#7061).
    for (family, rule) in [
        (Family::GuardsForge, RULE_FORGE_WORKSPACE),
        (Family::HarnessMode, RULE_ASKS_NOBODY),
        (Family::Tools, RULE_DENY_LIST),
        (Family::Trust, RULE_PROFILE_APPROVAL),
        (Family::Trust, RULE_DECLARATION_APPROVAL),
        (Family::Runners, RULE_RUNNER_DISPATCH),
        (Family::Runners, RULE_RUNNER_WRITE),
        (Family::Consents, RULE_WINDOW_ONLY_ASK),
        (Family::Limits, RULE_COMMIT_RATE),
        (Family::Limits, "dispatch.depth"),
        (Family::Limits, "dispatch.running-per-chat"),
        (Family::GuardsPlane, "A3"),
        (Family::GuardsShape, "caps"),
    ] {
        assert!(known_rule(family, rule), "{} {rule}", family.key());
        assert!(!known_rule(Family::Dispatch, rule), "{rule}");
    }
    assert!(!known_rule(Family::Limits, "dispatch.anything"));
    assert!(!known_rule(Family::GuardsGit, "A3"));
}

#[test]
fn a_project_that_named_guards_git_keeps_the_plane_roots_arms_as_strict_after_their_move() {
    // #7104: A3 and A3b moved from `guards.git` to `guards.plane` (Q308b). A project on `watch`
    // that enforced `guards.git` keeps them enforced; one that names `guards.plane` decides.
    for (text, want) in [
        ("[policy]\nguards.git = \"enforce\"\n", Mode::Enforce),
        (
            "[policy]\ntemplate = \"hold\"\nguards.git = \"enforce\"\n",
            Mode::Enforce,
        ),
        ("[policy]\n", Mode::Log),
        (
            "[policy]\ntemplate = \"strict\"\nguards.git = \"off\"\n",
            Mode::Enforce,
        ),
        (
            "[policy]\nguards.git = \"enforce\"\nguards.plane = \"log\"\n",
            Mode::Log,
        ),
    ] {
        assert_eq!(
            under(&said(text), &Locks::none(), Family::GuardsPlane),
            want,
            "{text}"
        );
    }
    // An administrator's lock on `guards.git` held A3 and A3b at enforce before the move, and
    // still does, whatever the project says of either family (the re-review of #7104).
    assert_eq!(
        under(
            &said("[policy]\nguards.shape = \"off\"\n"),
            &Locks::parse(
                r#"{"enforcement": ["guards.git"]}"#,
                Path::new("/etc/purlis/policy.json")
            ),
            Family::GuardsShape
        ),
        Mode::Off,
        "a lock on guards.git leaves guards.shape the project's"
    );
    let git_locked = Locks::parse(
        r#"{"enforcement": ["guards.git"]}"#,
        Path::new("/etc/purlis/policy.json"),
    );
    for text in [
        "[policy]\n",
        "[policy]\ntemplate = \"open\"\n",
        "[policy]\nguards.git = \"off\"\nguards.plane = \"off\"\n",
        "[policy]\nguards.shape = \"off\"\n",
    ] {
        assert_eq!(
            under(&said(text), &git_locked, Family::GuardsPlane),
            Mode::Enforce,
            "{text}"
        );
        // Only `guards.plane` moves with it: `guards.shape` stays the project's to switch, so a
        // refused lock file (which locks everything) cannot pass this test (#7155).
        assert_eq!(
            under(&said(text), &git_locked, Family::GuardsShape),
            under(&said(text), &Locks::none(), Family::GuardsShape),
            "{text}"
        );
    }
}

/// `git <args>` in `root`, with no configuration but the repository's.
fn git_in(root: &Path, args: &[&str]) -> std::process::Output {
    let mut git = std::process::Command::new("git");
    git.arg("-C")
        .arg(root)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1");
    crate::forklock::output(&mut git).expect("git runs")
}

/// A plane whose file says `committed`, committed at `HEAD`.
fn a_committed_plane(committed: &str) -> tempfile::TempDir {
    let root = plane(committed, None);
    for args in [
        &["init", "-q"][..],
        &["add", "charter.toml"],
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.invalid",
            "commit",
            "-q",
            "-m",
            "p",
        ],
    ] {
        let ran = git_in(root.path(), args);
        assert!(ran.status.success(), "{args:?}: {ran:?}");
    }
    root
}

/// The object file of the committed settings file's blob, which git cannot read once it is gone.
fn the_files_blob(root: &Path) -> PathBuf {
    let ran = git_in(root, &["rev-parse", "HEAD:charter.toml"]);
    assert!(ran.status.success(), "{ran:?}");
    let sha = String::from_utf8(ran.stdout).expect("utf-8");
    let sha = sha.trim();
    root.join(".git/objects").join(&sha[..2]).join(&sha[2..])
}

#[test]
fn a_blob_git_cannot_read_at_head_is_strict_and_only_a_missing_path_is_no_file() {
    // #7073: `git show` exits 128 for a blob it cannot read as well as for a path that is not
    // there. Only git's own "no such path" reads as a project that says nothing.
    let _home = OwnConfigHome::new();
    let root = a_committed_plane("[policy]\ntemplate = \"open\"\n");
    assert_eq!(Settings::read(root.path()).template, Template::Open);
    std::fs::remove_file(the_files_blob(root.path())).expect("the blob gone");
    let settings = Settings::read(root.path());
    assert_eq!(settings.template, Template::Strict);
    assert!(settings.unread);

    // A file on disk and never committed, and one in no commit at all: no file at `HEAD`.
    let uncommitted = a_committed_plane("");
    let ran = git_in(
        uncommitted.path(),
        &["rm", "-q", "--cached", "charter.toml"],
    );
    assert!(ran.status.success(), "{ran:?}");
    let ran = git_in(
        uncommitted.path(),
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.invalid",
            "commit",
            "-q",
            "-m",
            "untracked",
        ],
    );
    assert!(ran.status.success(), "{ran:?}");
    std::fs::write(
        uncommitted.path().join("charter.toml"),
        "[policy]\ntemplate = \"open\"\n",
    )
    .expect("on disk");
    let settings = Settings::read(uncommitted.path());
    assert_eq!(settings.template, Template::Watch, "{settings:?}");
    assert!(!settings.unread);
    std::fs::remove_file(uncommitted.path().join("charter.toml")).expect("gone from disk");
    let settings = Settings::read(uncommitted.path());
    assert_eq!(settings.template, Template::Watch, "{settings:?}");
    assert!(!settings.unread);
}

#[test]
fn the_committed_file_at_head_is_read_with_no_program_started() {
    // #8068, FS-C1c: `HEAD` and its blob are read in this process, and each read reads them as
    // they stand, so the working tree's file is still never the project's.
    let _home = OwnConfigHome::new();
    let open = "[policy]\ntemplate = \"open\"\n";
    let root = a_committed_plane(open);
    std::fs::write(
        root.path().join("charter.toml"),
        "[policy]\ntemplate = \"strict\"\n",
    )
    .expect("an edit not committed");
    let (text, tally) = crate::forklock::counting::counted(|| committed_text(root.path()));
    assert_eq!(text, Ok(Some(open.to_owned())));
    assert_eq!(tally.started, 0, "{:?}", tally.programs);
    let (_, tally) = crate::forklock::counting::counted(|| in_force(root.path()));
    assert_eq!(tally.started, 0, "{:?}", tally.programs);

    // A commit that moves `HEAD` is read at once: nothing was kept from the read before.
    for args in [
        &["add", "charter.toml"][..],
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.invalid",
            "commit",
            "-q",
            "-m",
            "strict",
        ],
    ] {
        let ran = git_in(root.path(), args);
        assert!(ran.status.success(), "{args:?}: {ran:?}");
    }
    assert_eq!(Settings::read(root.path()).template, Template::Strict);
}

#[test]
fn a_plane_below_its_repositorys_top_reads_its_own_file_at_head_in_process() {
    // `./charter.toml` is the plane's own file, as git names it asked in the plane's folder,
    // not the one at the repository's top.
    let _home = OwnConfigHome::new();
    let top = plane("[policy]\ntemplate = \"strict\"\n", None);
    let below = top.path().join("below");
    std::fs::create_dir(&below).expect("a folder below");
    std::fs::write(
        below.join("charter.toml"),
        "[policy]\ntemplate = \"open\"\n",
    )
    .expect("its file");
    for args in [
        &["init", "-q"][..],
        &["add", "."],
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.invalid",
            "commit",
            "-q",
            "-m",
            "p",
        ],
    ] {
        let ran = git_in(top.path(), args);
        assert!(ran.status.success(), "{args:?}: {ran:?}");
    }
    let (text, tally) = crate::forklock::counting::counted(|| committed_text(&below));
    assert_eq!(text, Ok(Some("[policy]\ntemplate = \"open\"\n".to_owned())));
    assert_eq!(tally.started, 0, "{:?}", tally.programs);
}

#[test]
fn under_a_brokered_commands_isolation_git_reads_the_committed_file() {
    // An isolation gives git a ceiling and pinned git directories the in-process read does not
    // take, so git is asked there, and answers as it always has.
    let _home = OwnConfigHome::new();
    let open = "[policy]\ntemplate = \"open\"\n";
    let root = a_committed_plane(open);
    let held = crate::worktree::git::Isolated::default();
    let (text, tally) = crate::forklock::counting::counted(|| {
        crate::worktree::git::isolated(&held, || committed_text(root.path()))
    });
    assert_eq!(text, Ok(Some(open.to_owned())));
    assert!(tally.started > 0, "git was not asked");
}

/// The arguments that commit what is staged.
const COMMIT: [&str; 8] = [
    "-c",
    "user.name=t",
    "-c",
    "user.email=t@example.invalid",
    "commit",
    "-q",
    "-m",
    "p",
];

/// The project at `root` reads as a file that does not read: `strict`.
fn assert_reads_strict(root: &Path) {
    let settings = Settings::read(root);
    assert_eq!(settings.template, Template::Strict, "{settings:?}");
    assert!(settings.unread);
}

/// Takes the object `rev` names out of `root`'s repository, as a damaged clone might lack it.
fn lose_object(root: &Path, rev: &str) {
    let named = git_in(root, &["rev-parse", rev]);
    assert!(named.status.success(), "{rev}: {named:?}");
    let id = String::from_utf8(named.stdout).expect("utf-8");
    let id = id.trim();
    let common = git_in(root, &["rev-parse", "--git-common-dir"]);
    let common = root.join(String::from_utf8(common.stdout).expect("utf-8").trim());
    std::fs::remove_file(common.join("objects").join(&id[..2]).join(&id[2..]))
        .expect("a loose object");
}

#[test]
fn a_head_whose_tree_is_missing_is_strict_not_a_project_that_says_nothing() {
    // #8238: `HEAD` resolves, and `git show` says the file "exists on disk, but not in 'HEAD'"
    // where it could not read `HEAD`'s tree at all.
    let _home = OwnConfigHome::new();
    let root = a_committed_plane("[policy]\ntemplate = \"open\"\n");
    lose_object(root.path(), "HEAD^{tree}");
    assert!(committed_text(root.path()).is_err());
    assert_reads_strict(root.path());
}

#[test]
fn a_head_whose_commit_is_missing_is_strict_not_a_project_that_says_nothing() {
    let _home = OwnConfigHome::new();
    let root = a_committed_plane("[policy]\ntemplate = \"open\"\n");
    lose_object(root.path(), "HEAD");
    assert!(committed_text(root.path()).is_err());
    assert_reads_strict(root.path());
}

#[test]
fn a_tree_missing_on_the_way_to_a_plane_below_the_top_is_strict() {
    // `HEAD`'s own tree reads; the tree of the plane's folder below it does not.
    let _home = OwnConfigHome::new();
    let top = plane("[policy]\ntemplate = \"strict\"\n", None);
    let below = top.path().join("below");
    std::fs::create_dir(&below).expect("a folder below");
    std::fs::write(
        below.join("charter.toml"),
        "[policy]\ntemplate = \"open\"\n",
    )
    .expect("its file");
    for args in [&["init", "-q"][..], &["add", "."], &COMMIT] {
        let ran = git_in(top.path(), args);
        assert!(ran.status.success(), "{args:?}: {ran:?}");
    }
    lose_object(top.path(), "HEAD:below");
    assert!(committed_text(&below).is_err());
}

#[test]
fn a_worktree_whose_commondir_names_another_repository_is_strict() {
    // A linked worktree's `HEAD`, detached, is its own and resolves. Its git directory is kept
    // outside the repository's `worktrees` (a layout the link check takes), and its `commondir`
    // names an empty repository, where no object of it is: `git show` says "exists on disk,
    // but not in 'HEAD'" (#8238).
    let _home = OwnConfigHome::new();
    let main = a_committed_plane("[policy]\ntemplate = \"open\"\n");
    let elsewhere = tempfile::tempdir().expect("a folder");
    let linked = elsewhere.path().join("linked");
    let added = git_in(
        main.path(),
        &[
            "worktree",
            "add",
            "-q",
            "--detach",
            linked.to_str().expect("utf-8"),
        ],
    );
    assert!(added.status.success(), "{added:?}");
    let admin = elsewhere.path().join("admin");
    std::fs::rename(main.path().join(".git/worktrees/linked"), &admin).expect("moved");
    std::fs::write(
        linked.join(".git"),
        format!("gitdir: {}\n", admin.display()),
    )
    .expect("the link");
    let other = elsewhere.path().join("other");
    std::fs::create_dir(&other).expect("a folder");
    let init = git_in(&other, &["init", "-q"]);
    assert!(init.status.success(), "{init:?}");
    std::fs::write(
        admin.join("commondir"),
        format!("{}\n", other.join(".git").display()),
    )
    .expect("the wrong commondir");
    let resolves = git_in(&linked, &["rev-parse", "--verify", "--quiet", "HEAD"]);
    assert!(resolves.status.success(), "{resolves:?}");
    let shown = git_in(&linked, &["show", "HEAD:./charter.toml"]);
    assert_eq!(shown.status.code(), Some(128), "{shown:?}");
    assert!(committed_text(&linked).is_err());
    assert_reads_strict(&linked);
}

#[test]
fn git_asked_of_a_head_that_reads_and_holds_no_file_says_the_project_says_nothing() {
    // The other side of #8238: every tree reads and none names the file. Under an isolation,
    // so git is asked and not the in-process read.
    let _home = OwnConfigHome::new();
    let root = a_committed_plane("");
    for args in [&["rm", "-q", "--cached", "charter.toml"][..], &COMMIT] {
        let ran = git_in(root.path(), args);
        assert!(ran.status.success(), "{args:?}: {ran:?}");
    }
    let held = crate::worktree::git::Isolated::default();
    let (text, tally) = crate::forklock::counting::counted(|| {
        crate::worktree::git::isolated(&held, || committed_text(root.path()))
    });
    assert_eq!(text, Ok(None));
    assert!(tally.started > 0, "git was not asked");
}

#[test]
fn a_head_git_could_not_read_once_is_never_kept_as_accepted() {
    // #7073: strict while git cannot read `HEAD`, and back to what was pressed once it can,
    // with no press: a git that failed once is no tightening the project made.
    let _home = OwnConfigHome::new();
    let root = a_committed_plane("[policy]\ntemplate = \"open\"\n");
    press(root.path(), &digest_of(root.path())).expect("pressed");
    assert_eq!(in_force(root.path()).mode(Family::GuardsGit), Mode::Off);
    // `HEAD` names a branch with no commit for a moment, as a git cut short might leave it.
    let branch = git_in(root.path(), &["symbolic-ref", "HEAD"]);
    let branch = String::from_utf8(branch.stdout).expect("utf-8");
    let ran = git_in(root.path(), &["symbolic-ref", "HEAD", "refs/heads/not-yet"]);
    assert!(ran.status.success(), "{ran:?}");
    assert_eq!(in_force(root.path()), Resolved::strict());
    assert!(in_force(root.path()).denies().is_all());
    let ran = git_in(root.path(), &["symbolic-ref", "HEAD", branch.trim()]);
    assert!(ran.status.success(), "{ran:?}");
    // Every dispatch across personas was denied while it could not read, and that deny is no
    // more kept than the modes are (#7153): nothing is denied, and no deny waits to be lifted.
    assert!(in_force(root.path()).denies().is_empty());
    assert!(standing(root.path()).lifted.is_empty());
    assert_eq!(in_force(root.path()).mode(Family::GuardsGit), Mode::Off);
    assert!(waiting(root.path()).is_empty());
}

#[test]
fn a_git_folder_git_cannot_read_is_strict_and_never_the_working_tree_file() {
    // #7073: git calls a plane whose `.git/HEAD` is corrupted no repository, as it calls one
    // with no `.git`. Only one with no `.git` at all reads its working tree's file.
    let _home = OwnConfigHome::new();
    let root = a_committed_plane("[policy]\ntemplate = \"open\"\n");
    std::fs::write(root.path().join(".git/HEAD"), "not a ref\n").expect("a corrupted HEAD");
    assert_eq!(Settings::read(root.path()).template, Template::Strict);
    std::fs::remove_dir_all(root.path().join(".git")).expect("no repository");
    assert_eq!(Settings::read(root.path()).template, Template::Open);
}

#[test]
fn a_log_line_is_not_a_read_of_the_whole_log() {
    // #7073: the cap counts the lines once and keeps the count, full or not.
    let root = tempfile::tempdir().expect("a folder");
    let path = log_file(root.path(), CHAT).expect("a log file");
    std::fs::create_dir_all(path.parent().expect("its folder")).expect("its folder");
    std::fs::write(&path, "{}\n".repeat(MOST_LINES - 2)).expect("a log near full");
    let before = counted_whole();
    for _ in 0..4 {
        write_line(root.path(), CHAT, Family::GuardsGit, "A3", None);
    }
    assert_eq!(counted_whole() - before, 1, "counted once");
    let kept = std::fs::read_to_string(&path).expect("the log");
    assert_eq!(kept.lines().count(), MOST_LINES);
    // A log taken away is counted again, from nothing.
    std::fs::remove_file(&path).expect("the log gone");
    write_line(root.path(), CHAT, Family::GuardsGit, "A3", None);
    assert_eq!(read_log(root.path(), CHAT).len(), 1);
}

#[test]
fn a_press_with_a_seal_key_another_program_made_says_how_to_recover_and_then_accepts() {
    // #7073, #7714, #9193: Accept says when this happens without claiming who made the item, and
    // names the press that recovers; once the item is gone, the next press accepts.
    let _home = OwnConfigHome::new();
    let root = plane("[policy]\ntemplate = \"open\"\n", None);
    crate::secrets::seal::set_foreign_for_this_test(true);
    let refused = press(root.path(), &digest_of(root.path()));
    crate::secrets::seal::set_foreign_for_this_test(false);
    let why = refused.expect_err("nothing accepted").to_string();
    assert_eq!(why, crate::secrets::seal::FOREIGN_KEY);
    assert!(
        why.contains("after an update that macOS treats as a different app"),
        "{why}"
    );
    assert!(
        !why.contains("earlier build"),
        "never claims the origin: {why}"
    );
    assert!(why.contains("Make a new key and accept"), "{why}");
    press(root.path(), &digest_of(root.path())).expect("accepted once the item is gone");
    assert!(!broken(root.path()));
    assert_eq!(in_force(root.path()).mode(Family::GuardsGit), Mode::Off);
}

// ---- lineage and protected branches: an allowance and a list read as `[policy]` is ---------------

/// `text` written as the plane's committed file and committed.
fn commit_file(root: &Path, text: &str) {
    std::fs::write(root.join("charter.toml"), text).expect("written");
    for args in [
        &["add", "charter.toml"][..],
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.invalid",
            "commit",
            "-q",
            "-m",
            "x",
        ],
    ] {
        let ran = git_in(root, args);
        assert!(ran.status.success(), "{args:?}: {ran:?}");
    }
}

const DENY_LINEAGE: &str = "[policy]\nlineage = \"deny\"\n";

#[test]
fn lineage_is_on_where_nothing_is_set_and_guards_forge_has_no_say_in_it() {
    let _home = OwnConfigHome::new();
    for text in [
        "",
        "[policy]\n",
        "[policy]\nlineage = \"allow\"\n",
        "[policy]\nguards.forge = \"off\"\n",
        "[policy]\nguards.forge = \"log\"\n",
        "[policy]\nguards.forge = \"enforce\"\n",
        "[policy]\ntemplate = \"strict\"\n",
    ] {
        let root = a_committed_plane(text);
        assert!(lineage_in_force(root.path()), "{text}");
    }
}

#[test]
fn tightening_guards_forge_from_off_to_log_does_not_turn_lineage_on() {
    let _home = OwnConfigHome::new();
    for forge in ["off", "log", "enforce"] {
        let root = a_committed_plane(&format!("{DENY_LINEAGE}guards.forge = \"{forge}\"\n"));
        assert!(!lineage_in_force(root.path()), "{forge}");
    }
}

#[test]
fn a_commit_that_denies_lineage_takes_effect_at_once() {
    let _home = OwnConfigHome::new();
    let root = a_committed_plane("[policy]\n");
    assert!(lineage_in_force(root.path()));
    commit_file(root.path(), DENY_LINEAGE);
    assert!(!lineage_in_force(root.path()));
    assert!(!standing(root.path()).lineage_waiting);
}

#[test]
fn a_commit_that_allows_lineage_again_waits_for_the_press() {
    let _home = OwnConfigHome::new();
    let root = a_committed_plane(DENY_LINEAGE);
    assert!(!lineage_in_force(root.path()));
    commit_file(root.path(), "[policy]\n");
    assert!(!lineage_in_force(root.path()), "still denied until pressed");
    let waiting = standing(root.path());
    assert!(waiting.lineage_waiting);
    press(root.path(), &waiting.digest).expect("pressed");
    assert!(lineage_in_force(root.path()));
    assert!(!standing(root.path()).lineage_waiting);
}

#[test]
fn a_lock_holds_lineage_off_and_a_refused_lock_file_does_too() {
    let policy = std::path::Path::new("/etc/purlis/policy.json");
    let held = Locks::parse(r#"{"sandbox": {"lineage": false}}"#, policy);
    assert!(held.forbids_lineage());
    assert!(!Resolved::of(&said(""), &held).lineage());
    assert!(!Locks::none().forbids_lineage());
    assert!(Resolved::of(&said(""), &Locks::none()).lineage());
    for text in [r#"{"sandbox": {"lineage": true}}"#, r#"{"sandbox": {}}"#] {
        assert!(!Locks::parse(text, policy).forbids_lineage(), "{text}");
    }
    let refused = Locks::parse("not json", policy);
    assert!(refused.forbids_lineage());
    assert!(!Resolved::of(&said(""), &refused).lineage());
}

#[test]
fn a_value_purlis_cannot_read_means_no_lineage() {
    for text in [
        "[policy]\nlineage = \"maybe\"\n",
        "[policy]\nlineage = true\n",
        "[policy]\nlineage = 1\n",
        "[policy]\nlineage = [\"allow\"]\n",
        "[policy]\ntemplate = \"loose\"\n",
        "[policy]\nnot_a_family = \"off\"\n",
        "policy = [unclosed\n",
        "policy = 3\n",
    ] {
        let settings = said(text);
        assert!(settings.lineage_denied, "{text}");
        assert!(!Resolved::of(&settings, &Locks::none()).lineage(), "{text}");
    }
    assert!(!said("[policy]\nlineage = \"allow\"\n").lineage_denied);
}

#[test]
fn a_head_git_cannot_read_means_no_lineage_and_is_never_kept() {
    let _home = OwnConfigHome::new();
    let root = a_committed_plane("[policy]\n");
    assert!(lineage_in_force(root.path()));
    std::fs::remove_file(the_files_blob(root.path())).expect("the blob gone");
    assert!(!lineage_in_force(root.path()));
}

#[test]
fn the_local_file_can_deny_lineage_and_never_allow_it() {
    let denied = plane(DENY_LINEAGE, Some("[policy]\nlineage = \"allow\"\n"));
    assert!(Settings::read(denied.path()).lineage_denied);
    let local = plane("[policy]\n", Some(DENY_LINEAGE));
    assert!(Settings::read(local.path()).lineage_denied);
}

#[test]
fn lineage_in_the_working_tree_alone_changes_nothing() {
    let _home = OwnConfigHome::new();
    let root = a_committed_plane(DENY_LINEAGE);
    assert!(!lineage_in_force(root.path()));
    std::fs::write(root.path().join("charter.toml"), "[policy]\n").expect("edited, not committed");
    assert!(!lineage_in_force(root.path()));
}

const PROTECT: &str = "[risk]\nprotected_branches = [\"m75-policy\", \"phase-1-proven\"]\n";

#[test]
fn the_protected_branches_are_read_from_head() {
    let _home = OwnConfigHome::new();
    let root = a_committed_plane(PROTECT);
    assert_eq!(
        protected_branches_in_force(root.path()),
        ["m75-policy", "phase-1-proven"]
    );
}

#[test]
fn a_protected_list_edited_or_broken_in_the_working_tree_loses_nothing() {
    let _home = OwnConfigHome::new();
    let root = a_committed_plane(PROTECT);
    assert_eq!(protected_branches_in_force(root.path()).len(), 2);
    for edited in [
        "",
        "[risk]\nprotected_branches = [\"x\"]\n",
        "risk = [unclosed\n",
    ] {
        std::fs::write(root.path().join("charter.toml"), edited).expect("not committed");
        assert_eq!(
            protected_branches_in_force(root.path()),
            ["m75-policy", "phase-1-proven"],
            "{edited}"
        );
    }
}

#[test]
fn a_commit_that_drops_a_protection_waits_for_the_press_and_one_that_adds_holds_at_once() {
    let _home = OwnConfigHome::new();
    let root = a_committed_plane(PROTECT);
    assert_eq!(protected_branches_in_force(root.path()).len(), 2);
    // A name added: at once.
    commit_file(
        root.path(),
        "[risk]\nprotected_branches = [\"m75-policy\", \"phase-1-proven\", \"lts/*\"]\n",
    );
    assert_eq!(
        protected_branches_in_force(root.path()),
        ["lts/*", "m75-policy", "phase-1-proven"]
    );
    // A name dropped: held until the person presses.
    commit_file(
        root.path(),
        "[risk]\nprotected_branches = [\"m75-policy\"]\n",
    );
    assert_eq!(protected_branches_in_force(root.path()).len(), 3);
    let waiting = standing(root.path());
    assert_eq!(waiting.protection_lifted, ["lts/*", "phase-1-proven"]);
    press(root.path(), &waiting.digest).expect("pressed");
    assert_eq!(protected_branches_in_force(root.path()), ["m75-policy"]);
}

#[test]
fn a_head_git_cannot_read_keeps_the_accepted_protected_list() {
    let _home = OwnConfigHome::new();
    let root = a_committed_plane(PROTECT);
    assert_eq!(protected_branches_in_force(root.path()).len(), 2);
    std::fs::remove_file(the_files_blob(root.path())).expect("the blob gone");
    assert_eq!(
        protected_branches_in_force(root.path()),
        ["m75-policy", "phase-1-proven"]
    );
}

#[test]
fn the_protected_list_and_the_lineage_denial_are_kept_and_read_back() {
    let settings = said(&format!("{DENY_LINEAGE}{PROTECT}"));
    let resolved = Resolved::of(&settings, &Locks::none());
    let kept = resolved.as_kept_for_test();
    let back = Resolved::of_kept_for_test(&kept);
    assert!(!resolved.lineage());
    assert!(!back.lineage());
    assert_eq!(back.protected_branches(), ["m75-policy", "phase-1-proven"]);
    // An acceptance from before either key existed reads as allowed, with nothing protected.
    let old = Resolved::of(&said(""), &Locks::none()).as_kept_for_test();
    let read = Resolved::of_kept_for_test(&old);
    assert!(read.lineage());
    assert!(read.protected_branches().is_empty());
}

// ---- the workflows a chat may dispatch (#8381) ------------------------------------------------

const DISPATCH: &str = "[workflow_dispatch]\n\"Acme/App\" = [\"ci.yml\", \"stories.yaml\"]\n";

#[test]
fn a_project_that_lists_no_workflow_lets_none_be_dispatched() {
    for settings in [Settings::from_text(None), said(""), said("[policy]\n")] {
        assert!(settings.dispatchable.is_empty());
    }
}

#[test]
fn only_a_github_repo_and_a_workflows_file_name_are_listed() {
    let settings = said(concat!(
        "[workflow_dispatch]\n",
        "\"Acme/App\" = [\"ci.yml\", \"ci.yml\", \"161335\", \"x/ci.yml\", \"..yml\", ",
        "\".hidden.yml\", \"ci%2Fx.yml\", \"notes.txt\", 7]\n",
        "\"group/sub/proj\" = [\"ci.yml\"]\n",
        "\"no-owner\" = [\"ci.yml\"]\n",
        "\"acme/lib\" = \"ci.yml\"\n",
    ));
    assert_eq!(settings.dispatchable, ["acme/app:ci.yml"]);
    assert_eq!(
        dispatchable_for(&settings.dispatchable, "acme/app"),
        ["ci.yml"]
    );
    assert!(dispatchable_for(&settings.dispatchable, "acme/lib").is_empty());
}

#[test]
fn a_policy_that_does_not_read_lists_no_dispatchable_workflow() {
    for text in [
        format!("{DISPATCH}[policy]\nnot_a_family = \"off\"\n"),
        format!("policy = 3\n{DISPATCH}"),
        "workflow_dispatch = [unclosed\n".to_owned(),
    ] {
        assert!(said(&text).dispatchable.is_empty(), "{text}");
    }
}

#[test]
fn a_workflow_listed_only_in_the_local_file_is_not_dispatchable() {
    let _home = OwnConfigHome::new();
    let root = plane("", Some(DISPATCH));
    assert!(Settings::read(root.path()).dispatchable.is_empty());
}

#[test]
fn a_commit_that_adds_a_workflow_waits_for_the_press_and_one_that_drops_it_holds_at_once() {
    let _home = OwnConfigHome::new();
    let root = a_committed_plane("");
    assert!(dispatchable_workflows_in_force(root.path()).is_empty());
    // Listed: still refused until the person presses.
    commit_file(root.path(), DISPATCH);
    assert!(dispatchable_workflows_in_force(root.path()).is_empty());
    let waiting = standing(root.path());
    assert_eq!(
        waiting.dispatch_added,
        ["acme/app:ci.yml", "acme/app:stories.yaml"]
    );
    assert!(waiting.waits());
    press(root.path(), &waiting.digest).expect("pressed");
    assert_eq!(
        dispatchable_workflows_in_force(root.path()),
        ["acme/app:ci.yml", "acme/app:stories.yaml"]
    );
    // Dropped: at once, with no press.
    commit_file(
        root.path(),
        "[workflow_dispatch]\n\"acme/app\" = [\"ci.yml\"]\n",
    );
    assert_eq!(
        dispatchable_workflows_in_force(root.path()),
        ["acme/app:ci.yml"]
    );
    assert!(standing(root.path()).dispatch_added.is_empty());
}

#[test]
fn a_workflow_listed_in_the_working_tree_alone_is_not_dispatchable() {
    let _home = OwnConfigHome::new();
    let root = a_committed_plane("");
    assert!(dispatchable_workflows_in_force(root.path()).is_empty());
    std::fs::write(root.path().join("charter.toml"), DISPATCH).expect("edited, not committed");
    assert!(dispatchable_workflows_in_force(root.path()).is_empty());
}

#[test]
fn the_dispatchable_workflows_are_kept_and_read_back_and_an_old_acceptance_lists_none() {
    let resolved = Resolved::of(&said(DISPATCH), &Locks::none());
    let back = Resolved::of_kept_for_test(&resolved.as_kept_for_test());
    assert_eq!(
        back.dispatchable_workflows(),
        ["acme/app:ci.yml", "acme/app:stories.yaml"]
    );
    let old =
        Resolved::of_kept_for_test(&Resolved::of(&said(""), &Locks::none()).as_kept_for_test());
    assert!(old.dispatchable_workflows().is_empty());
    assert!(resolved.loosens(&old));
    assert!(!old.loosens(&resolved));
}

// ---- the CI storage host named for a GitLab instance (G9b-I) -------------------------------------

const STORAGE: &str = "[gitlab_ci_storage]\n\"Git.Corp.Example:8443\" = \"Objects.Corp.Example\"\n\"gitlab.example.org\" = \"artifacts.example.org\"\n";

#[test]
fn a_project_that_names_no_ci_storage_host_follows_none() {
    for settings in [Settings::from_text(None), said(""), said("[policy]\n")] {
        assert!(settings.ci_storage.is_empty());
    }
}

#[test]
fn one_storage_host_is_named_per_instance_by_host_and_port() {
    let settings = said(STORAGE);
    assert_eq!(
        settings.ci_storage,
        [
            "git.corp.example:8443=objects.corp.example",
            "gitlab.example.org=artifacts.example.org"
        ]
    );
    let named = &settings.ci_storage;
    assert_eq!(
        ci_storage_for(named, "git.corp.example", 8443).as_deref(),
        Some("objects.corp.example")
    );
    assert_eq!(
        ci_storage_for(named, "GITLAB.example.org", 443).as_deref(),
        Some("artifacts.example.org")
    );
    // The same host at another port is another instance, and names nothing.
    assert_eq!(ci_storage_for(named, "git.corp.example", 443), None);
    assert_eq!(ci_storage_for(named, "gitlab.example.org", 8443), None);
    assert_eq!(ci_storage_for(named, "gitlab.com", 443), None);
}

#[test]
fn only_a_host_name_for_an_instance_is_named_and_two_for_one_instance_name_none() {
    let settings = said(concat!(
        "[gitlab_ci_storage]\n",
        "\"a.example\" = [\"s.example\"]\n",
        "\"b.example\" = \"https://s.example/bucket\"\n",
        "\"c.example\" = \"s.example:9000\"\n",
        "\"d.example\" = \"10.0.0.7\"\n",
        "\"e.example:0\" = \"s.example\"\n",
        "\"f.example:08443\" = \"s.example\"\n",
        "\"localhost\" = \"s.example\"\n",
        "\"g.example\" = \"-s.example\"\n",
        "\"h.example\" = \"s.example\"\n",
        "\"h.example:443\" = \"t.example\"\n",
        "\"i.example:443\" = \"s.example\"\n",
    ));
    assert_eq!(settings.ci_storage, ["i.example=s.example"]);
}

#[test]
fn a_policy_that_does_not_read_names_no_ci_storage_host() {
    for text in [
        format!("{STORAGE}[policy]\nnot_a_family = \"off\"\n"),
        format!("policy = 3\n{STORAGE}"),
        "gitlab_ci_storage = [unclosed\n".to_owned(),
    ] {
        assert!(said(&text).ci_storage.is_empty(), "{text}");
    }
}

#[test]
fn a_storage_host_named_only_in_the_local_file_is_not_followed() {
    let _home = OwnConfigHome::new();
    let root = plane("", Some(STORAGE));
    assert!(Settings::read(root.path()).ci_storage.is_empty());
}

#[test]
fn a_commit_that_names_a_storage_host_waits_for_the_press_and_one_that_drops_it_holds_at_once() {
    let _home = OwnConfigHome::new();
    let root = a_committed_plane("");
    assert!(gitlab_ci_storage_in_force(root.path()).is_empty());
    commit_file(root.path(), STORAGE);
    assert!(gitlab_ci_storage_in_force(root.path()).is_empty());
    let waiting = standing(root.path());
    assert_eq!(
        waiting.ci_storage_added,
        [
            "git.corp.example:8443=objects.corp.example",
            "gitlab.example.org=artifacts.example.org"
        ]
    );
    assert!(waiting.waits());
    press(root.path(), &waiting.digest).expect("pressed");
    assert_eq!(gitlab_ci_storage_in_force(root.path()).len(), 2);
    // Dropped: at once, with no press. Named again for another host: waits again.
    commit_file(
        root.path(),
        "[gitlab_ci_storage]\n\"gitlab.example.org\" = \"elsewhere.example.org\"\n",
    );
    assert!(gitlab_ci_storage_in_force(root.path()).is_empty());
    assert_eq!(
        standing(root.path()).ci_storage_added,
        ["gitlab.example.org=elsewhere.example.org"]
    );
}

#[test]
fn the_storage_hosts_are_kept_and_read_back_and_an_old_acceptance_names_none() {
    let resolved = Resolved::of(&said(STORAGE), &Locks::none());
    let back = Resolved::of_kept_for_test(&resolved.as_kept_for_test());
    assert_eq!(back.gitlab_ci_storage(), resolved.gitlab_ci_storage());
    let old =
        Resolved::of_kept_for_test(&Resolved::of(&said(""), &Locks::none()).as_kept_for_test());
    assert!(old.gitlab_ci_storage().is_empty());
    assert!(resolved.loosens(&old));
    assert!(!old.loosens(&resolved));
}

#[test]
fn a_named_storage_host_changes_the_digest_and_naming_none_keeps_it() {
    let plain = Resolved::of(&said("[policy]\n"), &Locks::none());
    let named = Resolved::of(&said(&format!("[policy]\n{STORAGE}")), &Locks::none());
    assert_ne!(digest(&plain), digest(&named));
    // A policy that names none spells its digest as it did before the table existed.
    assert!(!digest_text_for_test(&plain).contains("ci_storage"));
}

// ---- a chat merging from any step below: `[merge_lineage]` (#10502) -------------------------------

/// The text the window's press writes for the key.
const ANY_STEP: &str = "[merge_lineage]\nreach = \"any\"\n";

/// What the shipped `watch` digests, as it did before the key existed.
const WATCH_DIGESTED: &str = "sandbox=floor,network=log,ports=enforce,processes=enforce,\
    guards.git=log,guards.merge=log,guards.release=log,guards.save=log,guards.credential=enforce,\
    asks=log,dispatch=log,vaults=enforce,browser=enforce,skills=enforce,secrets=enforce,\
    secrets.credential_files=off,guards.issues=off,guards.forge=log,guards.shape=log,guards.plane=log,mode=log,\
    tools=log,trust=enforce,runners=log,consents=log,limits=log\n\
    \n\
    merges=false\nlineage=true\nprotected=\ndispatchable=";

/// `text` resolved with no lock of this machine's.
fn resolved(text: &str) -> Resolved {
    Resolved::of(&said(text), &Locks::none())
}

#[test]
fn the_text_the_press_writes_reads_as_any_step_with_nothing_refused() {
    for text in [ANY_STEP, "merge_lineage = { reach = \"any\" }\n"] {
        let settings = said(text);
        assert!(settings.merge_lineage, "{text}");
        assert_eq!(settings.merge_lineage_refused, None, "{text}");
        assert!(
            settings.refused.is_empty(),
            "{text}: {:?}",
            settings.refused
        );
    }
    for settings in [Settings::from_text(None), said(""), said("[policy]\n")] {
        assert!(!settings.merge_lineage);
        assert_eq!(settings.merge_lineage_refused, None);
    }
}

#[test]
fn a_merge_lineage_value_purlis_cannot_read_is_off_and_said() {
    for (text, value) in [
        ("[merge_lineage]\nreach = 7\n", "{ reach = 7 }"),
        (
            "[merge_lineage]\nreach = \"some\"\n",
            "{ reach = \"some\" }",
        ),
        ("[merge_lineage]\nreach = \"Any\"\n", "{ reach = \"Any\" }"),
        (
            "[merge_lineage]\nreach = [\"any\"]\n",
            "{ reach = [\"any\"] }",
        ),
        // A key this build does not know may narrow the reach, so it is never read as all of it.
        (
            "[merge_lineage]\nreach = \"any\"\nonly = 1\n",
            "{ reach = \"any\", only = 1 }",
        ),
        ("[merge_lineage]\n", "{}"),
        ("merge_lineage = \"any\"\n", "\"any\""),
        ("merge_lineage = true\n", "true"),
    ] {
        let settings = said(text);
        assert!(!settings.merge_lineage, "{text}");
        let why = settings.merge_lineage_refused.expect("said");
        // The order of a table's keys is the parser's, so the long one is checked by its ends.
        if text.contains("only") {
            assert!(
                why.contains("reach = \"any\"") && why.contains("only = 1"),
                "{why}"
            );
        } else {
            assert_eq!(
                why,
                format!("purlis can't read `[merge_lineage]` (`{value}`), so it is off.")
            );
        }
        assert!(
            settings.refused.is_empty(),
            "{text}: {:?}",
            settings.refused
        );
    }
}

#[test]
fn a_long_merge_lineage_value_is_cut_and_said_on_one_line() {
    let why = said(&format!(
        "[merge_lineage]\nreach = \"\"\"a\nb{}\"\"\"\n",
        "x".repeat(5000)
    ))
    .merge_lineage_refused
    .expect("said");
    assert!(why.chars().count() < 200, "{why}");
    assert!(!why.contains('\n'), "{why}");
    assert!(why.ends_with("so it is off."), "{why}");
}

/// The sentence is drawn with its backticks as code spans, so a backtick in the value would end
/// the span and let the value write the rest of the sentence.
#[test]
fn a_backtick_in_a_merge_lineage_value_cannot_end_the_quote() {
    let why = said("[merge_lineage]\nreach = \"x`), so it is on. `y\"\n")
        .merge_lineage_refused
        .expect("said");
    assert_eq!(
        why,
        "purlis can't read `[merge_lineage]` (`{ reach = \"x'), so it is on. 'y\" }`), so it is off."
    );
}

#[test]
fn a_merge_lineage_value_purlis_cannot_read_never_turns_the_project_strict() {
    let _lifted = lift_merge_lineage_gate();
    let _home = OwnConfigHome::new();
    let policy = "[policy]\nguards.merge = \"log\"\n";
    let root = a_committed_plane(policy);
    press(root.path(), &digest_of(root.path())).expect("pressed");
    let before = in_force(root.path());
    assert!(before.merges_opted_in());
    commit_file(
        root.path(),
        &format!("{policy}[merge_lineage]\nreach = 7\n"),
    );
    let after = in_force(root.path());
    assert!(after.merges_opted_in());
    assert_eq!(after, before);
    let standing = standing(root.path());
    assert!(!standing.waits());
    assert!(standing.refused.is_empty(), "{:?}", standing.refused);
    assert!(standing.said.merge_lineage_refused.is_some());
}

#[test]
fn a_policy_that_does_not_read_turns_merge_lineage_off() {
    for text in [
        format!("{ANY_STEP}[policy]\nnot_a_family = \"off\"\n"),
        format!("policy = 3\n{ANY_STEP}"),
        format!("{ANY_STEP}not toml"),
    ] {
        assert!(!said(&text).merge_lineage, "{text}");
    }
}

#[test]
fn merge_lineage_in_the_local_file_or_the_working_tree_alone_is_off() {
    let _lifted = lift_merge_lineage_gate();
    let _home = OwnConfigHome::new();
    let local = plane("", Some(ANY_STEP));
    assert!(!Settings::read(local.path()).merge_lineage);
    assert!(!standing(local.path()).merge_lineage_waiting);
    let edited = a_committed_plane("");
    std::fs::write(edited.path().join("charter.toml"), ANY_STEP).expect("edited, not committed");
    assert!(!committed(edited.path()).merge_lineage());
    assert!(!standing(edited.path()).waits());
}

#[test]
fn a_commit_that_adds_merge_lineage_waits_for_the_press_and_one_that_removes_it_holds_at_once() {
    let _lifted = lift_merge_lineage_gate();
    let _home = OwnConfigHome::new();
    let root = a_committed_plane("");
    let before = digest_of(root.path());
    commit_file(root.path(), ANY_STEP);
    assert!(!in_force(root.path()).merge_lineage());
    let waiting = standing(root.path());
    assert!(waiting.merge_lineage_waiting);
    assert!(waiting.waits());
    assert!(waiting.loosens_the_shipped);
    // A press on what was shown before the commit accepts nothing.
    assert!(press(root.path(), &before).is_err());
    assert!(!in_force(root.path()).merge_lineage());
    press(root.path(), &waiting.digest).expect("pressed");
    assert!(in_force(root.path()).merge_lineage());
    assert!(!standing(root.path()).waits());
    // Removed: at once, with no press, and kept, so adding it again waits again.
    commit_file(root.path(), "");
    assert!(!in_force(root.path()).merge_lineage());
    assert!(!standing(root.path()).waits());
    assert!(!accepted(root.path()).merge_lineage());
    commit_file(root.path(), ANY_STEP);
    assert!(!in_force(root.path()).merge_lineage());
    assert!(standing(root.path()).merge_lineage_waiting);
}

#[test]
fn removing_merge_lineage_is_a_tightening_the_acceptance_keeps() {
    let _lifted = lift_merge_lineage_gate();
    let on = resolved(ANY_STEP);
    let off = resolved("");
    assert!(on.loosens(&off));
    assert!(!off.loosens(&on));
    // What is in force differs from what was accepted, so the app keeps it, without the pair.
    let now = in_force_for_test(&off, &on);
    assert!(!now.merge_lineage());
    assert_ne!(now, on);
    assert!(!now.as_kept_for_test().contains_key("merge_lineage"));
    assert!(!in_force_for_test(&on, &off).merge_lineage());
    assert!(in_force_for_test(&on, &on).merge_lineage());
}

#[test]
fn merge_lineage_changes_the_digest_only_when_it_is_on() {
    let _lifted = lift_merge_lineage_gate();
    for text in ["", "[merge_lineage]\nreach = \"some\"\n"] {
        assert_eq!(
            digest_text_for_test(&resolved(text)),
            WATCH_DIGESTED,
            "{text}"
        );
    }
    assert_eq!(
        digest_text_for_test(&resolved(ANY_STEP)),
        format!("{WATCH_DIGESTED}\nmerge_lineage=any")
    );
}

#[test]
fn an_older_builds_acceptance_drops_merge_lineage_and_the_press_asks_again() {
    let _lifted = lift_merge_lineage_gate();
    let on = resolved(ANY_STEP);
    let kept = on.as_kept_for_test();
    assert_eq!(kept.get("merge_lineage").map(String::as_str), Some("any"));
    assert!(Resolved::of_kept_for_test(&kept).merge_lineage());
    let mut older = kept.clone();
    older.remove("merge_lineage");
    let older = Resolved::of_kept_for_test(&older);
    assert!(!older.merge_lineage());
    assert!(on.loosens(&older));
    // Only the word the press keeps is an acceptance.
    for word in ["", "true", "Any", "any,network=off"] {
        let mut other = kept.clone();
        other.insert("merge_lineage".to_owned(), word.to_owned());
        assert_eq!(Resolved::of_kept_for_test(&other), older, "{word}");
    }
}

#[test]
fn an_older_build_reads_a_kept_map_with_the_pair_as_the_same_map_without_it() {
    let _lifted = lift_merge_lineage_gate();
    let spelled = |kept: &BTreeMap<String, String>| {
        kept.iter()
            .map(|(key, word)| format!("{key}={word}"))
            .collect::<Vec<_>>()
            .join(",")
    };
    let mut kept = resolved(ANY_STEP).as_kept_for_test();
    let with = Resolved::parse(&spelled(&kept));
    assert!(kept.remove("merge_lineage").is_some());
    assert_eq!(with, Resolved::parse(&spelled(&kept)));
    assert!(!with.merge_lineage());
}

#[test]
fn merge_lineage_is_off_under_strict_a_broken_acceptance_and_outside_the_app() {
    let _lifted = lift_merge_lineage_gate();
    let _home = OwnConfigHome::new();
    for off in [
        Resolved::strict(),
        broken_accepted(),
        shipped(),
        Resolved::all(Mode::Off),
        Resolved::parse(&resolved(ANY_STEP).spelled()),
    ] {
        assert!(!off.merge_lineage());
    }
    let root = a_committed_plane(ANY_STEP);
    press(root.path(), &digest_of(root.path())).expect("pressed");
    assert!(in_force(root.path()).merge_lineage());
    // Outside the app nothing answers for it, committed and accepted or not.
    set_in_the_app_for_this_test(false);
    let outside = in_force(root.path());
    set_in_the_app_for_this_test(true);
    assert!(!outside.merge_lineage());
    // The record gone: strict, and the press is offered again.
    std::fs::remove_file(machine_file(root.path())).expect("the record gone");
    assert!(!in_force(root.path()).merge_lineage());
    let standing = standing(root.path());
    assert!(standing.broken);
    assert!(standing.merge_lineage_waiting);
}

// The gate as it ships, closed: none of these lifts it.

#[test]
fn as_shipped_a_committed_merge_lineage_changes_nothing_and_asks_nothing() {
    let _home = OwnConfigHome::new();
    assert!(!merge_lineage_gate_open());
    assert!(said(ANY_STEP).merge_lineage);
    let now = resolved(ANY_STEP);
    assert_eq!(now, resolved(""));
    assert!(!now.merge_lineage());
    assert!(!now.loosens(&resolved("")));
    assert_eq!(digest_text_for_test(&now), WATCH_DIGESTED);
    assert!(!now.as_kept_for_test().contains_key("merge_lineage"));
    let root = a_committed_plane(ANY_STEP);
    let standing = standing(root.path());
    assert!(!standing.merge_lineage_waiting);
    assert!(!standing.waits());
    assert!(!in_force(root.path()).merge_lineage());
}

#[test]
fn as_shipped_a_press_for_another_row_keeps_no_pair_for_merge_lineage() {
    let _home = OwnConfigHome::new();
    let root = a_committed_plane("");
    commit_file(root.path(), &format!("{DISPATCH}{ANY_STEP}"));
    let shown = standing(root.path());
    assert!(!shown.dispatch_added.is_empty());
    assert!(!shown.merge_lineage_waiting);
    press(root.path(), &shown.digest).expect("pressed");
    let crate::sandbox::local::PolicyAccepted::Held(kept) =
        crate::sandbox::local::policy_accepted_record(root.path())
    else {
        panic!("an acceptance is held");
    };
    assert!(kept.contains_key("workflow_dispatch"));
    assert!(!kept.contains_key("merge_lineage"), "{kept:?}");
    // Once the gate opens, the key still waits for a press of its own.
    let _lifted = lift_merge_lineage_gate();
    assert!(!in_force(root.path()).merge_lineage());
    assert!(standing(root.path()).merge_lineage_waiting);
}

#[test]
fn as_shipped_accepting_a_proposal_that_holds_merge_lineage_keeps_no_pair() {
    use crate::proposed::{Change, prepare, proposable, write_pinned};
    let _home = OwnConfigHome::new();
    let root = a_committed_plane("");
    // A chat's proposal, applied as the window applies one, committed, and Accept pressed.
    let rel = proposable(root.path(), &root.path().join("charter.toml")).expect("proposable");
    let whole = Change::Whole {
        content: ANY_STEP.to_owned(),
    };
    let made = prepare(root.path(), &rel, None, &whole).expect("made");
    write_pinned(root.path(), &rel, made.base.as_deref(), &made.after).expect("applied");
    commit_file(root.path(), &made.after);
    assert!(!standing(root.path()).waits());
    press(root.path(), &digest_of(root.path())).expect("pressed");
    let crate::sandbox::local::PolicyAccepted::Held(kept) =
        crate::sandbox::local::policy_accepted_record(root.path())
    else {
        panic!("an acceptance is held");
    };
    assert!(!kept.contains_key("merge_lineage"), "{kept:?}");
    let _lifted = lift_merge_lineage_gate();
    assert!(!in_force(root.path()).merge_lineage());
    assert!(standing(root.path()).merge_lineage_waiting);
}

#[test]
fn as_shipped_a_kept_pair_reads_as_off() {
    let _home = OwnConfigHome::new();
    let root = a_committed_plane(ANY_STEP);
    let kept = {
        let _lifted = lift_merge_lineage_gate();
        press(root.path(), &digest_of(root.path())).expect("pressed");
        assert!(in_force(root.path()).merge_lineage());
        resolved(ANY_STEP).as_kept_for_test()
    };
    assert!(kept.contains_key("merge_lineage"));
    assert!(!Resolved::of_kept_for_test(&kept).merge_lineage());
    assert!(!in_force(root.path()).merge_lineage());
    assert!(!standing(root.path()).waits());
}

// ---- where the key counts: `merge_lineage_in_force`, the one reader a merge asks (#10666) --------

/// A plane whose committed file says `text`, accepted as it stands.
fn an_accepted_plane(text: &str) -> tempfile::TempDir {
    let root = a_committed_plane(text);
    accept_what_stands(root.path());
    root
}

/// The person's Accept of what the project at `root` commits now.
fn accept_what_stands(root: &Path) {
    press(root, &digest_of(root)).expect("accepted");
}

/// What this machine holds as accepted for the project at `root`.
fn held(root: &Path) -> BTreeMap<String, String> {
    match crate::sandbox::local::policy_accepted_record(root) {
        crate::sandbox::local::PolicyAccepted::Held(kept) => kept,
        other => panic!("no acceptance is held: {other:?}"),
    }
}

/// S13: only in the working tree, whether it was never committed or no longer is.
#[test]
fn merge_lineage_in_the_working_tree_only_is_absent() {
    let _lifted = lift_merge_lineage_gate();
    let _home = OwnConfigHome::new();
    let never = an_accepted_plane("");
    std::fs::write(never.path().join("charter.toml"), ANY_STEP).expect("edited, not committed");
    assert!(!merge_lineage_in_force(never.path()));

    let was = an_accepted_plane(ANY_STEP);
    assert!(merge_lineage_in_force(was.path()));
    commit_file(was.path(), "");
    std::fs::write(was.path().join("charter.toml"), ANY_STEP).expect("edited, not committed");
    assert!(!merge_lineage_in_force(was.path()));
}

/// S13: only in the person's local file, with the committed one's acceptance held or not.
#[test]
fn merge_lineage_in_the_local_file_only_is_absent() {
    let _lifted = lift_merge_lineage_gate();
    let _home = OwnConfigHome::new();
    let never = an_accepted_plane("");
    std::fs::write(never.path().join("charter.local.toml"), ANY_STEP).expect("the local file");
    assert!(!merge_lineage_in_force(never.path()));

    let was = an_accepted_plane(ANY_STEP);
    assert!(merge_lineage_in_force(was.path()));
    std::fs::write(was.path().join("charter.local.toml"), ANY_STEP).expect("the local file");
    commit_file(was.path(), "");
    assert!(!merge_lineage_in_force(was.path()));
}

/// S13: only in a branch folder's file, on a branch cut while the plane root said it too.
#[test]
fn merge_lineage_in_a_branch_folders_file_only_is_absent() {
    let _lifted = lift_merge_lineage_gate();
    let _home = OwnConfigHome::new();
    let root = an_accepted_plane(ANY_STEP);
    assert!(merge_lineage_in_force(root.path()));
    let beside = tempfile::tempdir().expect("a folder");
    let folder = beside.path().join("task");
    let at = folder.to_str().expect("utf-8");
    let cut = git_in(
        root.path(),
        &["worktree", "add", "-q", "-b", "task", at, "HEAD"],
    );
    assert!(cut.status.success(), "{cut:?}");
    commit_file(root.path(), "");
    assert_eq!(
        std::fs::read_to_string(folder.join("charter.toml")).expect("the folder's file"),
        ANY_STEP
    );
    assert!(!merge_lineage_in_force(root.path()));
    // Nor is the folder a project whose own file could be asked.
    assert!(!merge_lineage_in_force(&folder));
}

/// S13: committed, and not accepted. An Accept of what stood before accepts nothing of it.
#[test]
fn merge_lineage_committed_and_not_accepted_is_absent() {
    let _lifted = lift_merge_lineage_gate();
    let _home = OwnConfigHome::new();
    let root = an_accepted_plane("");
    let before = digest_of(root.path());
    commit_file(root.path(), ANY_STEP);
    assert!(!merge_lineage_in_force(root.path()));
    press(root.path(), &before).expect_err("the file changed since it was shown");
    assert!(!merge_lineage_in_force(root.path()));
    accept_what_stands(root.path());
    assert!(merge_lineage_in_force(root.path()));
}

/// S13: the committed text changed between what the person was shown and their Accept.
#[test]
fn merge_lineage_shown_and_then_committed_otherwise_is_absent() {
    let _lifted = lift_merge_lineage_gate();
    let _home = OwnConfigHome::new();
    let root = an_accepted_plane("");
    commit_file(root.path(), ANY_STEP);
    let shown = standing(root.path()).digest;
    commit_file(
        root.path(),
        &format!("[policy]\ntemplate = \"open\"\n{ANY_STEP}"),
    );
    press(root.path(), &shown).expect_err("the file changed since it was shown");
    assert!(!merge_lineage_in_force(root.path()));
}

/// Accepted, and in the committed file no longer: absent at once, and put back it waits again.
#[test]
fn merge_lineage_accepted_and_no_longer_committed_is_absent() {
    let _lifted = lift_merge_lineage_gate();
    let _home = OwnConfigHome::new();
    let root = an_accepted_plane(ANY_STEP);
    assert!(merge_lineage_in_force(root.path()));
    commit_file(root.path(), "");
    assert!(!merge_lineage_in_force(root.path()));
    commit_file(root.path(), ANY_STEP);
    assert!(!merge_lineage_in_force(root.path()));
    assert!(standing(root.path()).merge_lineage_waiting);
}

/// S13: anything but a table holding `reach = "any"`, in a project that had accepted one.
#[test]
fn merge_lineage_that_is_not_a_table_holding_any_is_absent() {
    let _lifted = lift_merge_lineage_gate();
    let _home = OwnConfigHome::new();
    let root = a_committed_plane("");
    for text in [
        "merge_lineage = \"any\"\n",
        "merge_lineage = true\n",
        "[[merge_lineage]]\nreach = \"any\"\n",
        "[merge_lineage]\n",
        "[merge_lineage]\nreach = \"Any\"\n",
        "[merge_lineage]\nreach = \"ANY\"\n",
        "merge_lineage = { reach = \"any\", only = 1 }\n",
        "[merge_lineage]\nreach = [\"any\"]\n",
        "[merge_lineage]\nreach = \"any\"\nonly = 1\n",
        "[policy.merge_lineage]\nreach = \"any\"\n",
    ] {
        commit_file(root.path(), ANY_STEP);
        accept_what_stands(root.path());
        assert!(merge_lineage_in_force(root.path()), "before {text}");
        commit_file(root.path(), text);
        assert!(!merge_lineage_in_force(root.path()), "{text}");
        accept_what_stands(root.path());
        assert!(!merge_lineage_in_force(root.path()), "accepted: {text}");
    }
}

/// S13: a `[policy]` that does not read, and a `HEAD` git cannot read, which is kept for no
/// longer than it lasts.
#[test]
fn merge_lineage_beside_a_policy_that_does_not_read_is_absent() {
    let _lifted = lift_merge_lineage_gate();
    let _home = OwnConfigHome::new();
    let root = a_committed_plane("");
    for text in [
        format!("{ANY_STEP}[policy]\nnot_a_family = \"off\"\n"),
        format!("policy = 3\n{ANY_STEP}"),
        format!("{ANY_STEP}not toml"),
    ] {
        commit_file(root.path(), ANY_STEP);
        accept_what_stands(root.path());
        assert!(merge_lineage_in_force(root.path()), "before {text}");
        commit_file(root.path(), &text);
        assert!(!merge_lineage_in_force(root.path()), "{text}");
    }

    commit_file(root.path(), ANY_STEP);
    accept_what_stands(root.path());
    let blob = the_files_blob(root.path());
    let away = blob.with_extension("away");
    std::fs::rename(&blob, &away).expect("the blob gone");
    assert!(!merge_lineage_in_force(root.path()));
    std::fs::rename(&away, &blob).expect("the blob back");
    assert!(merge_lineage_in_force(root.path()));
}

/// S13: a host, a runner or a hook reads it as absent, whatever it was answered.
#[test]
fn merge_lineage_read_outside_the_app_is_absent() {
    let _lifted = lift_merge_lineage_gate();
    let _home = OwnConfigHome::new();
    let root = an_accepted_plane(ANY_STEP);
    assert!(merge_lineage_in_force(root.path()));
    set_in_the_app_for_this_test(false);
    let unanswered = merge_lineage_in_force(root.path());
    answered_by_the_app(Some(resolved(ANY_STEP).with_pressed(true)));
    let (carried, answered) = (
        in_force(root.path()).merge_lineage(),
        merge_lineage_in_force(root.path()),
    );
    set_in_the_app_for_this_test(true);
    assert!(!unanswered);
    assert!(carried, "the answer names it");
    assert!(!answered);
}

/// Q-M9: an acceptance that was kept and is not here now.
#[test]
fn merge_lineage_under_a_broken_acceptance_is_absent() {
    let _lifted = lift_merge_lineage_gate();
    let _home = OwnConfigHome::new();
    let root = an_accepted_plane(ANY_STEP);
    assert!(merge_lineage_in_force(root.path()));
    std::fs::remove_file(machine_file(root.path())).expect("the record gone");
    assert!(broken(root.path()));
    assert!(!merge_lineage_in_force(root.path()));
}

/// The gate as it ships, over a committed file and a sealed acceptance that both name the key.
/// The acceptance is sealed as a build that acts on the key seals it, with nothing lifted here.
#[test]
fn as_shipped_merge_lineage_committed_and_accepted_is_not_in_force() {
    let _home = OwnConfigHome::new();
    let root = a_committed_plane(ANY_STEP);
    let mut kept = committed(root.path()).as_kept_for_test();
    kept.insert("merge_lineage".to_owned(), "any".to_owned());
    crate::sandbox::local::accept_policy(root.path(), kept).expect("sealed");
    assert!(!merge_lineage_in_force(root.path()));
    assert_eq!(held(root.path())["merge_lineage"], "any", "still held");
    // The gate alone kept it out.
    let _lifted = lift_merge_lineage_gate();
    assert!(merge_lineage_in_force(root.path()));
}

/// R-047: each call reads it again, so an Accept and a removal both reach a chat already running
/// at its next call.
#[test]
fn merge_lineage_is_read_again_on_each_call() {
    let _lifted = lift_merge_lineage_gate();
    let _home = OwnConfigHome::new();
    let call = |root: &Path| resolved_once(|| merge_lineage_in_force(root));
    let root = an_accepted_plane("");
    assert!(!call(root.path()));
    commit_file(root.path(), ANY_STEP);
    assert!(!call(root.path()));
    accept_what_stands(root.path());
    assert!(call(root.path()));
    commit_file(root.path(), "");
    assert!(!call(root.path()));
}

/// P-C2-1: within one call the key comes from the resolution the call's other policy reads made.
#[test]
fn merge_lineage_costs_a_call_that_reads_the_policy_no_resolution_of_its_own() {
    let _lifted = lift_merge_lineage_gate();
    let _home = OwnConfigHome::new();
    let root = an_accepted_plane(ANY_STEP);
    let before = RESOLUTIONS.with(std::cell::Cell::get);
    resolved_once(|| {
        assert_eq!(in_force(root.path()).mode(Family::GuardsMerge), Mode::Log);
        assert!(lineage_in_force(root.path()));
        assert!(merge_lineage_in_force(root.path()));
    });
    assert_eq!(RESOLUTIONS.with(std::cell::Cell::get) - before, 1);
}

/// R-047: the key has no start floor and no chain floor, and lifts neither of `guards.merge`'s.
#[test]
fn merge_lineage_has_no_start_or_chain_floor_and_guards_merge_keeps_its_own() {
    use crate::forge::mergestance::{ChatFloors, MergeStance, PolicyMergeStance};
    let _lifted = lift_merge_lineage_gate();
    let _home = OwnConfigHome::new();
    let strict = Resolved::strict().spelled();
    let root = an_accepted_plane("[policy]\nguards.merge = \"log\"\n");
    let free = PolicyMergeStance::of(root.path(), None);
    let chained = PolicyMergeStance::of(root.path(), Some(&strict));
    let started = PolicyMergeStance::for_chat(
        root.path(),
        ChatFloors {
            started: Some(strict.clone()),
            ..ChatFloors::fixed(None)
        },
    );
    commit_file(
        root.path(),
        &format!("[policy]\nguards.merge = \"log\"\n{ANY_STEP}"),
    );
    assert!(!merge_lineage_in_force(root.path()));
    accept_what_stands(root.path());

    set_started_for_this_test(Some(&strict));
    let reads = merge_lineage_in_force(root.path());
    set_started_for_this_test(None);
    assert!(reads);
    // A chat's own joined policy never carries the key: the reader is the one way to it.
    let joined = in_force(root.path()).for_chat(Some(&strict));
    assert!(!joined.merge_lineage());

    assert_eq!(free.mode(), Mode::Log);
    assert_eq!(chained.mode(), Mode::Enforce);
    assert_eq!(started.mode(), Mode::Enforce);
}

// ---- an update's foreign seal key: one press makes a new key and accepts (#7714) ----------------

/// A plane whose acceptance of `committed` was pressed and sealed with the key of now.
fn accepted_plane(committed: &str) -> tempfile::TempDir {
    let root = plane(committed, None);
    press(root.path(), &digest_of(root.path())).expect("accepted");
    root
}

#[test]
fn a_press_with_an_updates_foreign_key_makes_a_new_key_and_accepts_what_was_shown() {
    // #7714: after an update macOS takes for another program, the old build owns the seal's
    // key. The one press replaces it and seals this plane's acceptance of what was shown.
    let _home = OwnConfigHome::new();
    let root = plane("[policy]\ntemplate = \"open\"\n", None);
    crate::secrets::seal::set_foreign_for_this_test(true);
    let shown = standing(root.path());
    assert!(shown.key_foreign, "the window is told the key is foreign");
    assert!(broken(root.path()));
    press_with_new_key(root.path(), &shown.digest).expect("a new key, and accepted");
    assert!(!crate::secrets::seal::key_is_foreign());
    assert!(matches!(
        crate::sandbox::local::policy_accepted_record(root.path()),
        crate::sandbox::local::PolicyAccepted::Held(_)
    ));
    assert_eq!(in_force(root.path()).mode(Family::GuardsGit), Mode::Off);
    let after = standing(root.path());
    assert!(!after.key_foreign && !after.unsealed && !after.new_key);
}

#[test]
fn the_new_key_press_still_accepts_only_what_was_shown() {
    // The digest rule stays: a file that changed since it was shown accepts nothing, and no
    // key is replaced for it.
    let _home = OwnConfigHome::new();
    let root = plane("[policy]\ntemplate = \"open\"\n", None);
    crate::secrets::seal::set_foreign_for_this_test(true);
    let refused = press_with_new_key(root.path(), "not what was shown");
    assert!(refused.is_err());
    assert!(crate::secrets::seal::key_is_foreign(), "no key replaced");
    crate::secrets::seal::set_foreign_for_this_test(false);
}

#[test]
fn another_plane_sealed_with_the_old_key_reads_as_accept_again_with_why() {
    // #7714: the other planes' seals no longer verify under the new key. Each reads as needing
    // acceptance again because purlis made a new key, never as a record edited by something.
    let _home = OwnConfigHome::new();
    let here = accepted_plane("[policy]\ntemplate = \"open\"\n");
    let other = accepted_plane("[policy]\ntemplate = \"open\"\n");
    crate::secrets::seal::set_foreign_for_this_test(true);
    press_with_new_key(here.path(), &digest_of(here.path())).expect("a new key");
    let there = standing(other.path());
    assert!(
        broken(other.path()),
        "enforced as strictly as any broken record"
    );
    assert!(
        there.unsealed && there.new_key,
        "said as a new key: {there:?}"
    );
    // Accepted again, it holds, and the reason is gone.
    press(other.path(), &digest_of(other.path())).expect("accepted again");
    let there = standing(other.path());
    assert!(!there.unsealed && !there.new_key);
}

#[test]
fn a_record_edited_after_the_new_key_still_reads_broken_with_the_tamper_words() {
    // #7714: tamper detection is not weakened. A record of this plane edited after the new key
    // sealed it reads broken, and is never said to be the new key's.
    let _home = OwnConfigHome::new();
    let root = plane("[policy]\ntemplate = \"open\"\n", None);
    crate::secrets::seal::set_foreign_for_this_test(true);
    press_with_new_key(root.path(), &digest_of(root.path())).expect("a new key");
    let file = crate::sandbox::local::path(root.path());
    let text = std::fs::read_to_string(&file).expect("the record");
    let edited = text.replacen("\"asks\": \"off\"", "\"asks\": \"log\"", 1);
    assert_ne!(edited, text, "{text}");
    std::fs::write(&file, edited).expect("edited");
    let now = standing(root.path());
    assert!(broken(root.path()));
    assert!(now.unsealed && !now.new_key, "the tamper words: {now:?}");
}

#[test]
fn a_new_key_press_macos_refuses_says_the_manual_step_and_accepts_nothing() {
    // #7714: where macOS does not let purlis delete the old build's items, the press says so
    // plainly and names the manual step.
    let _home = OwnConfigHome::new();
    let root = plane("[policy]\ntemplate = \"open\"\n", None);
    crate::secrets::seal::set_foreign_for_this_test(true);
    crate::secrets::seal::set_renew_refused_for_this_test(true);
    let why = press_with_new_key(root.path(), &digest_of(root.path()))
        .expect_err("nothing accepted")
        .to_string();
    crate::secrets::seal::set_renew_refused_for_this_test(false);
    assert!(
        why.contains("macOS did not let purlis replace its old key, so nothing was accepted"),
        "{why}"
    );
    assert!(why.contains("Keychain Access"), "{why}");
    assert!(crate::secrets::seal::key_is_foreign());
    assert!(broken(root.path()));
    // The press can be made again, and this time macOS allows it.
    press_with_new_key(root.path(), &digest_of(root.path())).expect("pressed again");
    assert!(!broken(root.path()));
}

#[test]
fn the_new_key_press_checks_what_was_shown_again_after_macos_prompt_returns() {
    // #7714, ruling 5: the file can change while macOS's prompt is open. The press then accepts
    // nothing, keeps the new key, and a press on what is shown now accepts.
    let _home = OwnConfigHome::new();
    let root = plane("[policy]\ntemplate = \"open\"\n", None);
    let shown = digest_of(root.path());
    crate::secrets::seal::set_foreign_for_this_test(true);
    let file = root.path().join("charter.toml");
    crate::secrets::seal::set_during_prompt_for_this_test(Box::new(move || {
        std::fs::write(file, "[policy]\ntemplate = \"team\"\n").expect("changed meanwhile");
    }));
    let why = press_with_new_key(root.path(), &shown)
        .expect_err("nothing accepted")
        .to_string();
    assert!(why.contains("changed since it was shown"), "{why}");
    assert!(
        !crate::secrets::seal::key_is_foreign(),
        "the new key is kept"
    );
    assert!(!matches!(
        crate::sandbox::local::policy_accepted_record(root.path()),
        crate::sandbox::local::PolicyAccepted::Held(_)
    ));
    press_with_new_key(root.path(), &digest_of(root.path())).expect("accepted as shown now");
    assert_eq!(
        crate::sandbox::local::policy_accepted_record(root.path()),
        crate::sandbox::local::PolicyAccepted::Held(committed(root.path()).as_kept())
    );
}

#[test]
fn after_the_new_key_press_no_other_project_that_had_an_acceptance_reads_never() {
    // #7714, ruling 1: every other project that had an acceptance stays broken, so no accepted
    // deny drops to the shipped default; one whose record was already gone too. A project that
    // never had one is left as it was, and the press accepts its own project alone.
    use crate::sandbox::local::{PolicyAccepted, policy_accepted_record};
    let _home = OwnConfigHome::new();
    let here = plane("[policy]\ntemplate = \"open\"\n", None);
    let kept = accepted_plane("[policy]\ntemplate = \"strict\"\n");
    let gone = accepted_plane("[policy]\ntemplate = \"strict\"\n");
    let never = plane("[policy]\ntemplate = \"open\"\n", None);
    std::fs::remove_file(crate::sandbox::local::path(gone.path())).expect("record gone");
    assert_eq!(policy_accepted_record(gone.path()), PolicyAccepted::Broken);
    crate::secrets::seal::set_foreign_for_this_test(true);
    press_with_new_key(here.path(), &digest_of(here.path())).expect("a new key");
    for other in [&kept, &gone] {
        assert_eq!(policy_accepted_record(other.path()), PolicyAccepted::Broken);
        assert!(standing(other.path()).new_key);
    }
    assert_eq!(policy_accepted_record(never.path()), PolicyAccepted::Never);
    assert!(!standing(never.path()).new_key);
    assert!(matches!(
        policy_accepted_record(here.path()),
        PolicyAccepted::Held(_)
    ));
}

#[test]
fn a_new_key_press_where_the_key_is_the_apps_own_replaces_nothing() {
    // The press makes a new key only where the old one is another program's: anywhere else it
    // is Accept, and no other plane's seal is broken by it.
    let _home = OwnConfigHome::new();
    let here = plane("[policy]\ntemplate = \"open\"\n", None);
    let other = accepted_plane("[policy]\ntemplate = \"open\"\n");
    press_with_new_key(here.path(), &digest_of(here.path())).expect("accepted");
    assert!(!broken(here.path()) && !broken(other.path()));
    assert!(!standing(other.path()).new_key);
}

#[test]
fn a_list_of_replaced_planes_whose_seal_does_not_hold_gives_no_new_key_words() {
    // #7714, F3: the list is sealed with the new key. One edited, or put there by another
    // program, gives no plane the new key's words; it only ever keeps a plane broken.
    use crate::sandbox::local::{PolicyAccepted, anchor_key, policy_accepted_record};
    let _home = OwnConfigHome::new();
    let here = plane("[policy]\ntemplate = \"open\"\n", None);
    let other = accepted_plane("[policy]\ntemplate = \"strict\"\n");
    crate::secrets::seal::set_foreign_for_this_test(true);
    press_with_new_key(here.path(), &digest_of(here.path())).expect("a new key");
    assert!(standing(other.path()).new_key, "the list holds");
    crate::secrets::seal::set_replaced_for_this_test(
        &crate::secrets::seal::a_foreign_list_for_this_test(&[format!(
            "policy-accepted:{}",
            anchor_key(other.path())
        )]),
    );
    assert!(
        !standing(other.path()).new_key,
        "a list that does not hold says nothing"
    );
    assert_eq!(policy_accepted_record(other.path()), PolicyAccepted::Broken);
}

#[test]
fn a_project_accepted_again_after_the_new_key_is_taken_off_the_list() {
    // #7714, F3: the entry goes when the project is accepted again, and the item with its last
    // entry; a record that breaks after that gets the tamper words.
    use crate::sandbox::local::anchor_key;
    let _home = OwnConfigHome::new();
    let here = plane("[policy]\ntemplate = \"open\"\n", None);
    let other = accepted_plane("[policy]\ntemplate = \"open\"\n");
    crate::secrets::seal::set_foreign_for_this_test(true);
    press_with_new_key(here.path(), &digest_of(here.path())).expect("a new key");
    assert!(
        crate::secrets::seal::replaced().vouches(&["policy-accepted"], &anchor_key(other.path()))
    );
    press(other.path(), &digest_of(other.path())).expect("accepted again");
    assert_eq!(
        crate::secrets::seal::replaced(),
        crate::secrets::seal::Replaced::default(),
        "its last entry gone, the item went with it"
    );
    let file = crate::sandbox::local::path(other.path());
    let text = std::fs::read_to_string(&file).expect("the record");
    let edited = text.replacen("\"asks\": \"off\"", "\"asks\": \"log\"", 1);
    assert_ne!(edited, text, "{text}");
    std::fs::write(&file, edited).expect("edited");
    let now = standing(other.path());
    assert!(broken(other.path()));
    assert!(now.unsealed && !now.new_key, "the tamper words: {now:?}");
}

#[test]
fn a_second_new_key_adds_to_the_planes_the_first_listed() {
    // #7714, F3: a plane the first replacement listed and not accepted since has no anchor left
    // for the second to find; the list it kept carries it.
    use crate::sandbox::local::anchor_key;
    let _home = OwnConfigHome::new();
    let here = plane("[policy]\ntemplate = \"open\"\n", None);
    let first = accepted_plane("[policy]\ntemplate = \"open\"\n");
    crate::secrets::seal::set_foreign_for_this_test(true);
    press_with_new_key(here.path(), &digest_of(here.path())).expect("a first new key");
    crate::secrets::seal::set_foreign_for_this_test(true);
    let again = plane("[policy]\ntemplate = \"team\"\n", None);
    press_with_new_key(again.path(), &digest_of(again.path())).expect("a second new key");
    let listed = crate::secrets::seal::replaced();
    assert!(
        listed.vouches(&["policy-accepted"], &anchor_key(first.path())),
        "{listed:?}"
    );
    assert!(
        listed.vouches(&["policy-accepted"], &anchor_key(here.path())),
        "{listed:?}"
    );
    assert!(standing(first.path()).new_key && standing(here.path()).new_key);
}

// ---- the nevers after a new key (#7734's review, F3) -------------------------------------------

/// The pair `steward` to `devops` said never to in the plane at `root`, sealed with the key of
/// now.
fn a_never(root: &std::path::Path) {
    crate::dispatchnever::add(root, "steward", "devops").expect("a never kept");
    assert_eq!(
        crate::dispatchnever::read(root),
        crate::dispatchnever::Nevers::Read(vec![("steward".to_owned(), "devops".to_owned())])
    );
}

#[test]
fn after_a_new_key_an_untouched_nevers_file_says_the_new_key_never_restore_that_file() {
    // F3: the old key's anchor of the nevers went with it. The file is as purlis wrote it, so
    // "Restore that file" cannot be done: the words say purlis made a new key, and to review it.
    let _home = OwnConfigHome::new();
    let here = plane("[policy]\ntemplate = \"open\"\n", None);
    for other in [
        accepted_plane("[policy]\ntemplate = \"open\"\n"),
        plane("[policy]\ntemplate = \"open\"\n", None),
    ] {
        a_never(other.path());
        crate::secrets::seal::set_foreign_for_this_test(true);
        press_with_new_key(here.path(), &digest_of(here.path())).expect("a new key");
        assert_eq!(
            crate::dispatchnever::read(other.path()),
            crate::dispatchnever::Nevers::Unread
        );
        let said = crate::dispatchnever::unread_said(other.path());
        assert!(said.contains("purlis made a new seal key"), "{said}");
        assert!(!said.contains("Restore that file"), "{said}");
        assert!(standing(other.path()).nevers_new_key);
    }
}

#[test]
fn after_a_new_key_a_wiped_nevers_file_is_never_read_as_no_nevers() {
    // F3: a project whose nevers the old key anchored, and whose file is gone now. Read as no
    // nevers, the person's refusals would drop silently; it reads as unread until they accept.
    let _home = OwnConfigHome::new();
    let here = plane("[policy]\ntemplate = \"open\"\n", None);
    let other = plane("[policy]\ntemplate = \"open\"\n", None);
    a_never(other.path());
    std::fs::remove_file(crate::dispatchnever::path(other.path())).expect("wiped");
    crate::secrets::seal::set_foreign_for_this_test(true);
    press_with_new_key(here.path(), &digest_of(here.path())).expect("a new key");
    assert_eq!(
        crate::dispatchnever::read(other.path()),
        crate::dispatchnever::Nevers::Unread
    );
}

/// `list` as pairs.
fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(asking, target)| ((*asking).to_owned(), (*target).to_owned()))
        .collect()
}

/// What the window shows of the nevers of the plane at `root` after a new key.
fn shown_nevers(root: &std::path::Path) -> crate::dispatchnever::ToKeep {
    crate::dispatchnever::to_keep_after_a_new_key(root).expect("the pairs are shown")
}

#[test]
fn accept_after_a_new_key_seals_no_never_and_the_shown_press_seals_exactly_what_was_shown() {
    // H1 of #7734's round 3: Accept accepts exactly the policy the window showed, so it never
    // seals nevers as a side effect, on the pressing project or another. With the file untouched,
    // wiped or edited since the old key sealed it, the nevers stay unread after Accept; the
    // window shows the pairs the file holds now, and the press that names them seals exactly
    // those. A press naming anything else seals nothing.
    use crate::dispatchnever::{Nevers, keep_shown_after_a_new_key, read};
    let _home = OwnConfigHome::new();
    let here = plane("[policy]\ntemplate = \"open\"\n", None);
    a_never(here.path());
    let wiped = accepted_plane("[policy]\ntemplate = \"open\"\n");
    a_never(wiped.path());
    std::fs::remove_file(crate::dispatchnever::path(wiped.path())).expect("wiped");
    let edited = accepted_plane("[policy]\ntemplate = \"open\"\n");
    a_never(edited.path());
    std::fs::write(
        crate::dispatchnever::path(edited.path()),
        r#"{"never": [{"asking": "steward", "target": "ops"}, {"asking": "devops", "target": "steward"}]}"#,
    )
    .expect("edited");
    crate::secrets::seal::set_foreign_for_this_test(true);
    press_with_new_key(here.path(), &digest_of(here.path())).expect("a new key");
    for other in [&wiped, &edited] {
        press(other.path(), &digest_of(other.path())).expect("accepted again");
    }
    for (root, kept) in [
        (&here, pairs(&[("steward", "devops")])),
        (&wiped, Vec::new()),
        (&edited, pairs(&[("steward", "ops"), ("devops", "steward")])),
    ] {
        let root = root.path();
        assert_eq!(read(root), Nevers::Unread, "Accept sealed no never");
        assert!(standing(root).nevers_new_key);
        let shown = shown_nevers(root);
        assert_eq!(shown.pairs, kept);
        assert!(keep_shown_after_a_new_key(root, "not what was shown").is_err());
        assert_eq!(read(root), Nevers::Unread, "nothing kept");
        keep_shown_after_a_new_key(root, &shown.digest).expect("kept as shown");
        assert_eq!(read(root), Nevers::Read(kept));
        assert!(!standing(root).nevers_new_key);
        assert_eq!(crate::dispatchnever::to_keep_after_a_new_key(root), None);
    }
}

#[test]
fn a_nevers_file_changed_after_it_was_shown_keeps_nothing() {
    // H1 of #7734's round 3: the press is bound to the pairs shown by their digest.
    use crate::dispatchnever::{Nevers, keep_shown_after_a_new_key, read};
    let _home = OwnConfigHome::new();
    let here = plane("[policy]\ntemplate = \"open\"\n", None);
    a_never(here.path());
    crate::secrets::seal::set_foreign_for_this_test(true);
    press_with_new_key(here.path(), &digest_of(here.path())).expect("a new key");
    let shown = shown_nevers(here.path());
    std::fs::write(
        crate::dispatchnever::path(here.path()),
        r#"{"never": [{"asking": "steward", "target": "ops"}]}"#,
    )
    .expect("changed meanwhile");
    let why = keep_shown_after_a_new_key(here.path(), &shown.digest)
        .expect_err("nothing kept")
        .to_string();
    assert!(why.contains("changed since it was shown"), "{why}");
    assert_eq!(read(here.path()), Nevers::Unread);
}

#[test]
fn a_nevers_list_with_a_name_no_persona_can_have_offers_no_press_shown_or_pressed() {
    // M1 of #7734's round 4: a name that renders as another (a zero-width character, a
    // homoglyph, a trailing space) or as several pairs (a comma, " to ") is never shown as
    // pairs to keep, and a press naming its digest keeps nothing, checked under the lock.
    use crate::dispatchnever::{
        Nevers, digest_of_pairs, holds_a_name_it_cannot_show, keep_shown_after_a_new_key, read,
    };
    for (asking, target) in [
        ("ste\u{200b}ward", "devops"),
        ("st\u{0435}ward", "devops"),
        ("steward ", "devops"),
        ("steward, ops", "devops"),
        ("steward", "ops to devops"),
    ] {
        let _home = OwnConfigHome::new();
        let here = plane("[policy]\ntemplate = \"open\"\n", None);
        a_never(here.path());
        crate::secrets::seal::set_foreign_for_this_test(true);
        press_with_new_key(here.path(), &digest_of(here.path())).expect("a new key");
        std::fs::write(
            crate::dispatchnever::path(here.path()),
            serde_json::json!({"never": [{"asking": asking, "target": target}]}).to_string(),
        )
        .expect("written");
        let root = here.path();
        assert!(standing(root).nevers_new_key, "{asking:?}");
        assert_eq!(
            crate::dispatchnever::to_keep_after_a_new_key(root),
            None,
            "{asking:?} {target:?}"
        );
        assert!(holds_a_name_it_cannot_show(root), "{asking:?} {target:?}");
        assert!(standing(root).nevers_unshowable, "{asking:?} {target:?}");
        let shown = digest_of_pairs(&pairs(&[(asking, target)]));
        let why = keep_shown_after_a_new_key(root, &shown)
            .expect_err("nothing kept")
            .to_string();
        assert!(why.contains("no persona can have"), "{why}");
        assert_eq!(read(root), Nevers::Unread);
    }
}

#[test]
fn a_list_item_planted_under_a_healthy_key_offers_no_new_key_words_and_no_reseal() {
    // H2 of #7734's round 3: a list that does not hold under the key of now only keeps the
    // nevers unread. It says nothing of a new key, shows no pairs to keep, and no press, Accept
    // or the shown pairs', seals the file as it stands.
    use crate::dispatchnever::{Nevers, keep_shown_after_a_new_key, read, unread_said};
    use crate::sandbox::local::anchor_key;
    let _home = OwnConfigHome::new();
    let root = plane("[policy]\ntemplate = \"open\"\n", None);
    a_never(root.path());
    std::fs::write(crate::dispatchnever::path(root.path()), r#"{"never": []}"#).expect("tampered");
    crate::secrets::seal::set_replaced_for_this_test(
        &crate::secrets::seal::a_foreign_list_for_this_test(&[format!(
            "dispatch-nevers-live:{}",
            anchor_key(root.path())
        )]),
    );
    assert_eq!(read(root.path()), Nevers::Unread);
    let said = unread_said(root.path());
    assert!(!said.contains("new seal key"), "{said}");
    // L2 of #7734's round 4, as M1 of its round 5 corrects it: the words name the way out, the
    // one item purlis did not seal, by account.
    assert!(
        said.contains(
            "Delete only the keychain item named purlis-seal with the account seal-key-replaced \
             in Keychain Access"
        ),
        "{said}"
    );
    assert!(!said.contains("unlock"), "{said}");
    let now = standing(root.path());
    assert!(!now.nevers_new_key, "{now:?}");
    assert_eq!(
        crate::dispatchnever::to_keep_after_a_new_key(root.path()),
        None
    );
    press(root.path(), &digest_of(root.path())).expect("accepted");
    let none = crate::dispatchnever::digest_of_pairs(&[]);
    let why = keep_shown_after_a_new_key(root.path(), &none)
        .expect_err("nothing kept")
        .to_string();
    assert!(why.contains("Keychain Access"), "{why}");
    assert_eq!(
        read(root.path()),
        Nevers::Unread,
        "the tampered file is never sealed"
    );
}

#[test]
fn a_nevers_list_with_one_name_no_persona_can_have_among_valid_ones_offers_no_press() {
    // L3 of #7734's round 5: one name purlis cannot show faithfully among names it can is
    // enough to offer no pair, and a press naming the pairs keeps nothing.
    use crate::dispatchnever::{
        Nevers, digest_of_pairs, holds_a_name_it_cannot_show, keep_shown_after_a_new_key, read,
    };
    let _home = OwnConfigHome::new();
    let here = plane("[policy]\ntemplate = \"open\"\n", None);
    a_never(here.path());
    crate::secrets::seal::set_foreign_for_this_test(true);
    press_with_new_key(here.path(), &digest_of(here.path())).expect("a new key");
    let mixed = [
        ("steward", "devops"),
        ("st\u{0435}ward", "ops"),
        ("devops", "steward"),
    ];
    let never: Vec<serde_json::Value> = mixed
        .iter()
        .map(|(asking, target)| serde_json::json!({"asking": asking, "target": target}))
        .collect();
    std::fs::write(
        crate::dispatchnever::path(here.path()),
        serde_json::json!({ "never": never }).to_string(),
    )
    .expect("written");
    let root = here.path();
    assert!(standing(root).nevers_new_key);
    assert_eq!(crate::dispatchnever::to_keep_after_a_new_key(root), None);
    assert!(holds_a_name_it_cannot_show(root));
    for shown in [pairs(&mixed), pairs(&[mixed[0], mixed[2]])] {
        let why = keep_shown_after_a_new_key(root, &digest_of_pairs(&shown))
            .expect_err("nothing kept")
            .to_string();
        assert!(why.contains("no persona can have"), "{why}");
    }
    assert_eq!(read(root), Nevers::Unread);
}

#[test]
fn deleting_the_item_the_words_name_turns_no_project_into_never_accepted_or_no_nevers() {
    // M1 of #7734's round 5: after a new key, another program plants a list in the free slot.
    // The words name that item alone, never purlis's own list; once the person deletes it as
    // told, no project the new key listed reads as never accepted, and no nevers as none, a
    // file wiped since included.
    use crate::dispatchnever::{Nevers, read, unread_said};
    use crate::sandbox::local::{PolicyAccepted, anchor_key, policy_accepted_record};
    let _home = OwnConfigHome::new();
    let here = plane("[policy]\ntemplate = \"open\"\n", None);
    let other = accepted_plane("[policy]\ntemplate = \"strict\"\n");
    let nevers = plane("[policy]\ntemplate = \"open\"\n", None);
    a_never(nevers.path());
    let wiped = plane("[policy]\ntemplate = \"open\"\n", None);
    a_never(wiped.path());
    let ghost = plane("[policy]\ntemplate = \"open\"\n", None);
    crate::secrets::seal::an_update_for_this_test();
    press_with_new_key(here.path(), &digest_of(here.path())).expect("a new key");
    std::fs::remove_file(crate::dispatchnever::path(wiped.path())).expect("wiped");
    let planted = crate::secrets::seal::plant_in_the_free_slot_for_this_test(
        &crate::secrets::seal::a_foreign_list_for_this_test(&[format!(
            "dispatch-nevers-live:{}",
            anchor_key(ghost.path())
        )]),
    );
    let [first, second] = crate::secrets::seal::LIST_ACCOUNTS_FOR_TESTS;
    let own = if planted == first { second } else { first };
    let said = unread_said(ghost.path());
    assert!(
        said.contains(&format!(
            "Delete only the keychain item named purlis-seal with the account {planted} in"
        )),
        "{said}"
    );
    assert!(!said.contains(&format!("account {own} ")), "{said}");
    assert!(!said.contains(&format!("account {own}.")), "{said}");
    for root in [&nevers, &wiped] {
        let said = unread_said(root.path());
        assert!(said.contains("purlis made a new seal key"), "{said}");
    }
    crate::secrets::seal::delete_in_keychain_access_for_this_test(planted);
    assert_eq!(policy_accepted_record(other.path()), PolicyAccepted::Broken);
    assert!(standing(other.path()).new_key);
    for root in [&nevers, &wiped] {
        assert_eq!(read(root.path()), Nevers::Unread);
        assert!(standing(root.path()).nevers_new_key);
    }
    press(other.path(), &digest_of(other.path())).expect("accepted again");
    for root in [&nevers, &wiped] {
        assert_eq!(
            read(root.path()),
            Nevers::Unread,
            "still listed after a write"
        );
        assert!(standing(root.path()).nevers_new_key);
    }
}

#[test]
fn a_project_purlis_own_list_carries_unvouched_stays_unread_and_no_delete_is_asked() {
    // M1 of #7734's round 5: a plane only a list another program made named is carried onto
    // purlis's own list by a new key, marked `?`. Its nevers stay unread, the words ask for no
    // keychain item to go, and nothing is kept for it.
    use crate::dispatchnever::{Nevers, digest_of_pairs, keep_shown_after_a_new_key, read};
    use crate::sandbox::local::anchor_key;
    let _home = OwnConfigHome::new();
    let ghost = plane("[policy]\ntemplate = \"open\"\n", None);
    a_never(ghost.path());
    crate::secrets::seal::forget_kept_for_this_test();
    crate::secrets::seal::set_replaced_for_this_test(
        &crate::secrets::seal::a_foreign_list_for_this_test(&[format!(
            "dispatch-nevers-live:{}",
            anchor_key(ghost.path())
        )]),
    );
    let here = plane("[policy]\ntemplate = \"open\"\n", None);
    crate::secrets::seal::an_update_for_this_test();
    press_with_new_key(here.path(), &digest_of(here.path())).expect("a new key");
    let root = ghost.path();
    assert_eq!(read(root), Nevers::Unread);
    assert!(crate::dispatchnever::listed_for_a_new_key(root));
    assert!(!standing(root).nevers_new_key);
    assert_eq!(crate::secrets::seal::unvouched_list_items_said(), None);
    let said = crate::dispatchnever::unread_said(root);
    // #7852: no delete helps, so the words point at the press that does.
    assert!(said.contains("Seal these nevers"), "{said}");
    assert!(said.contains("cannot vouch the list is whole"), "{said}");
    assert!(!said.contains("Delete only"), "{said}");
    assert!(!said.contains("new seal key on this machine"), "{said}");
    for account in crate::secrets::seal::LIST_ACCOUNTS_FOR_TESTS {
        assert!(!said.contains(account), "{account}: {said}");
    }
    let why = keep_shown_after_a_new_key(root, &digest_of_pairs(&pairs(&[("steward", "devops")])))
        .expect_err("nothing kept")
        .to_string();
    assert!(why.contains("Seal these nevers"), "{why}");
    assert_eq!(read(root), Nevers::Unread);
}

// ---- a way out of an unvouched list (#7852) ----------------------------------------------------

/// A plane whose nevers (`steward` to `devops`) and acceptance are on purlis's own list marked
/// `?` once a new key is made, carried from a list another program made, as in M1 of #7734's
/// round 5; with the other accounts `more` named on that planted list too. Made first: it
/// forgets every keychain item a test kept before.
fn unvouched_plane(more: &[String]) -> tempfile::TempDir {
    use crate::sandbox::local::anchor_key;
    let ghost = plane("[policy]\ntemplate = \"open\"\n", None);
    a_never(ghost.path());
    crate::secrets::seal::forget_kept_for_this_test();
    let mut named = vec![
        format!("dispatch-nevers-live:{}", anchor_key(ghost.path())),
        format!("policy-accepted:{}", anchor_key(ghost.path())),
    ];
    named.extend_from_slice(more);
    crate::secrets::seal::set_replaced_for_this_test(
        &crate::secrets::seal::a_foreign_list_for_this_test(&named),
    );
    ghost
}

/// What the window shows Seal these nevers would seal in the plane at `root`.
fn shown_to_seal(root: &std::path::Path) -> crate::dispatchnever::ToKeep {
    crate::dispatchnever::to_seal_unvouched(root).expect("the pairs are shown to seal")
}

/// Grants of every kind this machine keeps for the plane at `root`, made after the new key so
/// they count (#7952's round 2, L3): a pair and "any persona" of yours, one of yours limited to a
/// workspace, this machine's yes to a pair, an "any persona" and a grant limited to a workspace
/// of the project's, and a grant of yours and an acceptance set aside.
fn grants_here(root: &std::path::Path) {
    use crate::sandbox::local::{self, DispatchIn, Limited};
    let limited = |asking: &str, target: &str| DispatchIn {
        asking: asking.to_owned(),
        target: target.to_owned(),
        any: false,
        workspace: "runners".to_owned(),
        seen: 0,
        rest: Default::default(),
    };
    local::grant_dispatch(root, "steward", "ops").expect("a pair granted");
    local::grant_dispatch_any(root, "qa").expect("any persona granted");
    local::keep_dispatch_in(root, Limited::Mine, &limited("steward", "web"))
        .expect("one of yours in a workspace");
    local::acknowledge_dispatch(root, &["steward -> docs".to_owned()])
        .expect("a pair of the project's accepted");
    local::acknowledge_dispatch_any(root, "dev").expect("an any persona accepted");
    local::keep_dispatch_in(root, Limited::Accepted, &limited("steward", "infra"))
        .expect("one of the project's in a workspace accepted");
    local::grant_dispatch(root, "steward", "gone-mine").expect("a pair to set aside");
    local::acknowledge_dispatch(
        root,
        &[
            "steward -> docs".to_owned(),
            "steward -> gone-seen".to_owned(),
        ],
    )
    .expect("an acceptance to set aside");
    local::set_aside_dispatch(root, &|name| name == "gone-mine" || name == "gone-seen")
        .expect("set aside");
    for (list, held) in grant_lists(root) {
        assert!(held, "{list} holds a grant before the press");
    }
}

/// Whether each of this machine's grant lists for the plane at `root` holds one that counts, or
/// is kept aside to give back.
fn grant_lists(root: &std::path::Path) -> [(&'static str, bool); 8] {
    use crate::sandbox::local;
    [
        ("dispatch_mine", !local::granted_dispatch(root).is_empty()),
        (
            "dispatch_any",
            !local::granted_dispatch_any(root).is_empty(),
        ),
        (
            "dispatch_mine_in",
            !local::dispatch_mine_in(root).is_empty(),
        ),
        (
            "dispatch_seen",
            !local::dispatch_seen(root).unwrap_or_default().is_empty(),
        ),
        (
            "dispatch_any_seen",
            !local::dispatch_any_seen(root).is_empty(),
        ),
        (
            "dispatch_seen_in",
            !local::dispatch_seen_in(root).is_empty(),
        ),
        (
            "dispatch_dormant",
            !local::dormant_dispatch(root).is_empty(),
        ),
        (
            "dispatch_accepted_aside",
            !local::accepted_aside_dispatch(root).is_empty(),
        ),
    ]
}

/// That no grant list of the plane at `root` holds anything.
fn no_grant_left(root: &std::path::Path) {
    for (list, held) in grant_lists(root) {
        assert!(!held, "{list} cleared");
    }
}

#[test]
fn seal_these_nevers_seals_exactly_the_shown_pairs_and_clears_the_projects_grants() {
    // #7852, the person's ruling: where purlis's own list carries the plane marked `?`, the press
    // that shows the pairs seals exactly them, takes the plane's nevers off the list, and clears
    // the project's dispatch grants, so every dispatch across personas asks again.
    use crate::dispatchnever::{Nevers, read, seal_shown_unvouched};
    let _home = OwnConfigHome::new();
    let ghost = unvouched_plane(&[]);
    let here = plane("[policy]\ntemplate = \"open\"\n", None);
    crate::secrets::seal::an_update_for_this_test();
    press_with_new_key(here.path(), &digest_of(here.path())).expect("a new key");
    let root = ghost.path();
    grants_here(root);
    let now = standing(root);
    assert!(now.nevers_unvouched && !now.nevers_new_key, "{now:?}");
    let shown = shown_to_seal(root);
    assert_eq!(now.nevers_to_seal, Some(shown.clone()));
    assert_eq!(shown.pairs, pairs(&[("steward", "devops")]));
    seal_shown_unvouched(root, &shown.digest, &|| {}).expect("sealed as shown");
    assert!(!crate::dispatchnever::listed_for_a_new_key(root));
    // Its acceptance is on the list too, and only Accept takes it off: until then the nevers
    // read as unread by the policy, as any plane's do under a broken acceptance.
    assert_eq!(read(root), Nevers::Unread);
    press(root, &digest_of(root)).expect("accepted again");
    assert_eq!(read(root), Nevers::Read(pairs(&[("steward", "devops")])));
    let after = standing(root);
    assert!(
        !after.nevers_unvouched && after.nevers_to_seal.is_none(),
        "{after:?}"
    );
    no_grant_left(root);
    assert_eq!(crate::sandbox::local::dispatch_seen(root), Some(Vec::new()));
}

/// A plane on purlis's own list marked `?`, with a new key made and every grant list seeded:
/// where each test of Seal these nevers' clear starts. Answers the plane, and the other kept for
/// the new key.
fn unvouched_with_grants() -> (tempfile::TempDir, tempfile::TempDir) {
    let ghost = unvouched_plane(&[]);
    let here = plane("[policy]\ntemplate = \"open\"\n", None);
    crate::secrets::seal::an_update_for_this_test();
    press_with_new_key(here.path(), &digest_of(here.path())).expect("a new key");
    grants_here(ghost.path());
    (ghost, here)
}

#[test]
fn seals_hidden_before_seal_these_nevers_never_count_once_put_back() {
    // #7952's round 2, M1: a program takes the seals' entries out of this machine's file, and
    // leaves the live list and the counter, so a clear that rewrote only what verified wrote no
    // seal again. The clear always writes the sealed set again: the file as it was, put back
    // whole after the press, holds no grant that counts.
    use crate::dispatchnever::seal_shown_unvouched;
    use crate::sandbox::local::DispatchKind;
    let _home = OwnConfigHome::new();
    let (ghost, _here) = unvouched_with_grants();
    let root = ghost.path();
    let file = crate::sandbox::local::path(root);
    let before = std::fs::read_to_string(&file).expect("the file");
    let mut hidden: serde_json::Value = serde_json::from_str(&before).expect("json");
    hidden["dispatch_sealed"]
        .as_object_mut()
        .expect("a sealed set")
        .remove("entries")
        .expect("its entries");
    std::fs::write(&file, hidden.to_string()).expect("hidden");
    seal_shown_unvouched(root, &shown_to_seal(root).digest, &|| {}).expect("sealed");
    assert!(crate::sandbox::local::dispatch_unsealed(root).is_empty());
    std::fs::write(&file, &before).expect("put back");
    // What is set aside is shown to give back, sealed or not: what counts is that no answer of
    // any kind put back is sealed.
    let unsealed: Vec<DispatchKind> = crate::sandbox::local::dispatch_unsealed(root)
        .into_iter()
        .map(|(kind, _)| kind)
        .collect();
    for kind in [
        DispatchKind::Mine,
        DispatchKind::Any,
        DispatchKind::MineIn,
        DispatchKind::Seen,
        DispatchKind::AnySeen,
        DispatchKind::SeenIn,
        DispatchKind::Dormant,
        DispatchKind::Aside,
    ] {
        assert!(unsealed.contains(&kind), "{kind:?} counts: {unsealed:?}");
    }
    assert!(crate::dispatchgrant::yours(root).is_empty());
    assert!(crate::dispatchgrant::any_yours(root).is_empty());
    assert_eq!(crate::sandbox::local::dispatch_seen(root), Some(Vec::new()));
}

#[test]
fn seal_these_nevers_clears_every_grant_before_the_nevers_read() {
    // #7952's round 2, L1: the grants the app holds in memory go after this machine's file's
    // grants and before the seal, so nothing reads the nevers while a grant still counts.
    use crate::dispatchnever::{Nevers, read, seal_shown_unvouched};
    let _home = OwnConfigHome::new();
    let (ghost, _here) = unvouched_with_grants();
    let root = ghost.path();
    let cleared_also = std::cell::Cell::new(false);
    let unsealed = std::fs::read_to_string(crate::dispatchnever::path(root)).expect("the list");
    seal_shown_unvouched(root, &shown_to_seal(root).digest, &|| {
        no_grant_left(root);
        assert_eq!(
            std::fs::read_to_string(crate::dispatchnever::path(root)).expect("the list"),
            unsealed,
            "the list is not sealed yet"
        );
        assert_eq!(read(root), Nevers::Unread, "not sealed yet");
        assert!(crate::dispatchnever::listed_for_a_new_key(root));
        cleared_also.set(true);
    })
    .expect("sealed");
    assert!(cleared_also.get(), "the app's grants cleared too");
    assert!(!crate::dispatchnever::listed_for_a_new_key(root));
}

#[test]
fn a_seal_refused_after_the_clear_says_the_grants_were_cleared() {
    // #7952's round 2, L2: the list is checked again under purlis's lock on it, after the clear.
    // A list changed in that moment seals nothing, and the words say the grants went.
    use crate::dispatchnever::{Nevers, read, seal_shown_unvouched};
    let _home = OwnConfigHome::new();
    let (ghost, _here) = unvouched_with_grants();
    let root = ghost.path();
    let why = seal_shown_unvouched(root, &shown_to_seal(root).digest, &|| {
        std::fs::write(
            crate::dispatchnever::path(root),
            r#"{"never": [{"asking": "steward", "target": "ops"}]}"#,
        )
        .expect("changed meanwhile");
    })
    .expect_err("nothing sealed")
    .to_string();
    assert!(
        why.contains("cleared this project's dispatch grants on this machine, but sealed nothing"),
        "{why}"
    );
    assert!(why.contains("changed since it was shown"), "{why}");
    assert_eq!(read(root), Nevers::Unread);
    assert!(crate::dispatchnever::listed_for_a_new_key(root));
    no_grant_left(root);
}

#[test]
fn seal_these_nevers_refuses_a_list_changed_since_it_was_shown_and_clears_nothing() {
    // #7852: bound to the pairs shown by their digest, as Keep these nevers is. A refusal seals
    // nothing and leaves every grant as it was.
    use crate::dispatchnever::{Nevers, read, seal_shown_unvouched};
    let _home = OwnConfigHome::new();
    let ghost = unvouched_plane(&[]);
    let here = plane("[policy]\ntemplate = \"open\"\n", None);
    crate::secrets::seal::an_update_for_this_test();
    press_with_new_key(here.path(), &digest_of(here.path())).expect("a new key");
    let root = ghost.path();
    grants_here(root);
    let shown = shown_to_seal(root);
    std::fs::write(
        crate::dispatchnever::path(root),
        r#"{"never": [{"asking": "steward", "target": "ops"}]}"#,
    )
    .expect("changed meanwhile");
    for named in [shown.digest.as_str(), "not what was shown"] {
        let why = seal_shown_unvouched(root, named, &|| {})
            .expect_err("nothing sealed")
            .to_string();
        assert!(why.contains("changed since it was shown"), "{why}");
        assert_eq!(read(root), Nevers::Unread);
        assert!(crate::dispatchnever::listed_for_a_new_key(root));
        for (list, held) in grant_lists(root) {
            assert!(held, "{list}: nothing cleared");
        }
    }
}

#[test]
fn seal_these_nevers_is_refused_where_purlis_vouches_for_the_list() {
    // #7852: the press is only the way out of a list purlis cannot vouch for. A vouched plane is
    // Keep these nevers'.
    use crate::dispatchnever::{Nevers, read, seal_shown_unvouched};
    let _home = OwnConfigHome::new();
    let here = plane("[policy]\ntemplate = \"open\"\n", None);
    let vouched = plane("[policy]\ntemplate = \"open\"\n", None);
    a_never(vouched.path());
    crate::secrets::seal::an_update_for_this_test();
    press_with_new_key(here.path(), &digest_of(here.path())).expect("a new key");
    let shown = shown_nevers(vouched.path());
    assert!(!standing(vouched.path()).nevers_unvouched);
    let why = seal_shown_unvouched(vouched.path(), &shown.digest, &|| {})
        .expect_err("Keep these nevers' plane")
        .to_string();
    assert!(why.contains("Keep these nevers"), "{why}");
    assert_eq!(read(vouched.path()), Nevers::Unread);
}

#[test]
fn while_the_key_is_foreign_seal_these_nevers_is_refused_and_the_words_point_at_a_new_key() {
    // #7852, item 4: after an update, before the new-key press, no list can be told to be
    // purlis's: the words point at a new key, never at "purlis's own list".
    use crate::dispatchnever::{digest_of_pairs, seal_shown_unvouched};
    let _home = OwnConfigHome::new();
    let ghost = unvouched_plane(&[]);
    crate::secrets::seal::set_foreign_for_this_test(true);
    assert!(!standing(ghost.path()).nevers_unvouched);
    let why = seal_shown_unvouched(
        ghost.path(),
        &digest_of_pairs(&pairs(&[("steward", "devops")])),
        &|| {},
    )
    .expect_err("a foreign key seals nothing")
    .to_string();
    assert!(why.contains("Make a new seal key first"), "{why}");
    let said = crate::dispatchnever::file_unread_said(ghost.path());
    assert!(said.contains("Make a new seal key first"), "{said}");
    assert!(!said.contains("on purlis's own list"), "{said}");
    crate::secrets::seal::set_foreign_for_this_test(false);
}

#[test]
fn seal_these_nevers_is_refused_outside_the_app_and_clears_nothing() {
    // #7852: no chat reaches the press. The command is the window's alone (`WINDOW_ONLY`), and
    // the core seals and clears nothing in a process that is not the app, a chat's or the CLI's.
    use crate::dispatchnever::{Nevers, read, seal_shown_unvouched};
    let _home = OwnConfigHome::new();
    let ghost = unvouched_plane(&[]);
    let here = plane("[policy]\ntemplate = \"open\"\n", None);
    crate::secrets::seal::an_update_for_this_test();
    press_with_new_key(here.path(), &digest_of(here.path())).expect("a new key");
    let root = ghost.path();
    grants_here(root);
    let shown = shown_to_seal(root);
    let cleared_also = std::cell::Cell::new(false);
    set_in_the_app_for_this_test(false);
    let refused = seal_shown_unvouched(root, &shown.digest, &|| cleared_also.set(true));
    set_in_the_app_for_this_test(true);
    let why = refused.expect_err("not the app").to_string();
    // Refused by the press's own gate, before anything else is asked (#7952's round 2, L3).
    assert!(why.contains("only purlis's window can seal"), "{why}");
    assert!(!cleared_also.get(), "the app's grants are not cleared");
    assert_eq!(read(root), Nevers::Unread);
    assert!(crate::dispatchnever::listed_for_a_new_key(root));
    for (list, held) in grant_lists(root) {
        assert!(held, "{list}: nothing cleared");
    }
}

#[test]
fn seal_these_nevers_turns_no_plane_never_or_fresh() {
    // #7852: the press takes only this plane's nevers off the list. Every other plane the list
    // keeps stays on it as it was, vouched for or not, so none reads as never accepted or its
    // nevers as none; this plane's own acceptance stays listed too.
    use crate::dispatchnever::{Nevers, read, seal_shown_unvouched};
    use crate::sandbox::local::{PolicyAccepted, anchor_key, policy_accepted_record};
    let _home = OwnConfigHome::new();
    // The planted list names another plane's nevers too, and only it does.
    let elsewhere = plane("[policy]\ntemplate = \"open\"\n", None);
    let ghost = unvouched_plane(&[format!(
        "dispatch-nevers-live:{}",
        anchor_key(elsewhere.path())
    )]);
    let other = accepted_plane("[policy]\ntemplate = \"strict\"\n");
    let nevers = plane("[policy]\ntemplate = \"open\"\n", None);
    a_never(nevers.path());
    let here = plane("[policy]\ntemplate = \"open\"\n", None);
    crate::secrets::seal::an_update_for_this_test();
    press_with_new_key(here.path(), &digest_of(here.path())).expect("a new key");
    let before = crate::secrets::seal::replaced();
    seal_shown_unvouched(ghost.path(), &shown_to_seal(ghost.path()).digest, &|| {})
        .expect("sealed");
    let after = crate::secrets::seal::replaced();
    let ghost_anchor = anchor_key(ghost.path());
    assert!(!after.lists(&crate::dispatchnever::ANCHOR_KINDS, &ghost_anchor));
    assert!(
        after.lists(&["policy-accepted"], &ghost_anchor),
        "{after:?}"
    );
    for (kinds, root) in [
        (&["policy-accepted"][..], other.path()),
        (&crate::dispatchnever::ANCHOR_KINDS[..], nevers.path()),
        (&crate::dispatchnever::ANCHOR_KINDS[..], elsewhere.path()),
    ] {
        let anchor = anchor_key(root);
        assert!(after.lists(kinds, &anchor), "{root:?}: {after:?}");
        assert_eq!(
            after.vouches(kinds, &anchor),
            before.vouches(kinds, &anchor),
            "{root:?}"
        );
    }
    assert_eq!(policy_accepted_record(other.path()), PolicyAccepted::Broken);
    assert_ne!(policy_accepted_record(ghost.path()), PolicyAccepted::Never);
    for root in [nevers.path(), elsewhere.path()] {
        assert_eq!(read(root), Nevers::Unread, "{root:?}");
    }
    assert!(standing(nevers.path()).nevers_new_key);
}

#[test]
fn a_keep_press_past_a_planted_list_names_the_item_in_the_way_never_press_again() {
    // #7852, item 3: with a list another program planted beside purlis's own, the keep press's
    // unlist cannot rewrite the list. It says which item is in the way, so the person can act,
    // instead of "press again" for ever.
    use crate::dispatchnever::keep_shown_after_a_new_key;
    use crate::sandbox::local::anchor_key;
    let _home = OwnConfigHome::new();
    let here = plane("[policy]\ntemplate = \"open\"\n", None);
    let nevers = plane("[policy]\ntemplate = \"open\"\n", None);
    a_never(nevers.path());
    let ghost = plane("[policy]\ntemplate = \"open\"\n", None);
    crate::secrets::seal::an_update_for_this_test();
    press_with_new_key(here.path(), &digest_of(here.path())).expect("a new key");
    let shown = shown_nevers(nevers.path());
    let planted = crate::secrets::seal::plant_in_the_free_slot_for_this_test(
        &crate::secrets::seal::a_foreign_list_for_this_test(&[format!(
            "dispatch-nevers-live:{}",
            anchor_key(ghost.path())
        )]),
    );
    for _ in 0..2 {
        let why = keep_shown_after_a_new_key(nevers.path(), &shown.digest)
            .expect_err("in the way")
            .to_string();
        assert!(
            why.contains(&format!("the account {planted} lists")),
            "{why}"
        );
        assert!(why.contains("Delete only that item"), "{why}");
        assert!(!why.contains("could not take the project off"), "{why}");
    }
    crate::secrets::seal::delete_in_keychain_access_for_this_test(planted);
    keep_shown_after_a_new_key(nevers.path(), &shown.digest).expect("kept once it is gone");
}

#[test]
fn a_new_key_press_refused_part_way_after_an_update_and_pressed_again_lists_every_project() {
    // F2 and F4 of #7734's review, on the press's whole body: every item is the old build's
    // after an update, and macOS refuses one anchor's delete after another anchor went. No
    // project reads as never accepted, or its nevers as none, and the next press lists each.
    use crate::sandbox::local::{PolicyAccepted, anchor_key, policy_accepted_record};
    let _home = OwnConfigHome::new();
    let here = plane("[policy]\ntemplate = \"open\"\n", None);
    let mut others = [
        accepted_plane("[policy]\ntemplate = \"strict\"\n"),
        accepted_plane("[policy]\ntemplate = \"strict\"\n"),
    ];
    others.sort_by_key(|one| anchor_key(one.path()));
    let nevers = plane("[policy]\ntemplate = \"open\"\n", None);
    a_never(nevers.path());
    crate::secrets::seal::an_update_for_this_test();
    crate::secrets::seal::set_delete_refused_for_this_test(&format!(
        "policy-accepted:{}",
        anchor_key(others[1].path())
    ));
    let why = press_with_new_key(here.path(), &digest_of(here.path()))
        .expect_err("refused part way")
        .to_string();
    assert!(
        why.contains("macOS did not let purlis replace its old key"),
        "{why}"
    );
    assert!(crate::secrets::seal::key_is_foreign());
    for other in &others {
        assert_ne!(policy_accepted_record(other.path()), PolicyAccepted::Never);
    }
    assert_eq!(
        crate::dispatchnever::read(nevers.path()),
        crate::dispatchnever::Nevers::Unread
    );
    crate::secrets::seal::set_renew_refused_for_this_test(false);
    press_with_new_key(here.path(), &digest_of(here.path())).expect("pressed again");
    for other in &others {
        assert_eq!(policy_accepted_record(other.path()), PolicyAccepted::Broken);
        assert!(standing(other.path()).new_key);
    }
    assert!(standing(nevers.path()).nevers_new_key);
    assert!(
        crate::dispatchnever::unread_said(nevers.path()).contains("purlis made a new seal key")
    );
}

#[test]
fn a_plane_only_a_foreign_list_names_stays_broken_without_the_new_key_words() {
    // F5 of #7734's review: a list before the press that holds under no key of the app's is
    // carried, so its plane never reads as never accepted, and is never vouched for.
    use crate::sandbox::local::{PolicyAccepted, anchor_key, policy_accepted_record};
    let _home = OwnConfigHome::new();
    let here = plane("[policy]\ntemplate = \"open\"\n", None);
    let ghost = accepted_plane("[policy]\ntemplate = \"strict\"\n");
    std::fs::remove_file(crate::sandbox::local::path(ghost.path())).expect("record gone");
    crate::secrets::seal::forget_kept_for_this_test();
    crate::secrets::seal::set_replaced_for_this_test(
        &crate::secrets::seal::a_foreign_list_for_this_test(&[format!(
            "policy-accepted:{}",
            anchor_key(ghost.path())
        )]),
    );
    crate::secrets::seal::an_update_for_this_test();
    press_with_new_key(here.path(), &digest_of(here.path())).expect("a new key");
    assert_eq!(policy_accepted_record(ghost.path()), PolicyAccepted::Broken);
    assert!(!standing(ghost.path()).new_key, "never vouched for");
}

#[test]
fn accepting_a_plane_a_list_that_does_not_hold_names_takes_it_off_that_list() {
    // F6 of #7734's review: the list is cleaned up even where its seal does not hold. Its last
    // entry gone, the item goes with it.
    use crate::sandbox::local::anchor_key;
    let _home = OwnConfigHome::new();
    let other = plane("[policy]\ntemplate = \"open\"\n", None);
    crate::secrets::seal::set_replaced_for_this_test(
        &crate::secrets::seal::a_foreign_list_for_this_test(&[format!(
            "policy-accepted:{}",
            anchor_key(other.path())
        )]),
    );
    assert!(
        crate::secrets::seal::replaced().lists(&["policy-accepted"], &anchor_key(other.path()))
    );
    press(other.path(), &digest_of(other.path())).expect("accepted");
    assert!(crate::secrets::seal::replaced().is_empty());
}

// ---- #8684: a tightening's seal the keyring did not take ------------------------------------

/// A plane of `watch` accepted with a press, then tightened to `hold` while purlis was closed.
fn tightened_after_a_press() -> tempfile::TempDir {
    let root = plane("[policy]\ntemplate = \"watch\"\n", None);
    press(root.path(), &digest_of(root.path())).expect("pressed");
    std::fs::write(
        root.path().join("charter.toml"),
        "[policy]\ntemplate = \"hold\"\n",
    )
    .expect("tightened");
    root
}

#[test]
fn a_tightening_the_keyring_did_not_take_at_launch_is_said_and_kept_once_it_answers() {
    // #8684: at a launch the keychain took the anchor away and refused the new one, so the
    // acceptance read as Broken (strict) for hours with no reason said, until the person
    // pressed again. Strict meanwhile, the keyring's words beside it, and kept again with no
    // press once the keyring answers.
    let _home = OwnConfigHome::new();
    let kept = tightened_after_a_press();
    let want = in_force(kept.path());
    let root = tightened_after_a_press();
    const LOCKED: &str = "the keychain is locked (User interaction is not allowed.)";
    crate::secrets::seal::set_keep_fails_for_this_test(Some(LOCKED));
    let _ = in_force(root.path());
    let at_launch = (in_force(root.path()), standing(root.path()));
    crate::secrets::seal::set_keep_fails_for_this_test(None);
    // The keyring answers now, but the backoff has not passed: still strict, and a chat that
    // starts meanwhile keeps nothing in place of the tightening.
    let meanwhile = (broken(root.path()), in_force(root.path()));
    crate::sandbox::local::backoff_passed_for_this_test(root.path());
    let later = (in_force(root.path()), standing(root.path()));

    assert_eq!(at_launch.0, broken_accepted(), "strict while not kept");
    assert!(at_launch.1.broken);
    assert!(
        at_launch
            .1
            .seal_not_kept
            .as_deref()
            .is_some_and(|why| why.contains(LOCKED)),
        "the keyring's words are said: {:?}",
        at_launch.1.seal_not_kept
    );
    assert!(meanwhile.0, "broken until the backoff passes");
    assert_eq!(meanwhile.1, broken_accepted());
    assert_eq!(
        later.0, want,
        "the tightening is kept, as where the keyring took it"
    );
    assert!(!later.1.broken);
    assert_eq!(later.1.seal_not_kept, None);
}

#[test]
fn a_tightening_not_kept_is_dropped_where_the_person_pressed_since() {
    // #8684: the later try keeps only what the app decided over the record it read; the
    // person's press since keeps what they pressed, and nothing is kept over it.
    let _home = OwnConfigHome::new();
    let root = tightened_after_a_press();
    crate::secrets::seal::set_keep_fails_for_this_test(Some("refused"));
    let _ = in_force(root.path());
    crate::secrets::seal::set_keep_fails_for_this_test(None);
    std::fs::write(
        root.path().join("charter.toml"),
        "[policy]\ntemplate = \"open\"\n",
    )
    .expect("loosened");
    press(root.path(), &digest_of(root.path())).expect("pressed again");
    crate::sandbox::local::backoff_passed_for_this_test(root.path());
    assert_eq!(in_force(root.path()).mode(Family::GuardsMerge), Mode::Off);
    assert_eq!(standing(root.path()).seal_not_kept, None);
}

// ---- the review of #8700: a later keep is made only over the record it was decided from -----

/// The tightening of [`tightened_after_a_press`] read once while the keyring refuses it, so a
/// later read keeps it again, its backoff passed already.
fn a_tightening_not_kept() -> tempfile::TempDir {
    let root = tightened_after_a_press();
    crate::secrets::seal::set_keep_fails_for_this_test(Some("refused"));
    let _ = in_force(root.path());
    crate::secrets::seal::set_keep_fails_for_this_test(None);
    crate::sandbox::local::backoff_passed_for_this_test(root.path());
    root
}

/// The person loosens the project to `open` and presses for it.
fn loosened_and_pressed(root: &Path) {
    std::fs::write(root.join("charter.toml"), "[policy]\ntemplate = \"open\"\n").expect("loosened");
    press(root, &digest_of(root)).expect("pressed again");
}

#[test]
fn a_press_between_the_later_keeps_check_and_its_keep_is_not_undone() {
    // The review of #8700, scenario A: the later try found the record as it had left it, the
    // person's press kept their acceptance on another thread, and the later try then sealed
    // the tightening it had decided before over the press.
    use crate::sandbox::local::{Keep, run_just_before_for_this_test};
    let _home = OwnConfigHome::new();
    let root = a_tightening_not_kept();
    let pressed = root.path().to_owned();
    run_just_before_for_this_test(Keep::Retry, move || loosened_and_pressed(&pressed));
    let _ = in_force(root.path());
    assert_eq!(
        in_force(root.path()).mode(Family::GuardsMerge),
        Mode::Off,
        "what the person pressed for stands"
    );
    assert_eq!(standing(root.path()).seal_not_kept, None);
}

#[test]
fn a_press_between_the_read_and_a_keep_the_keyring_refused_drops_the_later_try() {
    // The review of #8700, scenario B: the tightening's record was read, the person pressed,
    // and the keep then failed. Noted with the counter read after the failure, the press's,
    // the later try sealed the tightening over the press five seconds on.
    use crate::sandbox::local::{Keep, run_just_before_for_this_test};
    let _home = OwnConfigHome::new();
    let root = tightened_after_a_press();
    let pressed = root.path().to_owned();
    run_just_before_for_this_test(Keep::Tightening, move || {
        crate::secrets::seal::set_keep_fails_for_this_test(None);
        loosened_and_pressed(&pressed);
        crate::secrets::seal::set_keep_fails_for_this_test(Some("refused"));
    });
    crate::secrets::seal::set_keep_fails_for_this_test(Some("refused"));
    let _ = in_force(root.path());
    crate::secrets::seal::set_keep_fails_for_this_test(None);
    crate::sandbox::local::backoff_passed_for_this_test(root.path());
    assert_eq!(
        in_force(root.path()).mode(Family::GuardsMerge),
        Mode::Off,
        "what the person pressed for stands"
    );
    assert_eq!(standing(root.path()).seal_not_kept, None);
}

#[test]
fn a_tighter_keep_between_the_later_keeps_check_and_its_keep_is_not_loosened() {
    // The review of #8700, scenario C: where the old anchor held, another read kept a tighter
    // acceptance between the later try's check and its keep, and the later try sealed its
    // looser one over it.
    use crate::sandbox::local::{Keep, policy_accepted, run_just_before_for_this_test};
    let _home = OwnConfigHome::new();
    let strict = accepted_plane("[policy]\ntemplate = \"strict\"\n");
    let tighter = policy_accepted(strict.path()).expect("strict accepted");
    let root = a_tightening_not_kept();
    let (kept, at) = (tighter.clone(), root.path().to_owned());
    run_just_before_for_this_test(Keep::Retry, move || {
        crate::sandbox::local::accept_policy(&at, kept).expect("the tighter keep");
    });
    let _ = policy_accepted(root.path());
    assert_eq!(policy_accepted(root.path()), Some(tighter));
}

#[test]
fn a_lost_seal_key_is_said_as_one_and_never_as_a_changed_file() {
    // #9193, M2: no key item and no spare, with anchors and a list still kept.
    use crate::dispatchnever::{Nevers, read, unread_said};
    let _home = OwnConfigHome::new();
    let other = plane("[policy]\ntemplate = \"open\"\n", None);
    a_never(other.path());
    let here = plane("[policy]\ntemplate = \"open\"\n", None);
    crate::secrets::seal::an_update_for_this_test();
    press_with_new_key(here.path(), &digest_of(here.path())).expect("a new key");
    crate::secrets::seal::lose_the_key_for_this_test();
    assert!(crate::secrets::seal::key_is_foreign());
    // purlis's own list is never named for deletion.
    assert_eq!(crate::secrets::seal::unvouched_list_items_said(), None);
    for root in [other.path(), here.path()] {
        let said = unread_said(root);
        assert!(!said.contains("something other than purlis"), "{said}");
        assert!(standing(root).key_foreign);
    }
    press_with_new_key(here.path(), &digest_of(here.path())).expect("a new key");
    assert!(!broken(here.path()));
    assert_eq!(read(other.path()), Nevers::Unread);
    assert!(crate::dispatchnever::listed_for_a_new_key(other.path()));
    assert_eq!(crate::secrets::seal::unvouched_list_items_said(), None);
}

// ---- `guards.issues`: a task chat's new issue ------------------------------------------------

#[test]
fn guards_issues_is_off_under_every_template_until_a_project_names_it() {
    for template in Template::ALL {
        assert_eq!(template.mode(Family::GuardsIssues), Mode::Off);
    }
    let named = said("[policy]\nguards.issues = \"enforce\"\n");
    assert_eq!(named.mode(Family::GuardsIssues), Mode::Enforce);
    assert!(named.refused.is_empty(), "{:?}", named.refused);
}

#[test]
fn a_value_purlis_cannot_read_never_turns_guards_issues_off() {
    let misspelled = said("[policy]\nguards.issues = \"enforced\"\n");
    assert_eq!(misspelled.mode(Family::GuardsIssues), Mode::Enforce);
    // A typo elsewhere makes the policy `strict`, and the project's own key stays.
    let beside = said("[policy]\nguards.issues = \"enforce\"\nwifi = \"off\"\n");
    assert_eq!(beside.mode(Family::GuardsIssues), Mode::Enforce);
}

/// A start, a chain or an acceptance spelled before the key existed refuses nothing new.
#[test]
fn a_spelling_without_guards_issues_leaves_it_off() {
    assert_eq!(
        Resolved::parse("guards.merge=log").mode(Family::GuardsIssues),
        Mode::Off
    );
    assert_eq!(
        Resolved::parse("guards.issues=maybe").mode(Family::GuardsIssues),
        Mode::Enforce
    );
    assert_eq!(Resolved::strict().mode(Family::GuardsIssues), Mode::Off);
}

/// The route's answer, from the project's committed policy and whether the chat works for a task.
#[test]
fn a_task_chats_new_issue_is_refused_only_under_enforce_and_logged_only_under_log() {
    use crate::forge::mergestance::{ChatFloors, MergeStance, PolicyMergeStance};
    let _home = OwnConfigHome::new();
    let root = an_accepted_plane("");
    let stance = |for_a_task: bool| {
        PolicyMergeStance::for_chat(
            root.path(),
            ChatFloors {
                for_a_task: Box::new(move || for_a_task),
                ..ChatFloors::fixed(None)
            },
        )
    };
    let (task, mine) = (stance(true), stance(false));
    let refused =
        |stance: &PolicyMergeStance| stance.refuses_new_issue(CHAT, "github.com", "acme/app");
    let lines = || {
        std::fs::read_to_string(log_file(root.path(), CHAT).expect("a log"))
            .unwrap_or_default()
            .matches(RULE_ISSUE_FROM_TASK)
            .count()
    };

    assert!(!refused(&task), "off by default");
    commit_file(root.path(), "[policy]\nguards.issues = \"log\"\n");
    assert!(!refused(&task), "log refuses nothing");
    assert!(!refused(&mine));
    assert_eq!(lines(), 1, "only the task's is written down");
    commit_file(root.path(), "[policy]\nguards.issues = \"enforce\"\n");
    assert!(refused(&task), "a tightening reaches an open chat");
    assert!(!refused(&mine), "a chat the person started is not affected");
    assert_eq!(lines(), 1);
}

/// A task keeps what the chat that asked for it ran under, whatever the project says now.
#[test]
fn the_chains_guards_issues_holds_where_the_projects_is_looser() {
    use crate::forge::mergestance::{ChatFloors, MergeStance, PolicyMergeStance};
    let _home = OwnConfigHome::new();
    let root = an_accepted_plane("");
    let chain = Resolved::parse("guards.issues=enforce").spelled();
    let stance = PolicyMergeStance::for_chat(
        root.path(),
        ChatFloors {
            for_a_task: Box::new(|| true),
            // The person's press lifts the start's floor, which holds the chain too: what is
            // left to refuse by is the chain itself.
            pressed: Box::new(|| true),
            ..ChatFloors::fixed(Some(&chain))
        },
    );
    let refused = || stance.refuses_new_issue(CHAT, "github.com", "acme/app");

    assert!(refused(), "the project says nothing");
    commit_file(root.path(), "[policy]\nguards.issues = \"log\"\n");
    assert!(refused(), "log is looser than the chain's enforce");
}
