// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;

#[test]
fn a_brokered_call_reads_no_global_or_system_config_and_only_the_identity_it_is_given() {
    let dir = tempfile::tempdir().expect("a directory");
    let listed = |dir: &Path| {
        run(dir, &["config", "--list", "--show-scope"], READ)
            .expect("git runs")
            .out
    };
    let held = Isolated::identity(Some("Op Erator"), Some("op@e.invalid"));
    let seen = isolated(&held, || listed(dir.path()));
    assert!(
        seen.lines()
            .all(|line| !line.starts_with("global") && !line.starts_with("system")),
        "{seen}"
    );
    assert!(seen.contains("command\tuser.name=Op Erator"), "{seen}");
    assert!(seen.contains("command\tuser.email=op@e.invalid"), "{seen}");
    assert_eq!(isolation(), None, "the isolation outlived its call");
    assert!(
        !listed(dir.path()).contains("user.name=Op Erator"),
        "an ordinary call read the brokered identity"
    );
}

/// #1415: every call, brokered or not, uses a bare repository only where it is named.
#[test]
fn no_call_finds_a_bare_repository_it_was_not_given() {
    let dir = tempfile::tempdir().expect("a directory");
    let bare = dir.path().join("planted");
    std::fs::create_dir(&bare).expect("a folder");
    assert!(
        crate::testgit::run(&bare, &["init", "-q", "--bare", "."]).ok(),
        "a bare repository"
    );
    let asked = |held: Option<&Isolated>| {
        within(held, || {
            run(&bare, &["rev-parse", "--absolute-git-dir"], READ).expect("git runs")
        })
    };
    let plain = asked(None);
    assert!(
        !plain.ok(),
        "an ordinary call found the bare repository: {plain:?}"
    );
    let brokered = asked(Some(&Isolated::default()));
    assert!(!brokered.ok(), "a brokered call found it: {brokered:?}");
    // A test's own fixture git may, as it reads its bare remotes.
    assert!(crate::testgit::run(&bare, &["rev-parse", "--absolute-git-dir"]).ok());
}

/// #1415: a pin is held to the directory that was checked, not to whatever has its name.
#[test]
fn a_pin_holds_only_while_its_git_directory_is_the_one_checked() {
    let dir = tempfile::tempdir().expect("a directory");
    let tree = dir.path().join("clone");
    let git_dir = tree.join(".git");
    std::fs::create_dir_all(&git_dir).expect("a git directory");
    let pinned = Isolated::default().pinned(&tree, &git_dir);
    assert!(pinned.holds());

    // Renamed away, and another put in its place under the same name.
    std::fs::rename(&git_dir, tree.join("checked.git")).expect("renamed");
    std::fs::create_dir(&git_dir).expect("another");
    assert!(
        !pinned.holds(),
        "another directory passed as the one checked"
    );

    // Every call in the tree is refused before git runs, and names why.
    let refused = isolated(&pinned, || run(&tree, &["status"], READ).expect("answered"));
    assert_eq!(refused.code, Some(128), "{refused:?}");
    assert!(refused.err.contains("was replaced"), "{refused:?}");
    // Pinned to what is there now, it holds again.
    assert!(Isolated::default().pinned(&tree, &git_dir).holds());
}

#[test]
fn a_pin_to_an_identity_taken_before_is_refused_once_the_directory_changed() {
    let dir = tempfile::tempdir().expect("a directory");
    let git_dir = dir.path().join("clone/.git");
    std::fs::create_dir_all(&git_dir).expect("a git directory");
    let checked = DirId::of(&git_dir);
    // Kept elsewhere, so its inode is not the new one's.
    std::fs::rename(&git_dir, dir.path().join("kept.git")).expect("moved");
    std::fs::create_dir(&git_dir).expect("back, as another");
    let pinned = Isolated::default().pinned_as(&dir.path().join("clone"), &git_dir, checked);
    assert!(!pinned.holds());
}

#[test]
fn an_identity_that_would_break_a_line_is_left_out() {
    assert_eq!(
        Isolated::identity(Some("a\nb"), Some("")),
        Isolated::default()
    );
}

fn lookup_in<'a>(
    vars: &'a [(&'a str, &'a str)],
) -> impl Fn(&str) -> Option<std::ffi::OsString> + 'a {
    move |name| {
        vars.iter()
            .find(|(k, _)| *k == name)
            .map(|(_, v)| std::ffi::OsString::from(*v))
    }
}

#[test]
fn a_session_git_sees_the_config_the_session_relocated_and_nothing_else() {
    let vars = [
        ("XDG_CONFIG_HOME", "/x"),
        ("GIT_CONFIG_GLOBAL", "/g"),
        ("GIT_DIR", "/elsewhere/.git"),
        ("GIT_EXEC_PATH", "/evil"),
        ("GIT_CONFIG_COUNT", "1"),
        ("GIT_CONFIG_KEY_0", "alias.co"),
        ("GIT_CONFIG_VALUE_0", "checkout"),
    ];
    let got: Vec<String> = config_location_env(lookup_in(&vars))
        .into_iter()
        .map(|(k, v)| format!("{k}={}", v.to_string_lossy()))
        .collect();
    assert_eq!(
        got,
        [
            "XDG_CONFIG_HOME=/x",
            "GIT_CONFIG_GLOBAL=/g",
            "GIT_CONFIG_COUNT=1",
            "GIT_CONFIG_KEY_0=alias.co",
            "GIT_CONFIG_VALUE_0=checkout",
        ]
    );
}

#[test]
fn a_config_count_naming_a_pair_that_is_not_there_is_withheld_whole() {
    let vars = [
        ("GIT_CONFIG_COUNT", "2"),
        ("GIT_CONFIG_KEY_0", "a.b"),
        ("GIT_CONFIG_VALUE_0", "c"),
    ];
    assert!(config_location_env(lookup_in(&vars)).is_empty());
    let vars = [("GIT_CONFIG_COUNT", "65")];
    assert!(config_location_env(lookup_in(&vars)).is_empty());
    let vars = [("GIT_CONFIG_COUNT", "x")];
    assert!(config_location_env(lookup_in(&vars)).is_empty());
}

#[test]
fn a_session_git_keeps_bytes_that_are_not_utf8() {
    let dir = repo();
    let config = dir.path().join(".git").join("config");
    let mut text = std::fs::read(&config).unwrap();
    text.extend_from_slice(b"[alias]\n\tco = checkout \xff\n");
    std::fs::write(&config, text).unwrap();
    let raw = run_as_session(dir.path(), &["config", "--get", "alias.co"], READ).unwrap();
    assert_eq!(raw.code, Some(0));
    assert_eq!(raw.out, b"checkout \xff\n");
}

fn repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    crate::testgit::run(dir.path(), &["init", "-q", "-b", "main", "."]);
    dir
}

/// The marker that tells a re-executed copy of this test binary it is the child.
const CHILD: &str = "CHARTER_TEST_HOSTILE_CHILD";

#[test]
fn a_hostile_environment_does_not_reach_git_through_the_runner() {
    // `env_clear` is the load-bearing line, and asserting on `child_env` alone cannot see
    // it — a mutation that deleted `env_clear` passed every test in this module. So the
    // hostile environment is set on a CHILD PROCESS: this test re-executes the test
    // binary with it, which needs no `unsafe` (the workspace forbids it) and is sound
    // against the concurrent `getenv` that `std::env::set_var` is not.
    if std::env::var_os(CHILD).is_some() {
        // The child. Its environment is hostile in every way the parent could make it,
        // including HOME — which is where git reads a config that names programs, and is
        // the one variable the runner cannot simply drop.
        let dir = repo();
        std::fs::write(dir.path().join("f"), "x").unwrap();
        run(dir.path(), &["add", "f"], READ).unwrap();
        run(
            dir.path(),
            &[
                "-c",
                "user.email=t@e.invalid",
                "-c",
                "user.name=t",
                "commit",
                "-q",
                "-m",
                "one",
            ],
            READ,
        )
        .unwrap();

        let ran = std::env::var_os("CHARTER_TEST_HOOK_MARKER").expect("the marker path");
        let ran = std::path::PathBuf::from(ran);
        let wt = dir.path().join("wt");
        let cut = run_untimed(
            dir.path(),
            &["worktree", "add", "-b", "probe", &wt.display().to_string()],
        )
        .unwrap();

        assert!(cut.ok(), "the call still worked: {cut:?}");
        assert!(
            !ran.exists(),
            "a hook named by the hostile HOME's gitconfig ran"
        );
        // And the fsmonitor, which `status` would run on every dirt check.
        let _ = run(dir.path(), &["status", "--porcelain"], READ).unwrap();
        assert!(!ran.exists(), "the fsmonitor named by that config ran");
        return;
    }

    // The parent. It builds a hostile HOME with a gitconfig that names programs, and a
    // hostile environment, then re-executes this test inside both.
    let home = tempfile::tempdir().expect("a home");
    let hooks = home.path().join("hooks");
    std::fs::create_dir_all(&hooks).unwrap();
    let marker = home.path().join("RAN");
    let script = format!("#!/bin/sh\ntouch {}\n", marker.display());
    // Through `stand_in::program`: these are run the moment they are written, and a
    // program this process wrote through its own descriptor can lose to `ETXTBSY`
    // (charter-app#81).
    for hook in ["post-checkout", "query-watchman"] {
        stand_in::program(&hooks, hook, &script);
    }
    std::fs::write(
        home.path().join(".gitconfig"),
        format!(
            "[core]\n\thooksPath = {}\n\tfsmonitor = {}\n",
            hooks.display(),
            hooks.join("query-watchman").display()
        ),
    )
    .unwrap();

    let trace = std::env::temp_dir().join(format!(
        "charter-hostile-trace-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or_default()
    ));
    let me = std::env::current_exe().expect("the test binary");
    let out = crate::forklock::output(
        Command::new(me)
            .args([
                "--exact",
                "worktree::git::tests::a_hostile_environment_does_not_reach_git_through_the_runner",
                "--nocapture",
            ])
            .env(CHILD, "1")
            .env("CHARTER_TEST_HOOK_MARKER", &marker)
            .env("HOME", home.path())
            .env("GIT_CONFIG_COUNT", "1")
            .env("GIT_CONFIG_KEY_0", "core.hooksPath")
            .env("GIT_CONFIG_VALUE_0", &hooks)
            .env("GIT_EXEC_PATH", "/tmp/charter-test-evil-exec")
            .env("GIT_TRACE", &trace),
    )
    .expect("the test binary re-runs");

    assert!(
        out.status.success(),
        "the hostile environment reached git:\n{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        !trace.exists(),
        "GIT_TRACE reached git and it wrote {} outside the plane",
        trace.display()
    );
}

#[test]
fn every_variable_git_calls_repository_local_is_absent_from_the_child() {
    // Held to GIT's own answer rather than to a list someone maintains. This is the check
    // on the allowlist, not the mechanism: the mechanism is `env_clear`.
    let dir = repo();
    let printed = run(dir.path(), &["rev-parse", "--local-env-vars"], READ).unwrap();
    assert!(!printed.out.trim().is_empty(), "git named its variables");

    for name in printed.out.split_whitespace() {
        let seen = run(dir.path(), &["config", "--get", "nothing.here"], READ);
        assert!(seen.is_ok(), "{name}");
    }
    // The real assertion: the child's whole environment, read back through git itself.
    let env = child_env("/usr/bin");
    for name in printed.out.split_whitespace() {
        assert!(
            !env.iter().any(|(k, _)| *k == name),
            "{name} is repository-local and must not be given to the child"
        );
    }
}

/// A `git` planted where only a relative `PATH` entry reaches it, with no git in the
/// fixed directories — the one arrangement in which the fallback search decides.
///
/// **Reached through a relative path to a temporary directory, not through `.`.** `.`
/// and an empty entry are both the working directory, and a test cannot move the
/// process's working directory without moving it under every other test running beside
/// it. A relative entry is a relative entry to the search — it is resolved against the
/// same working directory — so this plants where one reaches and puts `.` and an empty
/// entry in front of it as well.
#[cfg(unix)]
#[test]
fn a_git_that_only_a_relative_path_entry_reaches_is_never_the_one_charter_runs() {
    let fixed = tempfile::tempdir().unwrap();
    let planted = tempfile::tempdir().unwrap();
    stand_in::program(planted.path(), "git", "#!/bin/sh\nexit 0\n");
    let here = std::env::current_dir().unwrap().canonicalize().unwrap();
    let up = "../".repeat(here.components().count() - 1);
    let relative = format!(
        "{up}{}",
        planted.path().display().to_string().trim_start_matches('/')
    );
    assert!(
        Path::new(&relative).join("git").is_file(),
        "the planted git is reachable through {relative}"
    );

    let fixed_dir = fixed.path().display().to_string();
    let path = format!(".::{relative}");
    let (binary, child_path) =
        git_binary_in(&[fixed_dir.as_str()], Some(std::ffi::OsStr::new(&path)));
    assert_eq!(
        binary,
        PathBuf::from("git"),
        "a relative PATH entry chose the binary charter hands credentials to"
    );
    for dir in std::env::split_paths(&child_path) {
        assert!(dir.is_absolute(), "{} in {child_path}", dir.display());
    }
}

#[test]
fn a_childs_path_splits_back_into_exactly_the_directories_it_was_built_from() {
    let dirs: Vec<String> = GIT_DIRS.iter().map(|d| (*d).to_string()).collect();
    let back: Vec<String> = std::env::split_paths(&path_value(&dirs))
        .map(|d| d.display().to_string())
        .collect();
    assert_eq!(
        back, dirs,
        "joined with this platform's separator, not a literal `:`"
    );
}

#[cfg(unix)]
#[test]
fn a_directory_with_the_separator_in_it_is_left_out_rather_than_split_in_two() {
    let dirs = vec!["/home/a:b/.local/bin".to_string(), "/usr/bin".to_string()];
    assert_eq!(
        path_value(&dirs),
        "/usr/bin",
        "joined, it would reach the child as `/home/a` and a RELATIVE `b/.local/bin`"
    );
}

#[test]
fn where_a_person_keeps_their_git_config_is_given_to_the_child() {
    // #1476: global excludes kept at a custom XDG path are read, so a file they ignore is
    // not warned of as one that would be committed.
    let var = |name: &str| match name {
        "HOME" => Some("/home/a".into()),
        "XDG_CONFIG_HOME" => Some("/home/a/conf".into()),
        "GIT_CONFIG_GLOBAL" => Some("/elsewhere".into()),
        _ => None,
    };
    let env = child_env_from("/usr/bin", &var);
    assert!(env.contains(&("XDG_CONFIG_HOME", "/home/a/conf".to_owned())));
    assert!(!env.iter().any(|(k, _)| *k == "GIT_CONFIG_GLOBAL"));
    let unset = child_env_from("/usr/bin", &|name: &str| {
        (name == "XDG_CONFIG_HOME").then(std::ffi::OsString::new)
    });
    assert!(!unset.iter().any(|(k, _)| *k == "XDG_CONFIG_HOME"));
}

#[test]
fn nothing_that_names_a_program_git_runs_is_given_to_the_child() {
    // The execution surface, which `--local-env-vars` does not cover.
    let env = child_env("/usr/bin");
    for name in [
        "GIT_EXEC_PATH",
        "GIT_TRACE",
        "GIT_TRACE2",
        "GIT_TRACE2_EVENT",
        "GIT_SSH",
        "GIT_SSH_COMMAND",
        "GIT_ASKPASS",
        "SSH_ASKPASS",
        "GIT_PROXY_COMMAND",
        "GIT_EXTERNAL_DIFF",
        "GIT_CONFIG_COUNT",
        "GIT_CONFIG",
        "GIT_DIR",
    ] {
        assert!(
            !env.iter().any(|(k, _)| *k == name),
            "{name} must not be given to the child"
        );
    }
}

#[test]
fn a_status_through_the_runner_never_takes_the_index_lock_even_without_the_flag() {
    // FD-11 (#651): `status` is the one read that writes the index — its refresh, through
    // `index.lock` — so the runner holds back git's optional locks for every `status`,
    // and a new reader that forgets `--no-optional-locks` cannot start a lock fight.
    let dir = repo();
    let index = dir.path().join(".git/index");
    for n in 0..10 {
        std::fs::write(dir.path().join(format!("{n}.txt")), "same\n").unwrap();
    }
    assert!(crate::testgit::run(dir.path(), &["add", "-A"]).ok());
    let was = std::fs::read(&index).unwrap();
    // Past a coarse clock, the same bytes again: stat data the index no longer matches.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    for n in 0..10 {
        std::fs::write(dir.path().join(format!("{n}.txt")), "same\n").unwrap();
    }

    let seen = run(
        dir.path(),
        &["-c", "core.quotePath=false", "status", "--porcelain"],
        READ,
    )
    .unwrap();

    assert!(seen.ok(), "{seen:?}");
    assert_eq!(
        std::fs::read(&index).unwrap(),
        was,
        "the index was rewritten"
    );
    // The control: git's own `status`, not through the runner and allowed its optional
    // lock, does rewrite it.
    let plain = crate::forklock::output(
        std::process::Command::new("git")
            .arg("-C")
            .arg(dir.path())
            .args(["status", "--porcelain"]),
    )
    .unwrap();
    assert!(plain.status.success(), "{plain:?}");
    assert_ne!(
        std::fs::read(&index).unwrap(),
        was,
        "the control saw no rewrite"
    );
}

/// `git config --list --show-scope -z`, from `(scope, key, value)` triples.
fn listing(entries: &[(&str, &str, &str)]) -> Vec<u8> {
    entries
        .iter()
        .map(|(scope, key, value)| format!("{scope}\0{key}\n{value}\0"))
        .collect::<String>()
        .into_bytes()
}

/// D-1805-ruling: a call that would sign, in a repository whose own config names the signer,
/// is refused before git runs, with the sentence that says where the signer belongs.
#[test]
fn a_signed_call_where_the_repository_names_its_signer_is_refused_saying_where_it_belongs() {
    let names = String::from_utf8(listing(&[
        ("global", "user.name", "op"),
        ("local", "gpg.ssh.program", "./ssh-signer"),
    ]))
    .unwrap();
    assert!(repo_names_a_signer(&names));
    assert!(would_sign(&["commit", "-S", "-m", "x"], &names));
    assert!(would_sign(&["tag", "-s", "v1", "-m", "x"], &names));
    assert!(!would_sign(&["commit", "-m", "x"], &names));
    assert!(!would_sign(&["status"], &names));

    // `commit.gpgSign` from any scope, the command line's included, and the last one wins.
    let signs = String::from_utf8(listing(&[
        ("local", "gpg.program", "./signer"),
        ("global", "commit.gpgsign", "false"),
        ("command", "commit.gpgsign", "true"),
    ]))
    .unwrap();
    assert!(would_sign(&["commit", "-m", "x"], &signs));
    assert!(!would_sign(&["commit", "--no-gpg-sign", "-m", "x"], &signs));

    // The operator's own signer, in their global config, is theirs to run.
    let theirs = String::from_utf8(listing(&[
        ("global", "gpg.ssh.program", "/usr/local/bin/op-ssh-sign"),
        ("global", "commit.gpgsign", "true"),
    ]))
    .unwrap();
    assert!(!repo_names_a_signer(&theirs));

    assert!(SIGNER_IN_REPO.contains("names a signing program"));
    assert!(SIGNER_IN_REPO.contains("global git config"));
    assert!(SIGNER_IN_REPO.contains("includeIf"));
}

#[test]
fn every_program_the_repository_names_is_held_and_its_filter_is_no_longer_required() {
    let held = held_programs(
        false,
        &listing(&[
            ("local", "filter.Mixed.Case.clean", "./clean"),
            ("local", "filter.Mixed.Case.smudge", "./smudge"),
            ("local", "filter.Mixed.Case.required", "true"),
            ("worktree", "filter.p.process", "./process"),
            ("local", "diff.t.textconv", "./textconv"),
            ("local", "diff.x.command", "./command"),
            ("local", "diff.external", "./external"),
            ("local", "merge.x.driver", "./merge %O %A %B"),
            ("local", "merge.x.name", "a name, not a program"),
            ("local", "core.quotepath", "false"),
            ("local", "gpg.program", "./signer"),
            ("local", "gpg.ssh.program", "./ssh-signer"),
            ("local", "gpg.ssh.defaultkeycommand", "./key"),
            ("local", "core.editor", "./editor"),
            ("local", "sequence.editor", "./sequence"),
            ("local", "core.alternaterefscommand", "./refs"),
            ("local", "trailer.sign.cmd", "./trailer"),
            ("local", "trailer.sign.command", "./trailer"),
            // Read by a remote verb only, which is refused where one is named.
            ("local", "remote.origin.uploadpack", "./upload-pack"),
        ]),
    );
    assert_eq!(
        held,
        Some(
            [
                "filter.Mixed.Case.clean=",
                "filter.Mixed.Case.smudge=",
                "filter.p.process=",
                "diff.t.textconv=",
                "diff.x.command=",
                "diff.external=",
                "merge.x.driver=",
                "gpg.program=",
                "gpg.ssh.program=",
                "gpg.ssh.defaultkeycommand=",
                "core.editor=",
                "sequence.editor=",
                "core.alternaterefscommand=",
                "trailer.sign.cmd=",
                "trailer.sign.command=",
                "filter.Mixed.Case.required=false",
                "filter.p.required=false",
            ]
            .map(str::to_owned)
            .to_vec()
        )
    );
}

#[test]
fn every_hook_any_scope_configures_is_turned_off_by_its_name() {
    // A hook named in config (newer git) is not looked up through `core.hooksPath`, so it
    // is turned off by its own name. A name the repository gives an event or a command is
    // enough: an event added to the operator's own hook is the repository's choice too.
    let held = held_programs(
        false,
        &listing(&[
            ("local", "hook.Mine.command", "./hook"),
            ("local", "hook.Mine.event", "post-checkout"),
            ("local", "hook.Mine.event", "pre-commit"),
            ("worktree", "hook.theirs.event", "reference-transaction"),
            (
                "global",
                "hook.theirs.command",
                "/usr/local/bin/operators-hook",
            ),
            ("local", "hook.Mine.enabled", "true"),
            ("local", "hook.jobs", "4"),
        ]),
    );
    assert_eq!(
        held,
        Some(
            ["hook.Mine.enabled=false", "hook.theirs.enabled=false"]
                .map(str::to_owned)
                .to_vec()
        )
    );
    // The operator's own hooks are turned off too, as their hooks folder is; purlis's own
    // command line names none, and is left alone.
    assert_eq!(
        held_programs(
            false,
            &listing(&[
                ("global", "hook.op.command", "./op"),
                ("global", "hook.op.event", "reference-transaction"),
                ("system", "hook.sys.event", "post-checkout"),
                ("command", "hook.cli.command", "./cli"),
            ]),
        ),
        Some(
            ["hook.op.enabled=false", "hook.sys.enabled=false"]
                .map(str::to_owned)
                .to_vec()
        )
    );
    // A name a command line cannot carry refuses the call.
    assert_eq!(
        held_programs(false, &listing(&[("local", "hook.a=b.command", "./x")])),
        None
    );
}

#[test]
fn a_verb_that_writes_a_ref_is_given_the_listing_and_one_that_only_reads_is_not() {
    // A ref written fires the reference-transaction hook, which a hook named in config
    // runs whatever `core.hooksPath` says.
    for writes in [
        &["update-ref", "refs/heads/x", "HEAD"][..],
        &["update-ref", "-d", "refs/heads/x"],
        &["branch", "x"],
        &["branch", "-f", "release", "HEAD"],
        &["branch", "-d", "--", "x"],
        &["branch", "-m", "a", "b"],
        // A format is no listing of its own: this makes `made`.
        &["branch", "--format=%(refname)", "made"],
        &["symbolic-ref", "HEAD", "refs/heads/x"],
        &["symbolic-ref", "--delete", "HEAD"],
    ] {
        assert!(reaches_a_program(writes), "{writes:?}");
    }
    for reads in [
        &["branch", "--show-current"][..],
        &["branch"],
        &["branch", "-a", "-v"],
        &["branch", "--list", "x*"],
        &["branch", "--contains", "HEAD"],
        &["branch", "--format=%(refname)", "--merged", "main"],
        &["symbolic-ref", "--quiet", "--short", "HEAD"],
        &["symbolic-ref", "HEAD"],
        &["rev-parse", "HEAD"],
    ] {
        assert!(!reaches_a_program(reads), "{reads:?}");
    }
}

#[test]
fn the_operators_own_drivers_and_purlis_s_command_line_are_left_alone() {
    let held = held_programs(
        false,
        &listing(&[
            ("global", "filter.x.clean", "./clean"),
            ("system", "diff.t.textconv", "./textconv"),
            ("unknown", "merge.x.driver", "./merge"),
            ("command", "diff.external", "./external"),
        ]),
    );
    assert_eq!(held, Some(Vec::new()));
}

#[test]
fn the_standard_lfs_filter_runs_and_any_other_lfs_program_is_held() {
    let standard = [
        ("local", "filter.lfs.clean", "git-lfs clean -- %f"),
        ("local", "filter.lfs.smudge", "git-lfs smudge -- %f"),
        ("local", "filter.lfs.process", "git-lfs filter-process"),
        ("local", "filter.lfs.required", "true"),
    ];
    assert_eq!(held_programs(false, &listing(&standard)), Some(Vec::new()));

    let mut changed = standard;
    changed[0].2 = "git-lfs clean -- %f; ./planted";
    assert_eq!(
        held_programs(false, &listing(&changed)),
        Some(
            ["filter.lfs.clean=", "filter.lfs.required=false"]
                .map(str::to_owned)
                .to_vec()
        )
    );
}

#[test]
fn lfs_is_held_whole_where_the_repository_names_a_program_lfs_would_run() {
    for (key, value) in [
        ("lfs.customtransfer.x.path", "./agent"),
        ("lfs.extension.x.clean", "./clean"),
        ("lfs.extension.x.smudge", "./smudge"),
        ("lfs.standalonetransferagent", "x"),
        ("lfs.storage", "../elsewhere"),
        ("credential.helper", "./helper"),
        ("credential.https://host.helper", "./helper"),
        ("core.sshcommand", "./ssh"),
        ("core.askpass", "./askpass"),
    ] {
        // The operator's own LFS, which the repository's key would otherwise reach.
        let held = held_programs(
            false,
            &listing(&[
                ("global", "filter.lfs.process", "git-lfs filter-process"),
                ("local", key, value),
            ]),
        );
        assert_eq!(
            held,
            Some(
                [
                    "filter.lfs.clean=",
                    "filter.lfs.smudge=",
                    "filter.lfs.process=",
                    "filter.lfs.required=false",
                ]
                .map(str::to_owned)
                .to_vec()
            ),
            "{key}"
        );
    }
    // The operator's own credential helper is theirs, and LFS may ask it.
    assert_eq!(
        held_programs(
            false,
            &listing(&[("global", "credential.helper", "osxkeychain")])
        ),
        Some(Vec::new())
    );
}

/// The credential helper values, last first, a call of git in `dir` reads.
fn helpers_read(run: &Run) -> Vec<&str> {
    let mut helpers: Vec<&str> = run
        .out
        .lines()
        .filter_map(|line| line.strip_prefix("credential.helper="))
        .collect();
    helpers.reverse();
    helpers
}

#[test]
fn the_helper_purlis_wires_keeps_the_lfs_filter_and_offline() {
    // #4380: the clean filter is what lets git read an LFS file as unchanged.
    for wired in ["!gh auth git-credential", "!glab auth git-credential"] {
        let named = listing(&[
            ("global", "filter.lfs.process", "git-lfs filter-process"),
            ("local", "credential.helper", wired),
        ]);
        assert_eq!(held_programs(false, &named), Some(Vec::new()), "{wired}");
        assert!(
            lfs_filter_offline(&String::from_utf8_lossy(&named)),
            "{wired}"
        );
    }
}

#[test]
fn only_the_exact_helper_purlis_wires_keeps_the_lfs_filter() {
    let wired = ("local", "credential.helper", "!gh auth git-credential");
    for extra in [
        // Nearly the helper.
        (
            "local",
            "credential.helper",
            "!gh auth git-credential; ./evil",
        ),
        ("local", "credential.helper", "!gh auth git-credential "),
        ("local", "credential.helper", "!/tmp/gh auth git-credential"),
        ("local", "credential.helper", "!GH auth git-credential"),
        ("local", "credential.helper", "gh"),
        // Empty is a reset, which is a repository's own say over what is asked.
        ("local", "credential.helper", ""),
        // The exact value, but for one address, as purlis never writes it.
        (
            "local",
            "credential.https://host.helper",
            "!gh auth git-credential",
        ),
        // Another scope the repository holds.
        ("worktree", "credential.helper", "./helper"),
        // A second program LFS would run, beside the helper.
        ("local", "core.sshcommand", "./ssh"),
        ("local", "core.askpass", "./askpass"),
        ("local", "lfs.customtransfer.x.path", "./agent"),
        ("local", "lfs.extension.x.clean", "./clean"),
        ("local", "lfs.standalonetransferagent", "x"),
    ] {
        // In either order: the planted one is not hidden by what git reads after it.
        for named in [listing(&[wired, extra]), listing(&[extra, wired])] {
            assert_eq!(
                held_programs(false, &named),
                Some(
                    [
                        "filter.lfs.clean=",
                        "filter.lfs.smudge=",
                        "filter.lfs.process=",
                        "filter.lfs.required=false",
                    ]
                    .map(str::to_owned)
                    .to_vec()
                ),
                "{extra:?}"
            );
            assert!(
                !lfs_filter_offline(&String::from_utf8_lossy(&named)),
                "{extra:?}"
            );
        }
    }
}

#[test]
fn a_filter_outside_a_wired_clone_is_kept_offline_too() {
    // #4400: a repository no policy wired has the person's filter and the person's helpers, and a
    // chat can commit the `.lfsconfig` that says where the filter goes.
    for named in [
        listing(&[("global", "credential.helper", "osxkeychain")]),
        listing(&[("global", "credential.helper", "!gh auth git-credential")]),
        listing(&[("local", "commit.gpgsign", "false")]),
        listing(&[]),
    ] {
        assert!(lfs_filter_offline(&String::from_utf8_lossy(&named)));
    }
}

#[test]
fn a_wired_clones_filter_is_left_no_helper_off_the_network() {
    // `git var -l` says what git, and so each git-lfs and git credential it starts, reads.
    let repo = repo();
    let config = |args: &[&str]| crate::testgit::run(repo.path(), args);
    assert!(config(&["config", "credential.helper", "!gh auth git-credential"]).ok());

    let off = run(repo.path(), &["var", "-l"], READ).expect("git runs");
    assert_eq!(helpers_read(&off).first(), Some(&""), "{}", off.out);

    // On the network, the helper the rule names is the one left, and git itself needs it.
    let on = run_network(repo.path(), Some("!the-rules"), &["var", "-l"]).expect("git runs");
    assert_eq!(helpers_read(&on).first(), Some(&"!the-rules"), "{}", on.out);
}

/// The lock such a git holds keeps chats without the sandbox from starting (#10267).
#[test]
fn a_git_with_a_token_on_loan_leaves_no_clean_up_behind_and_ends_a_dead_transfer_itself() {
    let repo = repo();
    let lock = std::fs::File::create(repo.path().join("reading.lock")).unwrap();
    let called_off = AtomicBool::new(false);
    let loan = OnLoan {
        called_off: &called_off,
        lock: &lock,
    };

    let run = run_network_stalling(
        repo.path(),
        None,
        &["var", "-l"],
        READ,
        None,
        (None, Some(loan)),
    )
    .expect("git runs");

    for setting in [
        "gc.auto=0",
        "maintenance.auto=false",
        "http.lowspeedlimit=1",
        "http.lowspeedtime=",
    ] {
        assert!(run.out.contains(setting), "{setting}: {}", run.out);
    }
}

#[test]
fn a_link_in_the_lfs_store_holds_the_filter_outside_a_wired_clone_too() {
    // #4400: the filter would write a chat's bytes where the link says, outside its sandbox.
    let elsewhere = tempfile::tempdir().unwrap();
    let held = |dir: &Path| {
        let said = run(dir, &["var", "-l"], READ).expect("git runs");
        said.out.contains("filter.lfs.process=\n")
    };
    let plain = repo();
    assert!(!held(plain.path()));
    let linked = repo();
    std::os::unix::fs::symlink(elsewhere.path(), linked.path().join(".git/lfs")).unwrap();
    assert!(held(linked.path()));
}

#[test]
fn a_link_in_the_lfs_store_holds_the_filter_of_a_wired_clone() {
    let elsewhere = tempfile::tempdir().unwrap();
    let held = |dir: &Path| {
        let said = run(dir, &["var", "-l"], READ).expect("git runs");
        said.out.contains("filter.lfs.process=\n")
    };
    let wired = || {
        let repo = repo();
        assert!(
            crate::testgit::run(
                repo.path(),
                &["config", "credential.helper", "!gh auth git-credential"],
            )
            .ok()
        );
        repo
    };

    // No store yet, and a store of real folders: the filter stays.
    let plain = wired();
    assert!(!held(plain.path()));
    let lfs = plain.path().join(".git/lfs");
    std::fs::create_dir_all(lfs.join("objects/ab/cd")).unwrap();
    std::fs::write(lfs.join("objects/ab/cd/an-object"), "bytes").unwrap();
    assert!(!held(plain.path()));

    // A link at each level the filter writes in.
    for at in [
        ".git/lfs",
        ".git/lfs/objects",
        ".git/lfs/tmp",
        ".git/lfs/objects/ab/cd",
    ] {
        let repo = wired();
        let link = repo.path().join(at);
        std::fs::create_dir_all(link.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(elsewhere.path(), &link).unwrap();
        assert!(held(repo.path()), "{at}");
    }
}

#[test]
fn the_lfs_store_checked_is_the_one_git_finds_from_a_subfolder() {
    let held = |dir: &Path| {
        let said = run(dir, &["var", "-l"], READ).expect("git runs");
        said.out.contains("filter.lfs.process=\n")
    };
    let wired = || {
        let repo = repo();
        let config = ["config", "credential.helper", "!gh auth git-credential"];
        assert!(crate::testgit::run(repo.path(), &config).ok());
        repo
    };
    let elsewhere = tempfile::tempdir().unwrap();

    // An empty `.git` in a subfolder, which git climbs past to a store with a link.
    let outer = wired();
    let sub = outer.path().join("sub");
    std::fs::create_dir_all(sub.join(".git")).unwrap();
    assert!(held(&sub));
    // And one holding a HEAD file, which git climbs past just the same (#4402).
    let outer = wired();
    std::os::unix::fs::symlink(elsewhere.path(), outer.path().join(".git/lfs")).unwrap();
    let sub = outer.path().join("sub");
    std::fs::create_dir_all(sub.join(".git")).unwrap();
    std::fs::write(sub.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
    assert!(held(&sub));
    let other = wired();
    let sub = other.path().join("sub");
    std::fs::create_dir(&sub).unwrap();
    assert!(!held(&sub), "a plain subfolder keeps the filter");

    // A subfolder that is a link into a second repository, whose store has a link.
    let (near, far) = (wired(), wired());
    std::os::unix::fs::symlink(elsewhere.path(), far.path().join(".git/lfs")).unwrap();
    let through = near.path().join("through");
    std::os::unix::fs::symlink(far.path(), &through).unwrap();
    assert!(held(&through));
}

#[test]
fn an_lfs_store_moved_by_any_config_holds_the_filter_of_a_wired_clone() {
    let named = |scope| {
        let named = listing(&[
            (scope, "lfs.storage", "elsewhere"),
            ("local", "credential.helper", "!gh auth git-credential"),
        ]);
        String::from_utf8_lossy(&named).into_owned()
    };
    let repo = repo();
    assert!(!lfs_store_is_its_own(
        repo.path(),
        &[],
        None,
        &named("global")
    ));
    assert!(lfs_store_is_its_own(repo.path(), &[], None, ""));
}

#[test]
fn a_repository_with_no_wired_helper_is_left_none_of_the_persons_helpers_off_the_network() {
    // #4400. `git var -l` says what git, and so each git-lfs and git credential it starts, reads.
    let repo = repo();
    let off = run(repo.path(), &["var", "-l"], READ).expect("git runs");
    assert_eq!(helpers_read(&off).first(), Some(&""), "{}", off.out);
    let on = run_network(repo.path(), Some("!the-rules"), &["var", "-l"]).expect("git runs");
    assert_eq!(helpers_read(&on).first(), Some(&"!the-rules"), "{}", on.out);
}

/// #4402: what a subfolder's `.git` holds, and whether git itself takes it: the check of the LFS
/// store takes one only where git does, and where it does they name the same folder.
#[test]
fn a_git_folder_counts_for_the_lfs_store_only_where_git_itself_takes_it() {
    let branch = "ref: refs/heads/main\n";
    let detached = format!("{}\n", "a".repeat(40));
    // Unicode's white space is not git's, and git reads no further than 255 bytes.
    let past_the_read = format!("ref:{}refs/heads/main\n", " ".repeat(247));
    let cases: [(&str, Option<&str>, &[&str], bool); 13] = [
        ("empty", None, &[], false),
        ("a HEAD alone", Some(branch), &[], false),
        ("no refs", Some(branch), &["objects"], false),
        ("no objects", Some(branch), &["refs"], false),
        ("no HEAD", None, &["objects", "refs"], false),
        (
            "a HEAD of no ref",
            Some("ref: nowhere\n"),
            &["objects", "refs"],
            false,
        ),
        (
            "a HEAD of garbage",
            Some("garbage\n"),
            &["objects", "refs"],
            false,
        ),
        (
            "a vertical tab",
            Some("ref:\u{b}refs/heads/main\n"),
            &["objects", "refs"],
            false,
        ),
        (
            "a form feed",
            Some("ref:\u{c}refs/heads/main\n"),
            &["objects", "refs"],
            false,
        ),
        (
            "a no-break space",
            Some("ref:\u{a0}refs/heads/main\n"),
            &["objects", "refs"],
            false,
        ),
        (
            "past git's read",
            Some(past_the_read.as_str()),
            &["objects", "refs"],
            false,
        ),
        ("on a branch", Some(branch), &["objects", "refs"], true),
        (
            "detached",
            Some(detached.as_str()),
            &["objects", "refs"],
            true,
        ),
    ];
    for (what, head, folders, git_takes) in cases {
        let repo = repo();
        let top = std::fs::canonicalize(repo.path()).unwrap();
        let sub = top.join("sub");
        let dot_git = sub.join(".git");
        std::fs::create_dir_all(&dot_git).unwrap();
        if let Some(head) = head {
            std::fs::write(dot_git.join("HEAD"), head).unwrap();
        }
        for folder in folders {
            std::fs::create_dir(dot_git.join(folder)).unwrap();
        }

        let asked = run(&sub, &["rev-parse", "--absolute-git-dir"], READ).expect("git runs");
        let git_says = PathBuf::from(asked.line());
        let checked = common_git_dir(&sub, None);

        if git_takes {
            assert_eq!(git_says, dot_git, "{what}");
            assert_eq!(checked, Some(dot_git), "{what}");
        } else {
            assert_eq!(git_says, top.join(".git"), "{what}");
            assert_eq!(checked, None, "{what}");
        }
    }
}

#[test]
fn a_git_folder_whose_shape_git_could_read_another_way_counts_for_nothing() {
    // Each of these git may take, by a road this check does not walk: held, not guessed at.
    let whole = |at: &Path| {
        std::fs::create_dir_all(at.join("objects")).unwrap();
        std::fs::create_dir_all(at.join("refs")).unwrap();
    };
    let repo = repo();
    let top = std::fs::canonicalize(repo.path()).unwrap();

    // Its objects and refs are another folder's, which is where its store would be too.
    let shared = top.join("shared/.git");
    whole(&shared);
    std::fs::write(shared.join("HEAD"), "ref: refs/heads/main\n").unwrap();
    std::fs::write(shared.join("commondir"), "../elsewhere\n").unwrap();
    assert_eq!(common_git_dir(&top.join("shared"), None), None);

    // A HEAD that is a link.
    let linked = top.join("linked/.git");
    whole(&linked);
    std::os::unix::fs::symlink("refs/heads/main", linked.join("HEAD")).unwrap();
    assert_eq!(common_git_dir(&top.join("linked"), None), None);

    // A HEAD no read may hang on, a pipe.
    let piped = top.join("piped/.git");
    whole(&piped);
    let made = crate::forklock::status(Command::new("mkfifo").arg(piped.join("HEAD"))).unwrap();
    assert!(made.success());
    assert_eq!(common_git_dir(&top.join("piped"), None), None);

    // Objects that are a file, or a link to a folder.
    let filed = top.join("filed/.git");
    std::fs::create_dir_all(filed.join("refs")).unwrap();
    std::fs::write(filed.join("objects"), "").unwrap();
    std::fs::write(filed.join("HEAD"), "ref: refs/heads/main\n").unwrap();
    assert_eq!(common_git_dir(&top.join("filed"), None), None);
}

/// A repository whose `a.dat` falls to the filter `probe`, and that filter's config in a file
/// aside, whose program marks that it ran: `(the folder holding it, the repository, the file, the
/// mark)`.
fn a_filter_aside() -> (tempfile::TempDir, PathBuf, PathBuf, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let top = std::fs::canonicalize(dir.path()).unwrap();
    let repo = top.join("repo");
    std::fs::create_dir(&repo).unwrap();
    let ran = |args: &[&str]| {
        let done = crate::testgit::run(&repo, args);
        assert!(done.ok(), "{args:?}: {done:?}");
    };
    ran(&["init", "-q", "-b", "main", "."]);
    std::fs::write(repo.join(".gitattributes"), "*.dat filter=probe\n").unwrap();
    std::fs::write(repo.join("a.dat"), "text\n").unwrap();
    ran(&["add", "-A"]);
    ran(&[
        "-c",
        "user.name=T",
        "-c",
        "user.email=t@example.invalid",
        "commit",
        "-q",
        "-m",
        "one",
    ]);
    let mark = top.join("the-filter-ran");
    let program = stand_in::program(
        &top,
        "the-filter",
        &format!("#!/bin/sh\ntouch '{}'\ncat\n", mark.display()),
    );
    let aside = top.join("aside");
    std::fs::write(
        &aside,
        format!(
            "[filter \"probe\"]\n\tsmudge = {}\n\tclean = cat\n",
            program.display()
        ),
    )
    .unwrap();
    (dir, repo, aside, mark)
}

/// `git worktree add -b <branch> <folder>` as the person's own git runs it, reading neither of
/// this machine's own config files.
fn plain_worktree_add(repo: &Path, branch: &str, folder: &Path) {
    let out = crate::forklock::output(
        Command::new("git")
            .args(["worktree", "add", "-q", "-b", branch])
            .arg(folder)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .current_dir(repo),
    )
    .unwrap();
    assert!(out.status.success(), "{out:?}");
}

#[test]
fn a_head_that_names_no_commit_is_not_pushed_and_its_remote_branch_stays() {
    // #4515: zeros in a ref are git's word for nothing, and `HEAD:` over them deleted the branch.
    let dir = tempfile::tempdir().unwrap();
    let top = std::fs::canonicalize(dir.path()).unwrap();
    let bare = top.join("forge.git");
    let repo = top.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    let ran = |at: &Path, args: &[&str]| {
        let done = crate::testgit::run(at, args);
        assert!(done.ok(), "{args:?}: {done:?}");
        done.out
    };
    ran(
        &top,
        &["init", "-q", "--bare", "-b", "main", bare.to_str().unwrap()],
    );
    ran(&repo, &["init", "-q", "-b", "main", "."]);
    ran(
        &repo,
        &[
            "-c",
            "user.name=T",
            "-c",
            "user.email=t@example.invalid",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "one",
        ],
    );
    let url = format!("file://{}", bare.display());
    let pushed = push_commit(&repo, None, &[], &url, "HEAD", "refs/heads/main").unwrap();
    assert!(pushed.ok(), "{pushed:?}");
    let there = ran(&bare, &["rev-parse", "refs/heads/main"]);
    let id = ran(&repo, &["rev-parse", "HEAD"]);
    let refspec = format!("{}^{{commit}}:refs/heads/main", id.trim());
    assert!(
        tally::asked(&repo)
            .iter()
            .any(|argv| argv.contains(&refspec)),
        "not pushed by its id"
    );

    // A ref named after the commit, which a bare id would have been read as.
    let planted = repo.join(".git/refs/heads").join(id.trim());
    std::fs::write(&planted, format!("{}\n", "0".repeat(40))).unwrap();
    let pushed = push_commit(&repo, None, &[], &url, "HEAD", "refs/heads/main").unwrap();
    assert!(pushed.ok(), "{pushed:?}");
    assert_eq!(ran(&bare, &["rev-parse", "refs/heads/main"]), there);
    std::fs::remove_file(&planted).unwrap();

    for spoiled in ["0".repeat(40), "garbage".to_owned()] {
        std::fs::write(repo.join(".git/refs/heads/main"), format!("{spoiled}\n")).unwrap();

        let pushed = push_commit(&repo, None, &[], &url, "HEAD", "refs/heads/main").unwrap();

        assert!(!pushed.ok(), "{spoiled}: {pushed:?}");
        assert_eq!(ran(&bare, &["rev-parse", "refs/heads/main"]), there);
    }
}

#[test]
fn a_worktree_add_is_refused_where_its_checkout_reads_a_config_the_listing_did_not() {
    // #4401: listed in the clone these conditions do not hold, and nothing they include is listed.
    // Held in the new branch folder, they do, and its checkout reads what they include.
    for condition in ["onbranch:lane", "gitdir:**/worktrees/lane"] {
        let (_dir, repo, aside, mark) = a_filter_aside();
        let key = format!("includeIf.{condition}.path");
        assert!(crate::testgit::run(&repo, &["config", &key, aside.to_str().unwrap()]).ok());
        let folder = repo.with_file_name("lane");
        let folder_text = folder.to_str().unwrap();

        let cut = run_untimed(&repo, &["worktree", "add", "-q", "-b", "lane", folder_text])
            .expect("git runs");

        assert!(!cut.ok(), "{condition}: {cut:?}");
        assert!(cut.err.contains(ANOTHER_CONFIG), "{condition}: {cut:?}");
        assert!(!mark.exists(), "{condition}: the filter ran");
        assert!(!folder.exists(), "{condition}: git was run");

        // Control: the person's own git does run what the include names.
        plain_worktree_add(&repo, "lane", &folder);
        assert!(mark.exists(), "{condition}: the plant was never live");
    }
}

#[test]
fn a_worktree_add_is_refused_where_a_worktree_config_includes_a_file() {
    // The new branch folder is given a copy of this config, and a path in a copy is read from
    // where the copy is.
    let (_dir, repo, aside, mark) = a_filter_aside();
    let config = |args: &[&str]| assert!(crate::testgit::run(&repo, args).ok(), "{args:?}");
    config(&["config", "extensions.worktreeConfig", "true"]);
    config(&[
        "config",
        "--worktree",
        "include.path",
        aside.to_str().unwrap(),
    ]);
    let folder = repo.with_file_name("lane");
    let folder_text = folder.to_str().unwrap();

    let cut = run_untimed(&repo, &["worktree", "add", "-q", "-b", "lane", folder_text])
        .expect("git runs");

    assert!(!cut.ok(), "{cut:?}");
    assert!(!mark.exists());
}

#[test]
fn only_a_worktree_add_and_only_the_repositorys_own_includes_count_as_another_config() {
    let add = ["worktree", "add", "-q", "-b", "lane", "/a/folder"];
    let says = |entry: (&str, &str, &str)| {
        let named = listing(&[entry]);
        String::from_utf8_lossy(&named).into_owned()
    };
    let conditional = "includeif.onbranch:lane.path";
    for (scope, key, reads_another) in [
        ("local", conditional, true),
        ("worktree", conditional, true),
        ("worktree", "include.path", true),
        ("local", "IncludeIf.gitdir:x.path", true),
        // The same file wherever git runs.
        ("local", "include.path", false),
        // The person's own: what it includes is theirs, held or not.
        ("global", conditional, false),
        ("system", conditional, false),
        ("command", conditional, false),
        ("local", "core.bare", false),
    ] {
        let said = says((scope, key, "/a/file"));
        assert_eq!(
            checkout_reads_another_config(&add, &said),
            reads_another,
            "{scope} {key}"
        );
        assert!(!checkout_reads_another_config(&["status"], &said));
        assert!(!checkout_reads_another_config(&["worktree", "list"], &said));
    }
}

#[test]
fn a_worktree_add_holds_what_a_config_its_checkout_reads_the_same_way_names() {
    // A plain include is read from the same file wherever git runs, and a new branch folder is
    // given a copy of the clone's worktree config: the listing read what the checkout reads, so
    // the runner decides, and the add goes on.
    let plain_include = |repo: &Path, aside: &Path| {
        let config = ["config", "include.path", aside.to_str().unwrap()];
        assert!(crate::testgit::run(repo, &config).ok());
    };
    let worktree_config = |repo: &Path, aside: &Path| {
        let text = std::fs::read_to_string(aside).unwrap();
        let program = text
            .lines()
            .find_map(|line| line.trim().strip_prefix("smudge = "))
            .unwrap();
        for config in [
            &["config", "extensions.worktreeConfig", "true"][..],
            &["config", "--worktree", "filter.probe.smudge", program],
            &["config", "--worktree", "filter.probe.clean", "cat"],
        ] {
            assert!(crate::testgit::run(repo, config).ok(), "{config:?}");
        }
    };
    type Plant<'a> = &'a dyn Fn(&Path, &Path);
    let ways: [(&str, Plant); 2] = [
        ("a plain include", &plain_include),
        ("a worktree config", &worktree_config),
    ];
    for (way, plant) in ways {
        let (_dir, repo, aside, mark) = a_filter_aside();
        plant(&repo, &aside);
        let folder = repo.with_file_name("lane");
        let folder_text = folder.to_str().unwrap();

        let cut = run_untimed(&repo, &["worktree", "add", "-q", "-b", "lane", folder_text])
            .expect("git runs");

        assert!(cut.ok(), "{way}: {cut:?}");
        assert_eq!(
            std::fs::read_to_string(folder.join("a.dat")).unwrap(),
            "text\n",
            "{way}"
        );
        assert!(!mark.exists(), "{way}: the filter ran");

        // Control: the person's own git, in a folder of its own, does run it.
        plain_worktree_add(&repo, "control", &repo.with_file_name("control"));
        assert!(mark.exists(), "{way}: the plant was never live");
    }
}

#[test]
fn a_recent_objects_hook_the_repository_names_is_never_reached() {
    // #1853: `gc.recentObjectsHook` is a list of commands, so an empty `-c` adds one rather
    // than clearing them. What reaches it is held instead: the automatic gc and maintenance
    // a commit or a fetch starts are turned off, and a verb that collects garbage itself is
    // refused.
    let named = listing(&[("local", "gc.recentobjectshook", "./hook")]);
    assert_eq!(
        held_programs(false, &named),
        Some(vec![
            "gc.auto=0".to_owned(),
            "maintenance.auto=false".to_owned()
        ])
    );
    let said = String::from_utf8(named.clone()).unwrap();
    for collects in [
        &["gc"][..],
        &["gc", "--auto"],
        &["repack", "-a", "-d"],
        &["prune"],
        &["maintenance", "run"],
        &["pack-objects", "--cruft", "x"],
    ] {
        assert!(
            collects_garbage_with_a_hook(collects, &said),
            "{collects:?}"
        );
    }
    for reads in [&["commit", "-m", "x"][..], &["status"], &[]] {
        assert!(!collects_garbage_with_a_hook(reads, &said), "{reads:?}");
    }
    // The operator's own is theirs.
    let theirs = listing(&[("global", "gc.recentobjectshook", "./hook")]);
    assert_eq!(held_programs(false, &theirs), Some(Vec::new()));
    let theirs = String::from_utf8(theirs).unwrap();
    assert!(!collects_garbage_with_a_hook(&["gc"], &theirs));
}

#[test]
fn a_remote_verb_is_refused_where_the_repository_names_what_a_remote_starts() {
    // `vcs` picks the remote helper git starts for the remote (#1853).
    for key in [
        "remote.origin.uploadpack",
        "remote.up.receivepack",
        "remote.origin.vcs",
    ] {
        let named = listing(&[("local", key, "./program")]);
        assert_eq!(held_programs(true, &named), None, "{key}");
        assert_eq!(held_programs(false, &named), Some(Vec::new()), "{key}");
        // The operator's own is theirs.
        let theirs = listing(&[("global", key, "./program")]);
        assert_eq!(held_programs(true, &theirs), Some(Vec::new()));
    }
}

#[test]
fn a_remote_is_reached_by_the_verbs_that_ask_one_and_not_by_reading_its_config() {
    for asks in [
        &["fetch", "origin"][..],
        &["pull"],
        &["push", "origin", "main"],
        &["ls-remote", "origin"],
        &["remote", "update"],
        &["remote", "-v", "show", "origin"],
        &["remote", "set-head", "origin", "-a"],
    ] {
        assert!(reaches_a_remote(asks), "{asks:?}");
    }
    for reads in [
        &["remote", "get-url", "origin"][..],
        &["remote", "add", "origin", "https://example.invalid/x.git"],
        &["remote"],
        &["status"],
        &[],
    ] {
        assert!(!reaches_a_remote(reads), "{reads:?}");
    }
}

#[test]
fn a_driver_named_so_that_a_command_line_cannot_carry_it_refuses_the_call() {
    assert_eq!(
        held_programs(false, &listing(&[("local", "filter.a=b.clean", "./clean")])),
        None
    );
}

#[test]
fn a_patch_verb_runs_no_external_diff_and_a_repository_driver_is_never_started() {
    // Through the runner, in a repository whose own config names a program for each
    // driver the committed attributes turn on. Its git directory is kept beside it.
    let case = tempfile::tempdir().unwrap();
    let store = case.path().join("store");
    let work = case.path().join("work");
    std::fs::create_dir(&work).unwrap();
    let store_arg = format!("--separate-git-dir={}", store.display());
    assert!(crate::testgit::run(&work, &["init", "-q", "-b", "main", &store_arg, "."]).ok());
    let dir = &work;
    let ran = case.path().join("ran");
    let program = case.path().join("planted.sh");
    std::fs::write(
        &program,
        format!(
            "#!/bin/sh\ncat >/dev/null\necho \"$0\" >> '{}'\n",
            ran.display()
        ),
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(dir.join(".gitattributes"), "f.txt filter=x diff=x\n").unwrap();
    std::fs::write(dir.join("f.txt"), "one\n").unwrap();
    assert!(crate::testgit::run(dir, &["add", "."]).ok());
    // With an identity: a runner's machine may have none.
    let committed = crate::testgit::run(
        dir,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@e.invalid",
            "commit",
            "-q",
            "-m",
            "one",
        ],
    );
    assert!(committed.ok(), "{committed:?}");
    std::fs::write(dir.join("f.txt"), "two\n").unwrap();
    let shown = program.display().to_string();
    for key in [
        "filter.x.clean",
        "filter.x.smudge",
        "diff.x.textconv",
        "diff.x.command",
        "diff.external",
    ] {
        assert!(crate::testgit::run(dir, &["config", key, &shown]).ok());
    }
    assert!(crate::testgit::run(dir, &["config", "filter.x.required", "true"]).ok());

    let diff = run(dir, &["diff"], READ).unwrap();
    assert!(diff.ok(), "{diff:?}");
    assert!(diff.out.contains("+two"), "not git's own diff: {diff:?}");
    let status = run(dir, &["status", "--porcelain"], READ).unwrap();
    assert!(status.ok(), "{status:?}");
    assert!(!ran.exists(), "a driver the repository named was started");
}

#[test]
fn the_verb_is_found_past_the_options_before_it() {
    assert_eq!(verb(&["status", "--porcelain"]), Some("status"));
    assert_eq!(
        verb(&["-c", "a=b", "--no-optional-locks", "status"]),
        Some("status")
    );
    assert_eq!(verb(&["-C", "status", "log"]), Some("log"));
    assert_eq!(verb(&["--git-dir=x", "add", "status"]), Some("add"));
    assert_eq!(verb(&["--no-pager"]), None);
}

#[test]
fn an_option_given_its_value_as_the_next_word_takes_that_word_with_it() {
    // #874: git reads `--git-dir X` as `--git-dir=X`, so `X` is never the verb.
    for option in [
        "--git-dir",
        "--work-tree",
        "--namespace",
        "--config-env",
        "--super-prefix",
        "--attr-source",
    ] {
        assert_eq!(
            verb(&[option, "status", "log"]),
            Some("log"),
            "{option} takes the next word"
        );
        assert_eq!(verb_at(&["-c", "a=b", option, "x", "status"]), Some(4));
    }
    assert_eq!(
        verb(&["--git-dir", "x", "--work-tree", "y", "worktree", "repair"]),
        Some("worktree")
    );
    // Left with no value, there is no verb.
    assert_eq!(verb(&["--git-dir"]), None);
    assert_eq!(verb(&["--git-dir", "x"]), None);
}

#[test]
fn output_larger_than_a_pipe_buffer_does_not_deadlock_the_deadline() {
    // ~64 KiB is where an undrained pipe blocks the writer, and a wait that cannot
    // complete becomes a timeout that looks like a slow machine.
    let dir = repo();
    // Long names on purpose: `status --porcelain` writes one line per file, and the
    // point is to pass the ~64 KiB where an undrained pipe blocks the writer.
    let long = "n".repeat(60);
    for i in 0..2000 {
        std::fs::write(dir.path().join(format!("{long}{i}")), "x").unwrap();
    }

    let seen = run(dir.path(), &["status", "--porcelain"], READ).unwrap();

    assert_eq!(seen.code, Some(0), "it finished rather than timing out");
    assert!(
        seen.out.len() > 64 * 1024,
        "and it really was past the buffer: {} bytes",
        seen.out.len()
    );
}

#[test]
fn a_failed_call_carries_its_code_and_its_stderr_with_nobody_reading_the_english() {
    let dir = tempfile::tempdir().unwrap();
    let answer = run(dir.path(), &["rev-parse", "--git-dir"], READ).unwrap();
    assert_eq!(answer.code, Some(128));
    assert!(!answer.err.is_empty());
}

#[test]
fn a_network_call_refuses_ssh_even_when_config_rewrites_https_to_it() {
    // The operator's own `url.<ssh>.insteadOf <https>` is the everyday way a clone of an
    // HTTPS URL ends up on SSH. Local config stands in for the global file here: `-c`
    // on the command line beats both.
    let dir = repo();
    run(
        dir.path(),
        &[
            "config",
            "url.ssh://git@127.0.0.1:9/.insteadOf",
            "https://example.invalid/",
        ],
        READ,
    )
    .unwrap();

    let fetched = run_network(
        dir.path(),
        None,
        &["fetch", "https://example.invalid/acme/x.git"],
    )
    .unwrap();

    assert!(!fetched.ok(), "{fetched:?}");
    // From the operator's global file git refuses the transport. Planted in the repository's
    // own config, as here, the rewrite to another host is refused before git runs (P-82-1).
    // Either way nothing connects.
    assert!(
        fetched.err.contains("transport 'ssh' not allowed")
            || fetched
                .err
                .contains("rewrites a network address to another host"),
        "the call was refused, and said why: {:?}",
        fetched.err
    );
}

#[test]
fn a_network_call_asks_only_the_helper_it_was_given() {
    // One credential: a helper the repo's (or the operator's) config names — a keychain,
    // a store file, another forge's CLI — is never consulted. git passes `-c` settings on
    // to a git it runs, so a `credential fill` run from inside the call sees exactly the
    // helper list the call itself would use.
    let dir = repo();
    let theirs = dir.path().join("theirs-asked");
    let mine = dir.path().join("mine-asked");
    run(
        dir.path(),
        &[
            "config",
            "credential.helper",
            &format!("!echo asked >> '{}'", theirs.display()),
        ],
        READ,
    )
    .unwrap();
    let fill =
        "alias.fill=!printf 'protocol=https\\nhost=example.invalid\\n\\n' | git credential fill";

    run_network(
        dir.path(),
        Some(&format!("!echo asked >> '{}'", mine.display())),
        &["-c", fill, "fill"],
    )
    .unwrap();

    assert!(mine.exists(), "the helper the call was given was asked");
    assert!(!theirs.exists(), "the helper config named was never asked");
}

/// The marker that tells a re-executed copy of this test binary it is the credential
/// child.
const CREDENTIAL_CHILD: &str = "CHARTER_TEST_CREDENTIAL_CHILD";

#[test]
fn a_network_call_hands_the_forge_cli_its_credential_and_no_other_call_does() {
    // git runs the credential helper with git's own environment, so a `gh` that keeps its
    // token in `GH_TOKEN` gets nothing unless the NETWORK call passes it. Every other call
    // must not: a read has no use for a token. Re-executed, because setting a variable in
    // this process is `unsafe` and would leak into every other test.
    if std::env::var_os(CREDENTIAL_CHILD).is_some() {
        let dir = repo();
        let seen = |name: &str| dir.path().join(name);
        let dump = |file: &std::path::Path| format!("alias.dump=!env > '{}'", file.display());
        let network = seen("network.env");
        let read = seen("read.env");
        run_network(dir.path(), None, &["-c", &dump(&network), "dump"]).unwrap();
        run(dir.path(), &["-c", &dump(&read), "dump"], READ).unwrap();

        let network = std::fs::read_to_string(network).expect("the alias ran");
        let read = std::fs::read_to_string(read).expect("the alias ran");
        assert!(network.contains("GH_TOKEN=tok-under-test"), "{network}");
        assert!(!read.contains("tok-under-test"), "{read}");
        assert!(
            !network.contains("CHARTER_TEST_NOT_A_CREDENTIAL"),
            "{network}"
        );
        return;
    }
    let me = std::env::current_exe().expect("the test binary");
    let out = crate::forklock::output(
            Command::new(me)
                .args([
                    "--exact",
                    "worktree::git::tests::a_network_call_hands_the_forge_cli_its_credential_and_no_other_call_does",
                    "--nocapture",
                ])
                .env(CREDENTIAL_CHILD, "1")
                .env("GH_TOKEN", "tok-under-test")
                .env("CHARTER_TEST_NOT_A_CREDENTIAL", "1"),
        )
        .expect("the test binary re-runs");
    assert!(
        out.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn a_call_stopped_at_its_deadline_says_it_took_longer_than_the_deadline() {
    // A stopped git writes nothing, and a caller reading the first line of its stderr reported
    // "could not fetch" with no cause (the 120 s a push's base fetch is given).
    let dir = repo();
    let (answer, logged) = logged(|| {
        run(
            dir.path(),
            &["-c", "alias.hang=!sleep 30", "hang"],
            Duration::from_secs(1),
        )
        .unwrap()
    });
    assert_eq!(answer.code, None);
    assert_eq!(
        answer.err.lines().next(),
        Some("git took longer than 1 s and was stopped"),
        "{:?}",
        answer.err
    );
    // And the diagnostic log names the deadline that ended it (FS-M1a, #7893).
    assert!(
        logged.contains("a timeout expired: git's deadline, after 1000 ms"),
        "{logged}"
    );
}

/// What `f` logs at `info` and above on this thread, beside its answer.
fn logged<T>(f: impl FnOnce() -> T) -> (T, String) {
    #[derive(Clone)]
    struct Logged(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);
    impl std::io::Write for Logged {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let logged = Logged(std::sync::Arc::default());
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .with_writer({
            let logged = logged.clone();
            move || logged.clone()
        })
        .finish();
    let answer = tracing::subscriber::with_default(subscriber, f);
    let said = String::from_utf8(logged.0.lock().unwrap().clone()).unwrap();
    (answer, said)
}

#[test]
fn a_call_stopped_at_its_deadline_returns_then_and_what_git_started_is_ended_with_it() {
    // `clone` runs `git-remote-https`, which runs the credential helper. Ending git alone
    // left them running, holding the pipes, and a reader that waits for every writer
    // would have outlived the deadline; here it left a `sleep 30` behind each run.
    let dir = repo();
    let said = dir.path().join("what-the-alias-started");
    // Should the runner leave it running after all, the test does not.
    let _ends = stand_in::Ends::named_in(&said);
    let hang = format!(
        "alias.hang=!sleep 30 & echo $! > '{0}.part'; mv '{0}.part' '{0}'; sleep 30",
        said.display()
    );
    let started = Instant::now();
    let answer = run(dir.path(), &["-c", &hang, "hang"], Duration::from_secs(1)).unwrap();

    assert_eq!(answer.code, None, "the deadline passed");
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "it returned near its deadline, not when the grandchild let go: {:?}",
        started.elapsed()
    );
    // A git too slow to have started its alias within the deadline started nothing.
    #[cfg(unix)]
    if let Some(background) = stand_in::pid_named_in(&said, Duration::from_secs(5)) {
        assert!(
            stand_in::is_gone(background, Duration::from_secs(10)),
            "what git started outlived the call that was stopped"
        );
    }
}

#[cfg(unix)]
#[test]
fn a_child_that_left_the_group_holding_the_pipes_does_not_hold_the_call() {
    // What the group's end does not reach: a program that made a group of its own. It
    // keeps both pipes open, and the call still answers near its deadline. The test ends
    // it, by the id it wrote.
    let dir = repo();
    let said = dir.path().join("what-left-the-group");
    let ends = stand_in::Ends::named_in(&said);
    let hang = format!(
        "alias.hang=!perl -e 'setpgrp(0,0); sleep 20' & echo $! > '{0}.part'; \
             mv '{0}.part' '{0}'; sleep 30",
        said.display()
    );
    let started = Instant::now();
    let answer = run(dir.path(), &["-c", &hang, "hang"], Duration::from_secs(1)).unwrap();

    assert_eq!(answer.code, None, "the deadline passed");
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "it returned near its deadline, not when the one that left let go: {:?}",
        started.elapsed()
    );
    let left = stand_in::pid_named_in(&said, Duration::from_secs(5));
    drop(ends);
    if let Some(left) = left {
        assert!(
            stand_in::is_gone(left, Duration::from_secs(10)),
            "the test left its own fixture running"
        );
    }
}

/// Two linked worktrees of a repository kept outside any workspace, laid out as git lays
/// them out (no git is run): `sib`, whose entry names it back, and `moved`, whose entry
/// names a folder that is no longer there.
struct Siblings {
    _dir: tempfile::TempDir,
    root: PathBuf,
    sib: PathBuf,
    moved: PathBuf,
}

fn siblings() -> Siblings {
    let dir = tempfile::tempdir().expect("a temp dir");
    let root = std::fs::canonicalize(dir.path()).expect("resolves");
    let common = root.join("outside/.git");
    let entry = |name: &str, names: &Path| {
        let entry = common.join("worktrees").join(name);
        std::fs::create_dir_all(&entry).expect("an entry");
        std::fs::write(entry.join("commondir"), "../..\n").expect("commondir");
        std::fs::write(
            entry.join("gitdir"),
            format!("{}\n", names.join(".git").display()),
        )
        .expect("gitdir");
        entry
    };
    let sib = root.join("sib");
    let moved = root.join("moved");
    for (folder, at) in [
        (&sib, entry("sib", &sib)),
        (&moved, entry("moved", &root.join("was-here"))),
    ] {
        std::fs::create_dir_all(folder).expect("a folder");
        std::fs::write(folder.join(".git"), format!("gitdir: {}\n", at.display())).expect("a link");
    }
    Siblings {
        _dir: dir,
        root,
        sib,
        moved,
    }
}

/// Whether the runner refused the call in `dir` with one of the link check's sentences,
/// before any git ran.
fn refused_by_the_link(dir: &Path, args: &[&str]) -> Option<String> {
    let run = run(dir, args, READ).expect("answered");
    let said = run.err.trim().to_owned();
    [super::super::link::CHANGED, super::super::link::MOVED]
        .contains(&said.as_str())
        .then_some(said)
}

#[test]
fn a_connecting_verb_is_refused_outside_the_network_entry_point_before_git_runs() {
    // #1853: the one-credential rule, the network settings and the network log live on
    // `run_network`; any other runner refuses a verb that can reach another repository,
    // before git starts. A plain folder is enough: nothing is run to be refused.
    let dir = tempfile::tempdir().unwrap();
    let here = dir.path();
    let said = |raw: RawRun| {
        assert_eq!(raw.code, Some(128));
        String::from_utf8_lossy(&raw.err).trim().to_owned()
    };
    for args in [
        &["fetch", "origin"][..],
        &["push", "origin", "main"],
        &["-c", "a.b=c", "pull"],
        &["clone", "--", "/nowhere", "copy"],
        &["ls-remote", "origin"],
        &["remote", "update"],
        &["submodule", "update", "--init"],
    ] {
        let answers = [
            as_text_raw(run(here, args, READ).unwrap()),
            as_text_raw(run_untimed(here, args).unwrap()),
            as_text_raw(run_until(here, args, READ, &AtomicBool::new(false)).unwrap()),
            run_with_input(here, args, Vec::new(), READ).unwrap(),
            run_as_session(here, args, READ).unwrap(),
            run_in_hook(here, args, READ).unwrap(),
        ];
        for answer in answers {
            assert_eq!(said(answer), connecting::OFF_THE_NETWORK_ENTRY, "{args:?}");
        }
        assert!(
            matches!(spawn_fed(here, args), Ok(Err(_))),
            "a fed call is refused too: {args:?}"
        );
    }
    // The local-only lookups the network log uses are kept.
    for args in [
        &["ls-remote", "--get-url", "origin"][..],
        &["remote", "get-url", "--push", "origin"],
    ] {
        let answer = run(here, args, READ).unwrap();
        assert!(
            !answer.err.contains(connecting::OFF_THE_NETWORK_ENTRY),
            "{args:?}: {answer:?}"
        );
    }
    // And the network entry point runs them.
    let fetched = run_network(here, None, &["fetch", "origin"]).unwrap();
    assert!(!fetched.err.contains(connecting::OFF_THE_NETWORK_ENTRY));
}

fn as_text_raw(run: Run) -> RawRun {
    RawRun {
        code: run.code,
        out: run.out.into_bytes(),
        err: run.err.into_bytes(),
    }
}

#[test]
fn the_runners_that_answer_a_chats_own_git_questions_are_held_to_the_link_check() {
    // #1476: the guards' and the hook scan's runners refuse where every other runner
    // does, with the same sentence, before any git runs. A copied link is not named back
    // by its repository's record, which for any verb but a bare repair is the moved
    // folder's sentence (`link::checked`).
    use super::super::link::MOVED;
    let s = siblings();
    let impostor = s.root.join("impostor");
    std::fs::create_dir_all(&impostor).expect("a folder");
    std::fs::copy(s.sib.join(".git"), impostor.join(".git")).expect("a copied link");
    for (dir, said) in [(&s.moved, MOVED), (&impostor, MOVED)] {
        for raw in [
            run_as_session(dir, &["status", "--porcelain"], READ),
            run_in_hook(dir, &["status", "--porcelain"], READ),
        ] {
            let raw = raw.expect("answered");
            assert_eq!(raw.code, Some(128), "{}", dir.display());
            assert_eq!(String::from_utf8_lossy(&raw.err).trim(), said);
        }
    }
}

#[test]
fn the_repair_exemption_reaches_a_moved_folder_s_bare_repair_and_nothing_else() {
    use super::super::link::{CHANGED, MOVED};
    let s = siblings();
    // In the folder that was moved, any other verb, the words as another verb's
    // arguments, and the path form are held to the whole check.
    for args in [
        &["status", "--porcelain"][..],
        &["rev-parse", "worktree", "repair"][..],
        // The path form repairs the folders it names, not this one.
        &["worktree", "repair", "../sib"][..],
        &["worktree", "repair", "--", "."][..],
    ] {
        assert_eq!(
            refused_by_the_link(&s.moved, args).as_deref(),
            Some(MOVED),
            "{args:?}"
        );
    }
    // A folder whose link names an entry another folder still holds was not moved: a
    // repair there would take that folder's record.
    let impostor = s.root.join("impostor");
    std::fs::create_dir_all(&impostor).expect("a folder");
    std::fs::copy(s.sib.join(".git"), impostor.join(".git")).expect("a copied link");
    assert_eq!(
        refused_by_the_link(&impostor, &["worktree", "repair"]).as_deref(),
        Some(CHANGED)
    );
    assert_eq!(
        std::fs::read_to_string(s.root.join("outside/.git/worktrees/sib/gitdir")).unwrap(),
        format!("{}\n", s.sib.join(".git").display()),
        "the sibling's record was rewritten"
    );
    // The one thing let through: a bare `worktree repair` in the folder that was moved.
    // Asked last, since git may write the folder's record then.
    assert_eq!(refused_by_the_link(&s.moved, &["worktree", "repair"]), None);
    assert_eq!(
        refused_by_the_link(&s.moved, &["-c", "a.b=c", "worktree", "repair"]),
        None
    );
}

/// A bare repository holding a tree of four files, `a` to `d`, and the `ls-tree -z` that lists
/// it: four records.
fn four_records() -> (tempfile::TempDir, String, String) {
    let dir = tempfile::tempdir().unwrap();
    crate::testgit::run(dir.path(), &["init", "-q", "--bare", "tree.git"]);
    let git_dir = format!("--git-dir={}", dir.path().join("tree.git").display());
    let git = |args: &[&str], input: &[u8]| {
        let mut all = vec![git_dir.as_str()];
        all.extend_from_slice(args);
        let raw = run_with_input(dir.path(), &all, input.to_vec(), READ).unwrap();
        assert_eq!(raw.code, Some(0), "{}", String::from_utf8_lossy(&raw.err));
        String::from_utf8(raw.out).unwrap().trim().to_owned()
    };
    let blob = git(&["hash-object", "-w", "--stdin"], b"x");
    let entries: String = ["a", "b", "c", "d"]
        .iter()
        .map(|name| format!("100644 blob {blob}\t{name}\0"))
        .collect();
    let tree = git(&["mktree", "-z"], entries.as_bytes());
    (dir, git_dir, tree)
}

/// SK-43 (#3115): a listing past the cap that git finishes writing, and exits, before the
/// reader has counted it is still refused. The reader stalls here as a starved one does, so
/// git's exit beats its count every round: the race the 50 000-entry source test lost on a
/// loaded runner, where the flag was read before the reader set it and the cut-short listing
/// went through.
#[test]
fn a_listing_past_the_cap_is_refused_even_when_git_exits_before_the_count() {
    let (dir, git_dir, tree) = four_records();
    let listing = [git_dir.as_str(), "ls-tree", "-z", "--name-only", &tree];
    {
        let _stall = capped_hook::set(|| {
            std::thread::sleep(Duration::from_millis(50));
            Ok(())
        });
        for round in 0..20 {
            let over = run_capped(dir.path(), &listing, READ, 3).expect("git runs");
            assert!(
                over.is_none(),
                "round {round}: past the cap and let through: {over:?}"
            );
        }
    }
    let whole = run_capped(dir.path(), &listing, READ, 4)
        .expect("git runs")
        .expect("at the cap, the listing is read whole");
    assert_eq!(whole.code, Some(0));
    assert_eq!(whole.out, b"a\0b\0c\0d\0");
}

/// A listing that could not be read whole: no code, so no caller takes it for one, nothing of
/// it, and a sentence that says so and never sends anyone to install the git that just ran.
fn assert_unread(run: &RawRun, says: &str) {
    let said = String::from_utf8_lossy(&run.err);
    assert_eq!(run.code, None, "{run:?}");
    assert!(run.out.is_empty(), "{run:?}");
    assert!(said.contains(says), "{said}");
    assert!(!said.contains("Install git"), "{said}");
}

#[test]
fn a_listing_whose_read_fails_is_said_and_never_taken_for_a_listing() {
    let (dir, git_dir, tree) = four_records();
    let listing = [git_dir.as_str(), "ls-tree", "-z", "--name-only", &tree];
    let _fail = capped_hook::set(|| Err(std::io::Error::other("the pipe broke")));
    let run = run_capped(dir.path(), &listing, READ, 4)
        .expect("git ran")
        .expect("no cap was crossed");
    assert_unread(&run, "could not be read: the pipe broke");
}

#[test]
fn an_interrupted_read_is_read_again_and_the_listing_is_whole() {
    let (dir, git_dir, tree) = four_records();
    let listing = [git_dir.as_str(), "ls-tree", "-z", "--name-only", &tree];
    let interrupted = std::sync::atomic::AtomicBool::new(false);
    let _once = capped_hook::set(move || {
        if interrupted.swap(true, Ordering::Relaxed) {
            Ok(())
        } else {
            Err(std::io::ErrorKind::Interrupted.into())
        }
    });
    let whole = run_capped(dir.path(), &listing, READ, 4)
        .expect("git runs")
        .expect("under the cap");
    assert_eq!(whole.code, Some(0));
    assert_eq!(whole.out, b"a\0b\0c\0d\0");
}

#[test]
fn a_reader_that_dies_without_answering_is_said_and_never_an_empty_listing() {
    let (dir, git_dir, tree) = four_records();
    let listing = [git_dir.as_str(), "ls-tree", "-z", "--name-only", &tree];
    let _die = capped_hook::set(|| panic!("the reader died"));
    let run = run_capped(dir.path(), &listing, READ, 4)
        .expect("git ran")
        .expect("no cap was crossed");
    assert_unread(&run, "was not read to its end");
}

#[test]
fn a_commit_is_read_as_itself_whatever_refs_replace_says() {
    let dir = repo();
    let at = dir.path();
    let commit = |subject: &str| {
        let made = crate::testgit::run(
            at,
            &[
                "-c",
                "user.name=A",
                "-c",
                "user.email=a@example.invalid",
                "-c",
                "commit.gpgSign=false",
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                subject,
            ],
        );
        assert!(made.ok(), "{subject}");
        crate::testgit::run(at, &["rev-parse", "HEAD"])
            .out
            .trim()
            .to_owned()
    };
    let (first, second) = (commit("first"), commit("second"));
    assert!(crate::testgit::run(at, &["replace", &first, &second]).ok());
    let read = run(at, &["log", "-1", "--format=%s", &first], READ).expect("git runs");
    assert_eq!(read.out.trim(), "first");
}

#[test]
fn a_git_older_than_the_untracked_cache_and_the_monitor_gets_neither_and_reads_as_before() {
    // #5505's fallback: what a read is given on a git that cannot use them is nothing.
    let old = Tuning::for_git(Some((2, 34)), true);
    assert_eq!(
        old,
        Tuning {
            untracked_cache: false,
            fsmonitor: false
        }
    );
    assert!(old.for_a_read().is_empty());
    assert!(Tuning::for_git(None, true).for_a_read().is_empty());
}

#[test]
fn the_monitor_is_asked_for_only_where_git_ships_its_daemon() {
    // git 2.37 brought the built-in daemon, for macOS and Windows; Linux has none.
    assert!(!Tuning::for_git(Some((2, 36)), true).fsmonitor);
    assert!(Tuning::for_git(Some((2, 39)), true).fsmonitor);
    assert!(!Tuning::for_git(Some((2, 50)), false).fsmonitor);
    assert!(Tuning::for_git(Some((2, 50)), false).untracked_cache);
    assert_eq!(
        Tuning::for_git(Some((2, 39)), true).for_a_read(),
        ["-c", "core.fsmonitor=true"]
    );
}

#[test]
fn a_gits_version_is_read_from_what_it_says_as_apple_and_linux_spell_it() {
    assert_eq!(
        version_of("git version 2.39.5 (Apple Git-154)\n"),
        Some((2, 39))
    );
    assert_eq!(version_of("git version 2.43.0\n"), Some((2, 43)));
    assert_eq!(version_of("git version 2.47.1.windows.2\n"), Some((2, 47)));
    assert_eq!(version_of("not git\n"), None);
}

#[test]
fn a_git_with_nothing_to_tune_writes_no_index() {
    // The fallback's other half: no status that may write the index runs at all.
    let dir = tempfile::tempdir().expect("a directory");
    assert!(run_status_writing_index(dir.path(), Tuning::for_git(Some((2, 30)), false)).is_none());
}

/// What the child below is told: the address it asks.
const ROUTED_ASK: &str = "WORKTREE_GIT_TEST_ROUTED_ASK";

/// An ask that trusts only the system's certificate authorities still goes out through the
/// proxy the environment names, as an ordinary network call does: a sandboxed chat's only way
/// out is a proxy, and so is many a corporate network's.
#[test]
fn an_ask_trusting_only_the_system_still_goes_through_the_environments_proxy() {
    let dir = tempfile::tempdir().expect("a directory");
    let ca = dir.path().join("ca.pem");
    std::fs::write(&ca, "not a certificate\n").expect("a file");
    let proxy = "http://127.0.0.1:1";
    let mut env: Vec<(&str, &std::ffi::OsStr)> =
        vec![(ROUTED_ASK, "https://127.0.0.1:9/x.git".as_ref())];
    for name in CREDENTIAL_ENV {
        let lower = name.to_ascii_lowercase();
        if lower.ends_with("_proxy") {
            let value = if lower == "no_proxy" { "" } else { proxy };
            env.push((name, value.as_ref()));
        }
    }
    env.push(("SSL_CERT_FILE", ca.as_os_str()));
    crate::testrun::rerun(
        &["worktree::git::tests::the_ask_the_parent_set_up_goes_through_the_proxy"],
        &env,
    );
}

/// The child of the test above: nothing unless it was started with [`ROUTED_ASK`].
#[test]
fn the_ask_the_parent_set_up_goes_through_the_proxy() {
    let Some(address) = std::env::var_os(ROUTED_ASK) else {
        return;
    };
    let address = address.to_string_lossy().into_owned();
    let args = ["ls-remote", "--heads", "--", address.as_str()];
    let at = Path::new("/");
    let routed = run_network_in_no_repository(at, None, &args).expect("git runs");
    assert!(!routed.ok());
    assert!(went_to_the_proxy(&routed.err), "{}", routed.err);
    let trusting =
        run_network_in_no_repository_trusting_the_system(at, None, &args).expect("git runs");
    assert!(!trusting.ok());
    assert!(went_to_the_proxy(&trusting.err), "{}", trusting.err);
}

/// Whether curl's `err` says the connection that failed was to the proxy at `127.0.0.1:1`, not
/// to the address asked, port 9 (#10598). An older curl names the proxy in the address's place;
/// a newer one, as Fedora 44's, names the address and then the proxy, after a `via` it writes
/// only where there is one.
fn went_to_the_proxy(err: &str) -> bool {
    err.contains("127.0.0.1 port 1 ") || err.contains("127.0.0.1 port 9 via 127.0.0.1 ")
}

#[test]
fn a_failed_connection_is_read_as_the_proxys_in_an_older_and_a_newer_curls_words() {
    assert!(went_to_the_proxy(
        "Failed to connect to 127.0.0.1 port 1 after 0 ms: Couldn't connect to server"
    ));
    assert!(went_to_the_proxy(
        "Failed to connect to 127.0.0.1 port 9 via 127.0.0.1 after 0 ms: Could not connect to server"
    ));
    assert!(!went_to_the_proxy(
        "Failed to connect to 127.0.0.1 port 9 after 0 ms: Couldn't connect to server"
    ));
}

/// A call that trusts only the system is given every proxy and every other variable the
/// environment sets, and no certificate authority; an ordinary call is given them all.
#[test]
fn a_call_trusting_only_the_system_keeps_the_proxies_and_drops_the_certificate_authorities() {
    let var = |name: &str| Some(std::ffi::OsString::from(format!("set-{name}")));
    let names = |system_trust| -> Vec<&str> {
        credential_env_from(&var, system_trust)
            .into_iter()
            .map(|(name, _)| name)
            .collect()
    };
    assert_eq!(names(false), CREDENTIAL_ENV);
    let trusting = names(true);
    for name in [
        "HTTPS_PROXY",
        "https_proxy",
        "HTTP_PROXY",
        "http_proxy",
        "ALL_PROXY",
        "NO_PROXY",
        "no_proxy",
    ] {
        assert!(trusting.contains(&name), "{name} is kept");
    }
    for name in ["SSL_CERT_FILE", "SSL_CERT_DIR"] {
        assert!(!trusting.contains(&name), "{name} is dropped");
    }
    assert_eq!(trusting.len(), CREDENTIAL_ENV.len() - 2);
}

/// git's messages are read in the C locale on every call (#5886): a reset's "in the way"
/// files (`planegit::resolvefolder`) and a signer's refusal (`planegit::bringin`) are matched
/// by their English words, which a localised git would translate.
#[test]
fn every_git_call_reads_its_messages_in_the_c_locale() {
    let env = child_env_from("/usr/bin", &|name: &str| match name {
        "LC_ALL" => Some("de_DE.UTF-8".into()),
        "LANG" => Some("de_DE.UTF-8".into()),
        _ => None,
    });
    assert!(env.contains(&("LC_ALL", "C".to_owned())), "{env:?}");
    assert!(!env.iter().any(|(name, _)| *name == "LANG"), "{env:?}");
}

/// A repository whose config names a promisor remote fetches a missing object the moment a read
/// needs one, and the remote's `uploadpack` is a program. The runner clears the environment and
/// sets `GIT_NO_LAZY_FETCH=1` on every call, whatever this process holds; `cloneupdate`'s judge
/// reads a chat's repository through `git::run` and relies on it. git 2.44+ honours the
/// variable, and so does Apple's git 2.39.5; the judge's own real-git row is
/// `cloneupdate`'s `a_promisor_source_is_never_asked_to_fetch_what_it_is_missing`.
#[test]
fn every_git_call_runs_with_no_lazy_fetch_whatever_this_process_holds() {
    for held in [None, Some("0")] {
        let env = child_env_from("/usr/bin", &|name: &str| {
            (name == "GIT_NO_LAZY_FETCH").then(|| held.unwrap_or_default().into())
        });
        let set: Vec<_> = env
            .iter()
            .filter(|(name, _)| *name == "GIT_NO_LAZY_FETCH")
            .collect();
        assert_eq!(set, [&("GIT_NO_LAZY_FETCH", "1".to_owned())], "{env:?}");
    }
}

/// A child that writes `lines` lines to stderr, `gap_ms` apart, then exits.
fn writes_slowly(lines: u32, gap_ms: u32) -> Child {
    let script = format!(
        "i=0; while [ $i -lt {lines} ]; do echo progress >&2; sleep 0.{gap_ms:03}; i=$((i+1)); done"
    );
    let mut command = std::process::Command::new("sh");
    command
        .args(["-c", &script])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    crate::forklock::spawn(&mut command).expect("sh runs")
}

/// #7587: a fetch that goes silent is cut at the stall, long before its upper bound.
#[test]
fn a_call_that_writes_nothing_for_the_stall_is_cut_and_says_so() {
    let mut command = std::process::Command::new("sh");
    command
        .args(["-c", "echo first >&2; sleep 30"])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    let child = crate::forklock::spawn(&mut command).expect("sh runs");
    let started = Instant::now();
    let raw = wait_raw_until(
        child,
        Duration::from_secs(60),
        None,
        Some(Duration::from_millis(400)),
    )
    .expect("waits");
    assert_eq!(raw.code, None, "the child was ended");
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "{:?}",
        started.elapsed()
    );
    let said = String::from_utf8_lossy(&raw.err);
    assert!(said.starts_with("git was silent for"), "{said}");
}

/// #7587: a slow fetch that keeps writing runs past the stall, to its end.
#[test]
fn a_call_that_keeps_writing_runs_past_the_stall_without_being_cut() {
    // 8 lines 150 ms apart: 1.2 s in all, each gap well inside the 500 ms stall.
    let raw = wait_raw_until(
        writes_slowly(8, 150),
        Duration::from_secs(60),
        None,
        Some(Duration::from_millis(500)),
    )
    .expect("waits");
    assert_eq!(raw.code, Some(0), "{}", String::from_utf8_lossy(&raw.err));
    assert_eq!(
        String::from_utf8_lossy(&raw.err)
            .matches("progress")
            .count(),
        8
    );
}

/// #10397: what ends a call is its silence, however long it has run, until its upper bound.
#[test]
fn a_call_is_over_at_its_deadline_or_after_its_silence_and_never_for_being_slow() {
    let at = |ran, silent, stall: Option<u64>| {
        over(
            Duration::from_secs(ran),
            Duration::from_secs(silent),
            FETCH_AT_MOST,
            stall.map(Duration::from_secs),
        )
    };
    let most = FETCH_AT_MOST.as_secs();
    assert_eq!(at(most - 1, 179, Some(180)), None);
    assert_eq!(at(180, 180, Some(180)), Some(Over::Silence));
    assert_eq!(at(most, 0, Some(180)), Some(Over::Deadline));
    assert_eq!(at(most, 180, Some(180)), Some(Over::Deadline));
    assert_eq!(at(most - 1, most - 1, None), None);
}

/// #10397: a stopped fetch's half-written pack goes, and the one another fetch is writing into
/// the same clone stays, though it was begun later and has the same kind of name.
#[cfg(unix)]
#[test]
fn a_stopped_fetch_leaves_no_half_written_pack_and_takes_no_other_fetchs() {
    let dir = tempfile::tempdir().expect("a directory");
    let root = std::fs::canonicalize(dir.path()).expect("its real path");
    let packs = root.join("objects/pack");
    std::fs::create_dir_all(&packs).expect("a pack folder");
    let (own, other) = (packs.join("tmp_pack_own"), packs.join("tmp_pack_other"));
    // The pack is held by a process below the one started, as git's index-pack holds it.
    let writing = |pack: &Path| {
        let mut command = std::process::Command::new("sh");
        command
            .args(["-c", "(exec 5>\"$1\"; sleep 30; :) & wait", "sh"])
            .arg(pack)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        lead(&mut command);
        crate::forklock::spawn(&mut command).expect("sh runs")
    };
    let stopped = writing(&own);
    let mut beside = writing(&other);
    let until = Instant::now() + Duration::from_secs(10);
    while !(own.exists() && other.exists()) {
        assert!(Instant::now() < until, "the packs were never begun");
        std::thread::sleep(Duration::from_millis(10));
    }
    let raw = wait_raw_watched(
        stopped,
        Duration::from_secs(60),
        None,
        Some(Duration::from_millis(300)),
        None,
        (GIT_DEADLINE, true),
    )
    .expect("waits");
    let (own_left, other_left) = (own.exists(), other.exists());
    stop(&mut beside);
    assert_eq!(raw.code, None, "the fetch was ended");
    assert!(!own_left, "its half-written pack was left behind");
    assert!(other_left, "another fetch's pack was removed");
}

/// #10397: a fetch asks git for its progress, which keeps the waiting command told, and the
/// caller reads git's own words without it.
#[test]
fn a_fetch_tells_whoever_waits_that_it_is_alive_and_answers_without_its_progress() {
    let dir = tempfile::tempdir().expect("a directory");
    let root = std::fs::canonicalize(dir.path()).expect("its real path");
    let (theirs, ours) = (root.join("theirs"), root.join("ours"));
    for at in [&theirs, &ours] {
        std::fs::create_dir_all(at).expect("a folder");
        assert!(
            run(at, &["init", "-q", "-b", "main", "."], READ)
                .unwrap()
                .ok()
        );
    }
    std::fs::write(theirs.join("a.txt"), "a\n").expect("a file");
    assert!(run(&theirs, &["add", "a.txt"], READ).unwrap().ok());
    let commit = [
        "-c",
        "user.name=t",
        "-c",
        "user.email=t@example.invalid",
        "commit",
        "-q",
        "-m",
        "a",
    ];
    assert!(run(&theirs, &commit, READ).unwrap().ok());
    let beats = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
    let counted = beats.clone();
    let pulse = crate::hookwire::alive::Pulse::saying(move || {
        counted.fetch_add(1, Ordering::Relaxed);
        true
    });
    let from = theirs.to_string_lossy().into_owned();
    let fetched = crate::hookwire::alive::within(Some(&pulse), || {
        fetch(
            &ours,
            None,
            &[&from, "+refs/heads/main:refs/remotes/origin/main"],
        )
    })
    .expect("git runs");
    assert!(fetched.ok(), "{}", fetched.err);
    assert!(beats.load(Ordering::Relaxed) > 0, "nothing was told");
    assert!(fetched.err.contains("origin/main"), "{}", fetched.err);
    assert!(!fetched.err.contains('%'), "{}", fetched.err);
}

/// #10397: git rewrites a progress line with `\r`, so a reason can stand on the same line.
#[test]
fn a_reason_is_read_from_among_progress_lines() {
    assert_eq!(
        without_progress(
            "git was silent for 180 s and was stopped\nremote: Counting objects:  50% (1/2)\r\
             remote: Counting objects: 100% (2/2), done.\nReceiving objects:  10% (1/9)\r\
             fatal: early EOF\n * [new branch] a -> origin/a\n"
        ),
        "git was silent for 180 s and was stopped\nfatal: early EOF\n * [new branch] a -> origin/a\n"
    );
}

/// #9501: a test build lets a network git reach a forge served on loopback over plain HTTP,
/// and nothing else: the one-credential rule's refusal of `http` holds for every other URL.
#[test]
fn only_a_test_build_lets_plain_http_reach_a_loopback_forge() {
    let allows = |args: &[&str]| loopback_http(args).is_some();
    assert!(allows(&[
        "push",
        "http://127.0.0.1:4100/github.com/acme/app.git",
        "a:b"
    ]));
    assert!(allows(&[
        "push",
        "--porcelain",
        "http://localhost:9/x.git",
        "a:b"
    ]));
    assert!(allows(&["push", "http://[::1]:9/x.git", "a:b"]));
    assert!(!allows(&["push", "https://github.com/acme/app.git", "a:b"]));
    assert!(!allows(&["push", "http://example.com/acme/app.git", "a:b"]));
    assert!(!allows(&[
        "push",
        "http://127.0.0.1.example.com/app.git",
        "a:b"
    ]));
    assert!(!allows(&["push", "http://user@127.0.0.1:9/app.git", "a:b"]));
    assert!(
        !allows(&["push", "--porcelain", "a:b"]),
        "a line naming no URL"
    );
    assert!(
        !allows(&[
            "push",
            "http://127.0.0.1:9/a.git",
            "http://example.com/b.git"
        ]),
        "every URL on the line must be loopback"
    );
    assert_eq!(
        loopback_http(&["push", "http://127.0.0.1:9/a.git", "a:b"]),
        Some("protocol.http.allow=always")
    );
}
