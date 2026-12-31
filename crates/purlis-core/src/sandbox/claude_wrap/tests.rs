// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A Claude Code chat on a runner, wrapped whole by purlis (#4083), and on a profile for
//! sandboxed chats only (#2037): what starts it, what its profile holds, read by the wrap's own
//! reader, and that a person's own Linux keeps its own on a profile for every chat.

use std::path::{Path, PathBuf};

use purlis_linux_sandbox::profile::{FileOp, Kind, Op, Profile, Remote};
use purlis_session_protocol::hostlink::{LinkKey, Pinned};

use crate::harness::Harness;
use crate::sandbox::backend::{LANDLOCK, Missing};
use crate::sandbox::claude_wrap::{self, Wrap};
use crate::sandbox::signin::ProfileFolders;
use crate::sandbox::{Applied, At, Form, Level, Machine, NotStarted, Os, Words, for_start};

pub(crate) mod stand_in;

const FULL: &str = "[sandbox]\nmode = \"on\"\negress = [\"model-providers\"]\n";
const FLOOR: &str = "schema = 1\n";

struct Place {
    _home: tempfile::TempDir,
    home: PathBuf,
    machine: Machine,
    plane: tempfile::TempDir,
}

/// A project saying `manifest` on a Linux machine, paired as a runner where `paired` says so.
fn place(manifest: &str, paired: bool) -> Place {
    let held = tempfile::tempdir().expect("a home");
    let home = crate::sandbox::real(held.path());
    let config = home.join(".config");
    std::fs::create_dir_all(&config).expect("a config home");
    if paired {
        let desktop = Pinned {
            device: "01JA0DESKT0P00000000000000".into(),
            key: LinkKey::generate().expect("a key").public(),
        };
        crate::runnerlink::pair(&config, &desktop).expect("paired");
    }
    let plane = tempfile::tempdir().expect("a project");
    std::fs::write(plane.path().join("purlis.toml"), manifest).expect("the manifest");
    let machine = Machine {
        env: crate::secrets::Env::of(&[(
            crate::machine::HOME_VAR,
            config.to_str().expect("a path"),
        )]),
        home: Some(home.clone()),
        os: Os::Linux,
    };
    Place {
        _home: held,
        home,
        machine,
        plane,
    }
}

fn only_landlock(program: &str) -> bool {
    program == LANDLOCK
}

/// What a chat of Claude Code starts under at `place`, on its profile's folder `config`.
fn started(place: &Place, config: &Path) -> Applied {
    let mut applied = for_start(
        Harness::ClaudeCode,
        place.plane.path(),
        &place.machine,
        &only_landlock,
    )
    .expect("it starts")
    .expect("a sandbox in force");
    applied.on_profile(&ProfileFolders {
        config: Some(config.to_path_buf()),
        ..ProfileFolders::default()
    });
    applied
}

fn wrap_of(applied: &Applied) -> Wrap {
    let Form::ClaudeWrapped(wrap) = applied.form() else {
        panic!("not wrapped: {:?}", applied.form());
    };
    wrap.clone()
}

/// The profile of a chat in `cwd`, read as the wrap reads it, reporting on `socket`.
fn profile_of(wrap: &Wrap, cwd: &Path, tmp: &Path, socket: &Path) -> Profile {
    let written =
        claude_wrap::profile(wrap, cwd, tmp, &[4040, 4041], Some(socket), None).expect("written");
    Profile::parse(&written).expect("it reads")
}

fn writes(profile: &Profile, path: &Path) -> bool {
    profile.allows(&Op::File {
        what: FileOp::WriteData,
        path,
        kind: Kind::Regular,
    })
}

fn reads(profile: &Profile, path: &Path) -> bool {
    profile.allows(&Op::File {
        what: FileOp::ReadData,
        path,
        kind: Kind::Regular,
    })
}

#[test]
fn a_claude_code_chat_on_a_runner_needs_the_kernel_and_no_program() {
    for (manifest, level) in [(FULL, Level::Full), (FLOOR, Level::Floor)] {
        let place = place(manifest, true);
        let applied = started(&place, &place.home.join("work"));
        assert!(matches!(applied.form(), Form::ClaudeWrapped(_)));
        assert_eq!(applied.level(), level);
        assert_eq!(applied.backend_word(), Some("landlock"));
        assert!(applied.through_purlis_proxy());
    }
}

#[test]
fn a_wrapped_claude_code_chat_never_writes_the_project_roots_git_folder_and_records_it_held() {
    let place = place(FULL, true);
    let root = crate::sandbox::real(place.plane.path());
    let held = root.join(".git");
    std::fs::create_dir_all(held.join("refs/heads")).unwrap();
    let applied = started(&place, &place.home.join("work"));
    assert!(matches!(applied.form(), Form::ClaudeWrapped(_)));
    assert_eq!(applied.confines().roots_git, Some(held.clone()));
    let Form::ClaudeWrapped(wrap) = applied.form_in(Some(&root)) else {
        panic!("not wrapped");
    };
    let profile = profile_of(
        &wrap,
        &root,
        &place.home.join("tmp"),
        &place.home.join("s.sock"),
    );
    assert!(!writes(&profile, &held.join("refs/heads/main")));
    assert!(!writes(&profile, &held.join("HEAD")));
    assert!(writes(&profile, &root.join("notes.md")));
}

#[test]
fn a_wrapped_claude_code_chat_in_a_branch_folder_never_writes_its_clones_git_folder() {
    let place = place(FULL, true);
    let root = crate::sandbox::real(place.plane.path());
    let workspace = root.join("workspaces/w");
    let clone_git = workspace.join("repos/a/.git");
    let record = clone_git.join("worktrees/p1");
    std::fs::create_dir_all(&record).unwrap();
    std::fs::write(record.join("commondir"), "../..\n").unwrap();
    let piece = workspace.join(".worktrees/a/p1");
    std::fs::create_dir_all(&piece).unwrap();
    std::fs::write(
        piece.join(".git"),
        format!("gitdir: {}\n", record.display()),
    )
    .unwrap();
    let applied = started(&place, &place.home.join("work"));
    let Form::ClaudeWrapped(wrap) = applied.form_in(Some(&piece)) else {
        panic!("not wrapped");
    };
    let profile = profile_of(
        &wrap,
        &piece,
        &place.home.join("tmp"),
        &place.home.join("s.sock"),
    );
    assert!(!writes(&profile, &record.join("index")));
    assert!(!writes(&profile, &clone_git.join("refs/heads/p1")));
    assert!(writes(&profile, &piece.join("src.rs")));
}

#[test]
fn a_runner_whose_kernel_cannot_apply_the_wrap_refuses_the_chat_in_words() {
    let place = place(FULL, true);
    let refused = for_start(
        Harness::ClaudeCode,
        place.plane.path(),
        &place.machine,
        &|_| false,
    );
    assert!(matches!(
        refused,
        Err(NotStarted::NoBackend(Missing::Landlock))
    ));
}

#[test]
fn on_a_person_s_own_linux_without_landlock_6_a_claude_code_chat_is_told_no_other_profile_helps() {
    // ADR 0067 as amended 2026-11-10: Claude Code runs in purlis's wrap on Linux too, so a
    // Claude Code profile is no way round a kernel without Landlock 6, here as on a runner.
    let place = place(FULL, false);
    assert!(!place.machine.is_a_runner());
    let refused = for_start(
        Harness::ClaudeCode,
        place.plane.path(),
        &place.machine,
        &|_| false,
    )
    .expect_err("refused: the kernel cannot apply the wrap");
    assert_eq!(refused, NotStarted::NoBackend(Missing::Landlock));
    let said = refused.to_string();
    assert!(!said.contains("profile"), "{said}");
    assert!(
        said.ends_with(
            "Nothing was started. Update to Linux 6.12 or later, or start this chat without the \
             sandbox from the new-chat picker."
        ),
        "{said}"
    );
}

#[test]
fn on_a_person_s_own_linux_a_sandboxed_claude_code_chat_runs_in_purlis_s_wrap() {
    // ADR 0067 as amended 2026-11-10: on a person's own Linux machine, as on a runner, a
    // sandboxed Claude Code chat runs whole inside purlis's wrap, at the full sandbox and at the
    // floor, needing the kernel and no program of its own sandbox. Its start asks for a profile
    // for sandboxed chats only ([`crate::start::profile_refusal`]).
    for (manifest, level) in [(FULL, Level::Full), (FLOOR, Level::Floor)] {
        let place = place(manifest, false);
        assert!(!place.machine.is_a_runner());
        assert!(place.machine.purlis_wraps(Harness::ClaudeCode));
        let applied = for_start(
            Harness::ClaudeCode,
            place.plane.path(),
            &place.machine,
            &only_landlock,
        )
        .expect("it starts with the kernel alone")
        .expect("a sandbox in force");
        assert!(matches!(applied.form(), Form::ClaudeWrapped(_)));
        assert_eq!(applied.level(), level);
        assert_eq!(applied.backend_word(), Some("landlock"));
        assert!(applied.through_purlis_proxy());
        let applied = started(&place, &place.home.join("work"));
        assert_eq!(
            wrap_of(&applied).settings().sandbox,
            serde_json::json!({ "enabled": false })
        );
    }
}

#[test]
fn purlis_wraps_claude_code_only_on_linux() {
    let place = place(FULL, false);
    let on_a_mac = Machine {
        os: Os::MacOs,
        ..place.machine.clone()
    };
    assert!(!on_a_mac.purlis_wraps(Harness::ClaudeCode));
    assert!(place.machine.purlis_wraps(Harness::ClaudeCode));
    assert!(place.machine.purlis_wraps(Harness::Codex));
}

#[test]
fn a_pairing_that_cannot_be_read_is_still_a_runner() {
    // Fail closed (#4083, ruled 2026-10-30): a runner whose pairing broke still never starts a
    // Claude Code chat outside the wrap, on a profile wrapped chats wrote.
    let unpaired = place(FULL, false);
    let place = place(FULL, true);
    std::fs::write(
        crate::machine::dir(&place.home.join(".config")).join(crate::runnerlink::PEERS_FILE),
        "not what purlis writes",
    )
    .expect("written over");
    assert!(place.machine.is_a_runner());
    assert!(!unpaired.machine.is_a_runner());
}

#[test]
fn only_linux_has_runners() {
    let place = place(FULL, true);
    let machine = Machine {
        os: Os::MacOs,
        ..place.machine.clone()
    };
    assert!(!machine.is_a_runner());
    assert!(!machine.purlis_wraps(Harness::ClaudeCode));
}

#[test]
fn claude_code_s_own_sandbox_is_off_and_its_tools_keep_their_rules() {
    let place = place(FULL, true);
    let home = place.home.join("work");
    let applied = started(&place, &home);
    let settings = wrap_of(&applied).settings();
    assert_eq!(settings.sandbox, serde_json::json!({ "enabled": false }));
    assert!(settings.is_off());
    assert!(settings.deny.iter().any(|rule| rule == "WebFetch"));
    // Its sign-in is read by the harness, and the tools it offers a model are still denied it.
    let sign_in = format!("Read(/{}/.credentials.json)", home.display());
    assert!(settings.deny.contains(&sign_in), "{:?}", settings.deny);
}

#[test]
fn an_older_claude_code_goes_through_the_proxy_all_the_same() {
    let place = place(FULL, true);
    let mut applied = started(&place, &place.home.join("work"));
    applied.answered("2.1.100 (Claude Code)");
    assert!(applied.through_purlis_proxy());
    assert!(applied.older_notice().is_none());
}

#[test]
fn what_waits_for_a_chat_is_denied_to_reads_too_though_its_hooks_run_inside() {
    let place = place(FULL, true);
    let wrap = wrap_of(&started(&place, &place.home.join("work")));
    let of_what_waits: Vec<_> = wrap
        .denied
        .iter()
        .filter(|denial| denial.path.ends_with(crate::handback::DIR_NAME))
        .collect();
    assert!(!of_what_waits.is_empty(), "{:?}", wrap.denied);
    assert!(
        of_what_waits
            .iter()
            .all(|denial| denial.access == crate::sandbox::Access::ReadWrite),
        "{of_what_waits:?}"
    );
}

#[test]
fn what_only_its_own_sandbox_needed_is_left_out() {
    let place = place(FLOOR, true);
    let repo = place.plane.path().join("repo");
    std::fs::create_dir_all(repo.join(".git")).expect("a repository");
    let pin = crate::sandbox::real(&repo).join(".git/config");
    let wrap = wrap_of(&started(&place, &place.home.join("work")));
    let rule = format!("Edit(/{})", pin.display());
    assert!(!wrap.rules.deny.contains(&rule), "{:?}", wrap.rules.deny);
}

#[test]
fn the_whole_line_runs_in_the_wrap_with_its_traffic_and_temp_folder_its_own() {
    let place = place(FULL, true);
    let home = place.home.join("work");
    let applied = started(&place, &home);
    let cwd = place.plane.path().join("w");
    std::fs::create_dir(&cwd).expect("a folder");
    let confinement = applied.confine().expect("confined").expect("a proxy");
    let tmp = confinement.tmp().expect("a temp folder").to_path_buf();
    let words = |text: &str| text.split(' ').map(str::to_owned).collect::<Vec<_>>();
    let line = applied
        .line(
            Words {
                program: "/opt/claude".to_owned(),
                command: words("--model m"),
                armed: Vec::new(),
                charters: words("--resume s"),
            },
            &At {
                cwd: Some(&cwd),
                confinement: Some(&confinement),
                purlis: Some(Path::new("/opt/purlis")),
                ..At::default()
            },
        )
        .expect("it starts");
    assert_eq!(line.program, "/opt/purlis");
    assert_eq!(line.args[0], purlis_linux_sandbox::COMMAND);
    let at = line
        .args
        .iter()
        .position(|word| word == "/opt/claude")
        .expect("the harness on the line");
    assert_eq!(line.args[at + 1..], ["--model", "m", "--resume", "s"]);
    let has = |key: &str, value: &str| {
        line.env
            .iter()
            .any(|(name, set)| name == key && (value.is_empty() || set == value))
    };
    assert!(has("HTTPS_PROXY", &confinement.proxy_url()));
    assert!(has("TMPDIR", tmp.to_str().expect("a path")));
    assert!(has(claude_wrap::TMP_ENV, tmp.to_str().expect("a path")));
    assert!(has(claude_wrap::QUIET_ENV, "1"));
    assert!(has(crate::hookwire::WRAPPED_ENV, "1"));
    assert!(applied.ssh_route(Some(&confinement)).is_some());
    assert!(applied.claude_ssh_route(Some(&confinement)).is_none());
}

/// A start can still be refused after its line is built (its settings' file, its terminal), so
/// the line readies nothing in the profile's folder: no folder made, no link taken out, no trust
/// marked. The start readies it once nothing more can refuse it.
#[test]
fn a_wrapped_chat_s_line_readies_nothing_until_its_start_is_past_every_refusal() {
    let place = place(FULL, true);
    let home = place.home.join("work");
    std::fs::create_dir_all(&home).expect("its folder");
    let applied = started(&place, &home);
    let cwd = place.plane.path().join("w");
    std::fs::create_dir(&cwd).expect("a folder");
    let confinement = applied.confine().expect("confined").expect("a proxy");
    applied
        .line(
            Words {
                program: "/opt/claude".to_owned(),
                command: Vec::new(),
                armed: Vec::new(),
                charters: Vec::new(),
            },
            &At {
                cwd: Some(&cwd),
                confinement: Some(&confinement),
                purlis: Some(Path::new("/opt/purlis")),
                ..At::default()
            },
        )
        .expect("it starts");
    assert!(!home.join("todos").exists(), "a folder was made");
    assert!(
        !home.join(claude_wrap::STATE_FILE).exists(),
        "the trust was marked"
    );
    applied.ready_to_start(&cwd).expect("readied");
    assert!(home.join("todos").is_dir());
    assert!(home.join(claude_wrap::STATE_FILE).is_file());
}

#[test]
fn a_chat_with_no_config_folder_purlis_can_hold_is_not_started() {
    let place = place(FULL, true);
    let real = place.home.join("elsewhere");
    std::fs::create_dir(&real).expect("a folder");
    let link = place.home.join("linked");
    std::os::unix::fs::symlink(&real, &link).expect("a link");
    let applied = started(&place, &link);
    let cwd = place.plane.path();
    let confinement = applied.confine().expect("confined").expect("a proxy");
    let refused = applied
        .line(
            Words {
                program: "/opt/claude".to_owned(),
                command: Vec::new(),
                armed: Vec::new(),
                charters: Vec::new(),
            },
            &At {
                cwd: Some(cwd),
                confinement: Some(&confinement),
                purlis: Some(Path::new("/opt/purlis")),
                ..At::default()
            },
        )
        .expect_err("refused");
    assert!(refused.contains("config folder"), "{refused}");
}

#[test]
fn its_config_folder_is_written_only_where_a_turn_writes_at_either_level() {
    for manifest in [FULL, FLOOR] {
        let place = place(manifest, true);
        let home = place.home.join("work");
        let applied = started(&place, &home);
        let cwd = crate::sandbox::real(place.plane.path());
        let tmp = place.home.join("tmp");
        let socket = place.home.join("run/hooks.sock");
        let profile = profile_of(&wrap_of(&applied), &cwd, &tmp, &socket);
        for written in [
            "projects/-w/one.jsonl",
            "projects/-w/memory/MEMORY.md",
            "shell-snapshots/one.sh",
            "todos/one.json",
            "plugins/data/purlis-inline/one",
            "history.jsonl",
            ".credentials.json",
        ] {
            assert!(writes(&profile, &home.join(written)), "{written}");
        }
        for held in [
            ".claude.json",
            "settings.json",
            "settings.local.json",
            "CLAUDE.md",
            "hooks/a.sh",
            "skills/a/SKILL.md",
            "commands/a.md",
            "agents/a.md",
            "plugins/installed_plugins.json",
            "projects",
            "something-new",
        ] {
            assert!(!writes(&profile, &home.join(held)), "{held}");
        }
        assert!(reads(&profile, &home.join(".credentials.json")));
        assert!(reads(&profile, &home.join("settings.json")));
        // Neither the folder nor one above it moves, and no link is made where it writes.
        for path in [home.as_path(), place.home.as_path()] {
            assert!(
                !profile.allows(&Op::File {
                    what: FileOp::Unlink,
                    path,
                    kind: Kind::Directory,
                }),
                "{path:?}"
            );
        }
        assert!(!profile.allows(&Op::File {
            what: FileOp::Create,
            path: &home.join("projects/-w/link"),
            kind: Kind::Symlink,
        }));
        // Its hook socket is reached, and its folder never written.
        assert!(profile.allows(&Op::Connect(Remote::Unix(Some(&socket)))));
        assert!(!writes(&profile, &socket));
    }
}

/// **What Claude Code makes in its config folder to renew its sign-in** (#10438), as 2.1.357 was
/// seen to, and nothing wider: a renewal refused its lock sends no request, and every chat on the
/// profile is signed out as its token ends.
#[test]
fn its_sign_in_is_renewed_under_the_locks_claude_code_takes_at_either_level() {
    for manifest in [FULL, FLOOR] {
        let place = place(manifest, true);
        let home = place.home.join("work");
        let applied = started(&place, &home);
        let cwd = crate::sandbox::real(place.plane.path());
        let tmp = place.home.join("tmp");
        let socket = place.home.join("run/hooks.sock");
        let profile = profile_of(&wrap_of(&applied), &cwd, &tmp, &socket);
        let made = |name: &str, kind: Kind| {
            [FileOp::Create, FileOp::Unlink].into_iter().all(|what| {
                profile.allows(&Op::File {
                    what,
                    path: &home.join(name),
                    kind,
                })
            })
        };
        for lock in [
            ".oauth_refresh.lock",
            ".oauth_refresh.lock.set-aside-1798209543-1",
            ".storage-write.lock",
        ] {
            assert!(made(lock, Kind::Directory), "{lock}");
            assert!(!made(lock, Kind::Symlink), "{lock}");
            assert!(!writes(&profile, &home.join(lock).join("inside")), "{lock}");
        }
        for file in [
            ".oauth_refresh.lock.owner",
            ".oauth_refresh.lock.owner.tmp.e20bfb1d",
            ".credentials.json.tmp.c52d4150",
        ] {
            assert!(writes(&profile, &home.join(file)), "{file}");
            assert!(!made(file, Kind::Symlink), "{file}");
        }
        for held in [
            ".credentials.json.tmp.",
            ".credentials.json.tmp.c52d4150.sh",
            ".credentials.json.tmp.c52d4150/inside",
            ".credentials.json.bak",
            ".oauth_refresh.lock.owner.tmp.x",
            ".oauth_refresh.lock.set-aside-",
            ".oauth_refresh.lock.set-aside-1798209543",
            ".oauth_refresh.lock.set-aside-1798209543-1.sh",
            ".purlis-set-aside-01MAN3C4X1M5Z4BZ5NNJQSC2BF",
            ".claude.json.lock",
            ".claude.json.tmp.c52d4150",
            "settings.json.tmp.c52d4150",
            "skills/.credentials.json.tmp.c52d4150",
        ] {
            assert!(!writes(&profile, &home.join(held)), "{held}");
        }
    }
}

/// The renewed sign-in waits in a file of its own before it takes the old one's place, and one
/// left behind by a chat that was ended holds a sign-in too: its tools are denied it as well.
#[test]
fn its_tools_are_denied_a_renewed_sign_in_not_yet_in_its_place() {
    let place = place(FULL, true);
    let home = place.home.join("work");
    let deny = wrap_of(&started(&place, &home)).settings().deny;
    for tool in ["Read", "Edit"] {
        let rule = format!("{tool}(/{}/.credentials.json.tmp.*)", home.display());
        assert!(deny.contains(&rule), "{rule}: {deny:?}");
    }
}

/// Below `plugins/data`, the one place under `plugins` a turn writes, what the floor holds by name
/// everywhere stays held: the allow that lets a plugin's data be written gives back no planted
/// name, no link, and at the floor no project's state folder.
#[test]
fn below_a_plugin_s_data_folder_every_planted_name_stays_held_at_either_level() {
    for manifest in [FULL, FLOOR] {
        let place = place(manifest, true);
        let home = place.home.join("work");
        let applied = started(&place, &home);
        let cwd = crate::sandbox::real(place.plane.path());
        let tmp = place.home.join("tmp");
        let socket = place.home.join("run/hooks.sock");
        let profile = profile_of(&wrap_of(&applied), &cwd, &tmp, &socket);
        let data = home.join("plugins/data/x");
        assert!(writes(&profile, &data.join("one")), "{manifest}");
        for held in [
            ".git/hooks/pre-commit",
            ".git/config",
            ".envrc",
            ".mcp.json",
            ".claude/settings.json",
            ".purlis/app/x",
        ] {
            // At the full sandbox a project's state folder is held by what the chat may write,
            // which is its own project: the floor's rule for every project is the floor's.
            if manifest == FULL && held.starts_with(".purlis") {
                continue;
            }
            assert!(!writes(&profile, &data.join(held)), "{manifest}: {held}");
        }
        assert!(
            !profile.allows(&Op::File {
                what: FileOp::Create,
                path: &data.join("link"),
                kind: Kind::Symlink,
            }),
            "{manifest}"
        );
    }
}

#[test]
fn another_profile_s_folder_is_neither_read_nor_written() {
    for manifest in [FULL, FLOOR] {
        let place = place(manifest, true);
        let profiles = crate::sandbox::Homes::of(&place.machine)
            .profiles
            .expect("profiles");
        let home = profiles.join("work/config");
        let other = profiles.join("private/config/.credentials.json");
        let applied = started(&place, &home);
        let wrap = wrap_of(&applied);
        assert_eq!(wrap.home.as_deref(), Some(home.as_path()));
        let profile = profile_of(
            &wrap,
            &crate::sandbox::real(place.plane.path()),
            &place.home.join("tmp"),
            &place.home.join("run/hooks.sock"),
        );
        assert!(!reads(&profile, &other));
        assert!(!writes(&profile, &other));
        assert!(reads(&profile, &home.join(".credentials.json")));
    }
}

#[test]
fn a_chat_whose_folder_holds_its_config_folder_is_not_wrapped() {
    let place = place(FULL, true);
    let cwd = crate::sandbox::real(place.plane.path());
    let home = cwd.join(".claude-profile");
    let wrap = wrap_of(&started(&place, &home));
    let refused = claude_wrap::profile(&wrap, &cwd, &place.home.join("tmp"), &[4040], None, None);
    assert_eq!(refused, Err(claude_wrap::OVERLAP));
}

/// **A chat cannot keep a profile from renewing its sign-in after it ends** (#10438): it may make
/// the locks, so it may leave one no renewal can take. A renewal's own lock, held or old, stays.
#[test]
fn a_renewal_s_lock_no_renewal_made_is_taken_out() {
    let locks = [".oauth_refresh.lock", ".storage-write.lock"];
    let home = tempfile::tempdir().expect("a folder");
    let home = home.path();
    let kept = home.join("kept");
    std::fs::write(&kept, "kept").expect("a file");

    for lock in locks {
        let lock = home.join(lock);
        let made = |ago: i64| {
            std::fs::create_dir(&lock).expect("a lock");
            let now = std::time::SystemTime::now();
            let by = std::time::Duration::from_secs(ago.unsigned_abs());
            let at = if ago < 0 { now + by } else { now - by };
            std::fs::File::open(&lock)
                .and_then(|lock| lock.set_modified(at))
                .expect("its time");
        };
        for ago in [0, 3600] {
            made(ago);
            claude_wrap::no_planted_locks(home);
            assert!(lock.is_dir(), "a renewal's own, of {ago} s ago");
            std::fs::remove_dir(&lock).expect("let go");
        }
        made(-3600);
        claude_wrap::no_planted_locks(home);
        assert!(!lock.exists(), "of a time yet to come");

        std::fs::create_dir_all(lock.join("b/c")).expect("a full one");
        std::os::unix::fs::symlink(home, lock.join("b/link")).expect("a link");
        claude_wrap::no_planted_locks(home);
        assert!(!lock.exists(), "a full one");

        std::fs::write(&lock, "").expect("a file");
        claude_wrap::no_planted_locks(home);
        assert!(!lock.exists(), "a file");
    }

    let owner = home.join(".oauth_refresh.lock.owner");
    std::fs::write(&owner, "its own").expect("the owner's file");
    claude_wrap::no_planted_locks(home);
    assert!(owner.is_file());
    std::fs::remove_file(&owner).expect("let go");
    std::fs::create_dir_all(owner.join("b")).expect("a folder in its place");
    claude_wrap::no_planted_locks(home);
    assert!(!owner.exists());
    assert!(kept.is_file(), "nothing is removed through a link");
}

/// The names left in `home`.
#[cfg(unix)]
fn left_in(home: &Path) -> Vec<String> {
    let mut left: Vec<String> = std::fs::read_dir(home)
        .expect("a folder")
        .map(|entry| {
            entry
                .expect("an entry")
                .file_name()
                .into_string()
                .expect("a name")
        })
        .collect();
    left.sort();
    left
}

/// A chat may move a folder it filled and shut into the lock's place: purlis opens it again and
/// leaves nothing of it. On Linux, where Claude Code is wrapped: macOS moves no folder its owner
/// may not write (#10552).
#[cfg(target_os = "linux")]
#[test]
fn a_lock_whose_folders_are_shut_is_taken_out_too() {
    use std::os::unix::fs::PermissionsExt as _;
    for mode in [0o500, 0o000] {
        let home = tempfile::tempdir().expect("a folder");
        let home = home.path();
        let lock = home.join(".oauth_refresh.lock");
        std::fs::create_dir_all(lock.join("shut/deeper")).expect("a full one");
        std::fs::write(lock.join("shut/deeper/file"), "x").expect("a file");
        for folder in ["shut/deeper", "shut", ""] {
            std::fs::set_permissions(lock.join(folder), std::fs::Permissions::from_mode(mode))
                .expect("its mode");
        }
        claude_wrap::no_planted_locks(home);
        assert_eq!(left_in(home), Vec::<String>::new(), "{mode:o}");
    }
}

/// A renewal may let its lock go between purlis finding it and looking in it: that one holds
/// nothing, so what takes its place is let be.
#[test]
fn a_lock_let_go_of_since_it_was_found_holds_nothing() {
    let home = tempfile::tempdir().expect("a folder");
    let lock = home.path().join(".oauth_refresh.lock");
    assert!(!claude_wrap::leftovers::holds_something(&lock), "let go of");

    std::fs::write(&lock, "").expect("a file");
    assert!(
        claude_wrap::leftovers::holds_something(&lock),
        "what cannot be looked in is no renewal's"
    );
}

/// A lock found planted may have been cleared and taken by a renewal before purlis moves it: that
/// one stays.
#[cfg(unix)]
#[test]
fn a_lock_that_took_a_planted_ones_place_stays() {
    let home = tempfile::tempdir().expect("a folder");
    let home = home.path();
    let name = ".oauth_refresh.lock";
    std::fs::write(home.join(name), "planted").expect("a file");
    let found = std::fs::symlink_metadata(home.join(name)).expect("found");
    std::fs::remove_file(home.join(name)).expect("cleared");
    std::fs::create_dir(home.join(name)).expect("a renewal's own");
    claude_wrap::leftovers::taken_out(home, name, &found);
    assert_eq!(left_in(home), [name]);

    std::fs::remove_dir(home.join(name)).expect("let go");
    claude_wrap::leftovers::taken_out(home, name, &found);
    assert_eq!(left_in(home), Vec::<String>::new(), "and none is made");
}

/// **A renewed sign-in that an ended chat left is a sign-in too** (#10438): it goes as a later chat
/// starts, but one of just now, which another chat may be moving into place; and a sign-out leaves
/// none.
#[cfg(unix)]
#[test]
fn what_a_renewal_left_in_passing_goes_at_a_later_start_and_at_a_sign_out() {
    let home = tempfile::tempdir().expect("a folder");
    let home = home.path();
    let left = |name: &str, ago: u64| {
        let at = std::time::SystemTime::now() - std::time::Duration::from_secs(ago);
        std::fs::write(home.join(name), "a sign-in").expect("a file");
        std::fs::File::options()
            .write(true)
            .open(home.join(name))
            .and_then(|file| file.set_modified(at))
            .expect("its time");
    };
    left(".credentials.json", 7200);
    left(".credentials.json.tmp.c52d4150", 7200);
    left(".oauth_refresh.lock.owner.tmp.e20bfb1d", 7200);
    left(".credentials.json.tmp.00000001", 0);
    std::fs::create_dir_all(home.join(".purlis-set-aside-x/b")).expect("one that stayed");

    claude_wrap::no_leftovers(home);
    assert_eq!(
        left_in(home),
        [".credentials.json", ".credentials.json.tmp.00000001"]
    );
    claude_wrap::no_sign_in_left_over(home);
    assert_eq!(left_in(home), [".credentials.json"]);
}

#[test]
fn a_chat_is_readied_by_purlis_before_the_wrap_and_keeps_what_the_file_held() {
    let place = place(FULL, true);
    let home = place.home.join("work");
    std::fs::create_dir_all(home.join("projects/-w")).expect("a folder");
    std::os::unix::fs::symlink("/etc", home.join("projects/-w/planted")).expect("a link");
    std::fs::create_dir_all(home.join(".oauth_refresh.lock/planted")).expect("a planted lock");
    std::fs::write(
        home.join(claude_wrap::STATE_FILE),
        r#"{"oauthAccount":{"emailAddress":"a"},"projects":{"/x":{"allowedTools":[]}}}"#,
    )
    .expect("its state");
    let cwd = place.plane.path();
    claude_wrap::prepare(&wrap_of(&started(&place, &home)), cwd).expect("readied");
    assert!(home.join("todos").is_dir());
    assert!(!home.join("projects/-w/planted").is_symlink());
    assert!(!home.join(".oauth_refresh.lock").exists());
    let state: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(home.join(claude_wrap::STATE_FILE)).expect("it reads"),
    )
    .expect("JSON");
    assert_eq!(state["oauthAccount"]["emailAddress"], "a");
    assert_eq!(state["hasCompletedOnboarding"], true);
    assert_eq!(
        state["projects"]["/x"]["allowedTools"],
        serde_json::json!([])
    );
    let folder = crate::sandbox::real(cwd).display().to_string();
    assert_eq!(state["projects"][&folder]["hasTrustDialogAccepted"], true);
}

#[test]
fn on_a_profile_naming_no_config_folder_the_state_file_is_the_home_s() {
    let place = place(FULL, true);
    let folders = ProfileFolders::of(Harness::ClaudeCode, &[], &place.machine);
    assert_eq!(
        folders.state,
        Some(place.home.join(claude_wrap::STATE_FILE))
    );
    let named = place.home.join("work");
    let env = [("CLAUDE_CONFIG_DIR".to_owned(), named.display().to_string())];
    let folders = ProfileFolders::of(Harness::ClaudeCode, &env, &place.machine);
    assert_eq!(folders.state, Some(named.join(claude_wrap::STATE_FILE)));
    let mut applied = for_start(
        Harness::ClaudeCode,
        place.plane.path(),
        &place.machine,
        &only_landlock,
    )
    .expect("it starts")
    .expect("a sandbox in force");
    applied.on_profile(&ProfileFolders::of(
        Harness::ClaudeCode,
        &[],
        &place.machine,
    ));
    let wrap = wrap_of(&applied);
    claude_wrap::prepare(&wrap, place.plane.path()).expect("readied");
    let state: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(place.home.join(claude_wrap::STATE_FILE)).expect("written"),
    )
    .expect("JSON");
    assert_eq!(state["hasCompletedOnboarding"], true);
    assert!(
        !place
            .home
            .join(".claude")
            .join(claude_wrap::STATE_FILE)
            .exists()
    );
    // And the chat never writes it.
    let profile = profile_of(
        &wrap,
        &crate::sandbox::real(place.plane.path()),
        &place.home.join("tmp"),
        &place.home.join("run/hooks.sock"),
    );
    assert!(!writes(&profile, &place.home.join(claude_wrap::STATE_FILE)));
}

#[test]
fn a_state_file_purlis_cannot_read_is_left_as_it_is() {
    let place = place(FULL, true);
    let home = place.home.join("work");
    std::fs::create_dir_all(&home).expect("a folder");
    std::fs::write(home.join(claude_wrap::STATE_FILE), "not JSON").expect("its state");
    claude_wrap::prepare(&wrap_of(&started(&place, &home)), place.plane.path()).expect("readied");
    assert_eq!(
        std::fs::read_to_string(home.join(claude_wrap::STATE_FILE)).expect("it reads"),
        "not JSON"
    );
}

#[test]
fn a_wrapped_chat_is_told_as_one() {
    let wrapped = |name: &str| (name == crate::hookwire::WRAPPED_ENV).then(|| "1".to_owned());
    assert!(crate::sandbox::wrapped_whole_in(&wrapped));
    assert!(!crate::sandbox::wrapped_whole_in(&|_| None));
    let harness_hook = |name: &str| match name {
        crate::hookwire::SANDBOXED_ENV | crate::hookwire::WRAPPED_ENV => Some("1".to_owned()),
        crate::hookwire::HARNESS_ENV => Some("claude-code".to_owned()),
        _ => None,
    };
    assert!(crate::sandbox::writes_are_sandboxed_in(
        &harness_hook,
        crate::sandbox::Started::ByTheHarness
    ));
}

/// #3084: a runner's chat reaches the project's skills by its desktop's word, which the runner's
/// own flag does not say, so a runner holds the project's skill folders from every chat (SK-9):
/// a chat's write of one is never the file itself. A machine that is no runner holds them by its
/// own flag. Seen red: the runner held them by its own flag alone.
#[test]
fn a_runner_holds_the_projects_skill_folders_whatever_its_own_flag_says() {
    let held = |place: &Place| {
        let root = crate::sandbox::real(place.plane.path());
        let skills = crate::sandbox::skills_held(&root);
        assert!(!skills.is_empty(), "the project has skill folders to hold");
        let denied = crate::sandbox::Denied::of(&root, &place.machine);
        skills
            .iter()
            .all(|one| denied.paths.iter().any(|denial| denial.path == one.path))
    };
    assert!(held(&place(FLOOR, true)), "a runner holds them");
    if !crate::skills::reach_chats_here(&crate::sandbox::real(place(FLOOR, false).plane.path())) {
        assert!(!held(&place(FLOOR, false)), "by its own flag, which is off");
    }
}

/// #5675: a Claude Code chat's own temporary folder is made where Claude Code roots its
/// sandbox's `$TMPDIR` in it, `<folder>/claude-<uid>` within 44 bytes, and not in macOS's long
/// `/var/folders/…/T`, past which Claude Code falls back to the `/tmp/claude-<uid>` every chat
/// shares.
#[test]
fn a_claude_code_chats_own_temporary_folder_is_made_where_claude_code_roots_its_tmpdir() {
    let mac = Path::new("/var/folders/wl/hs3pdt2j0t9gyc_l73py38l80000gp/T/");
    assert_eq!(claude_wrap::tmp_base(mac, 501), PathBuf::from("/tmp"));
    assert_eq!(
        claude_wrap::tmp_base(Path::new("/tmp"), 1001),
        PathBuf::from("/tmp")
    );
    assert_eq!(
        claude_wrap::tmp_base(Path::new("/run/t"), 1001),
        PathBuf::from("/run/t"),
        "a short temporary folder of the system's is kept"
    );
    // Made where it can be: in `/tmp`, or, where that is refused, in the system's own.
    let own = claude_wrap::own_tmp().expect("a folder of its own");
    assert!(own.path().is_dir());
    let uid = rustix::process::getuid().as_raw();
    let rooted = own.path().join(format!("claude-{uid}"));
    let base = claude_wrap::tmp_base(&std::env::temp_dir(), uid);
    assert!(
        own.path().parent() != Some(base.as_path())
            || rooted.as_os_str().len() <= claude_wrap::ROOTED_TMP_MAX,
        "{rooted:?} is past what Claude Code roots its sandbox's $TMPDIR in"
    );
}

/// A state file holding a computer-use choice a keep takes out, with its lock's folder.
fn a_state_file_to_keep(dir: &Path) -> (PathBuf, PathBuf, String) {
    let state = dir.join(claude_wrap::STATE_FILE);
    let planted = r#"{"computerUseChoices":{"org-1:account-1":"on"},"numStartups":4}"#;
    std::fs::write(&state, planted).expect("its state");
    (
        state.clone(),
        claude_wrap::state_lock_of(&state),
        planted.to_owned(),
    )
}

/// **A keep fails in words, and leaves the state file as it was, while Claude Code keeps its
/// lock on it past the wait** (#7947): the lock is Claude Code's, so it stays.
#[test]
fn a_keep_fails_in_words_while_claude_code_holds_the_state_files_lock() {
    let dir = tempfile::tempdir().expect("a folder");
    let (state, lock, planted) = a_state_file_to_keep(dir.path());
    std::fs::create_dir(&lock).expect("Claude Code's lock");

    let kept =
        claude_wrap::keep_mcp_servers_within(&state, None, std::time::Duration::from_millis(200));

    let why = kept.expect_err("the keep fails");
    assert!(why.contains("stayed locked for 0.2 s"), "{why}");
    assert!(why.contains("Keep the profile again"), "{why}");
    assert_eq!(std::fs::read_to_string(&state).expect("it reads"), planted);
    assert!(lock.is_dir(), "Claude Code's lock stays");
}

/// **A lock no one has touched for the stale mark is taken over** (#7947), as Claude Code's
/// `proper-lockfile` takes it over: it was left by a Claude Code that stopped, and would otherwise
/// fail every keep.
#[test]
fn a_keep_takes_over_a_stale_lock_on_the_state_file() {
    let dir = tempfile::tempdir().expect("a folder");
    let (state, lock, _) = a_state_file_to_keep(dir.path());
    std::fs::create_dir(&lock).expect("a lock left behind");
    let long_ago = std::time::SystemTime::now()
        - claude_wrap::STATE_LOCK_STALE
        - std::time::Duration::from_secs(5);
    std::fs::File::open(&lock)
        .and_then(|folder| folder.set_modified(long_ago))
        .expect("the lock is old");

    claude_wrap::keep_mcp_servers_within(&state, None, std::time::Duration::from_millis(200))
        .expect("the keep takes the lock over");

    assert_eq!(
        std::fs::read_to_string(&state).expect("it reads"),
        r#"{"numStartups":4}"#
    );
    assert!(!lock.exists(), "the keep let go of the lock it took over");
}

/// **Readying a chat waits for the lock on the state file too** (#7947), so a keep, or a Claude
/// Code saving the file outside the wrap, and the chat's start never undo each other: a save made
/// under the lock while the chat is readied stays beside its trust mark.
#[test]
fn readying_a_chat_waits_for_the_state_files_lock_and_loses_no_update() {
    let place = place(FULL, true);
    let home = place.home.join("work");
    std::fs::create_dir_all(&home).expect("a folder");
    let state = home.join(claude_wrap::STATE_FILE);
    std::fs::write(&state, r#"{"numStartups":4}"#).expect("its state");
    let lock = claude_wrap::state_lock_of(&state);
    std::fs::create_dir(&lock).expect("the lock, held");
    let wrap = wrap_of(&started(&place, &home));

    std::thread::scope(|scope| {
        let readying = scope.spawn(|| claude_wrap::prepare(&wrap, place.plane.path()));
        std::thread::sleep(std::time::Duration::from_millis(400));
        assert!(
            !readying.is_finished(),
            "readying waits while the lock is held"
        );
        std::fs::write(&state, r#"{"numStartups":5}"#).expect("a save under the lock");
        std::fs::remove_dir(&lock).expect("the lock, let go");
    });

    let doc: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&state).expect("it reads")).expect("JSON");
    assert_eq!(doc["numStartups"], 5, "{doc}");
    assert_eq!(doc["hasCompletedOnboarding"], true, "{doc}");
    assert!(!lock.exists(), "readying let go of the lock");
}

/// **A lock its holder left as it stopped is waited out within one wait** (#7947), however
/// lately it was left: Claude Code 2.1.332 sometimes exits with its lock still there, and the
/// next chat's start must not give up before the lock is stale. Here it was left 6 s ago, so it
/// turns stale in 4 s, inside the wait.
#[test]
fn a_lock_left_by_a_holder_that_stopped_is_waited_out_and_taken_over() {
    let dir = tempfile::tempdir().expect("a folder");
    let (state, lock, _) = a_state_file_to_keep(dir.path());
    std::fs::create_dir(&lock).expect("a lock left behind");
    let lately = std::time::SystemTime::now() - std::time::Duration::from_secs(6);
    std::fs::File::open(&lock)
        .and_then(|folder| folder.set_modified(lately))
        .expect("the lock was left lately");

    claude_wrap::keep_mcp_servers(&state, None).expect("the keep waits the lock out");

    assert_eq!(
        std::fs::read_to_string(&state).expect("it reads"),
        r#"{"numStartups":4}"#
    );
    assert!(!lock.exists(), "the keep let go of the lock it took over");
}

/// `path` last touched past the stale mark, as a lock its holder left long ago.
fn left_long_ago(path: &Path) {
    let long_ago = std::time::SystemTime::now()
        - claude_wrap::STATE_LOCK_STALE
        - std::time::Duration::from_secs(5);
    std::fs::File::open(path)
        .and_then(|found| found.set_modified(long_ago))
        .expect("it is old");
}

/// **A stale lock purlis cannot take out fails the keep within its wait, in words** (#7947):
/// a `<state>.lock` that is a file, not a folder, is never Claude Code's lock and never goes,
/// and the keep says why rather than trying again for ever.
#[test]
fn a_stale_lock_that_cannot_be_taken_out_fails_the_keep_within_its_wait() {
    let dir = tempfile::tempdir().expect("a folder");
    let (state, lock, planted) = a_state_file_to_keep(dir.path());
    std::fs::write(&lock, "").expect("a file where the lock goes");
    left_long_ago(&lock);

    let (told, kept) = std::sync::mpsc::channel();
    let keeping = state.clone();
    std::thread::spawn(move || {
        let _ = told.send(claude_wrap::keep_mcp_servers_within(
            &keeping,
            None,
            std::time::Duration::from_millis(200),
        ));
    });
    let kept = kept
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("the keep ends within its wait");

    let why = kept.expect_err("the keep fails");
    assert!(why.contains("could not be taken out"), "{why}");
    assert!(
        why.ends_with(&format!(
            "Remove {}, then keep the profile again",
            lock.display()
        )),
        "{why}"
    );
    assert_eq!(std::fs::read_to_string(&state).expect("it reads"), planted);
}

/// **A second purlis taker waits for the first, even once the first's lock looks stale**
/// (#7947): purlis never touches the lock it holds, so two keeps or chat starts on one profile
/// that both found it old would otherwise each take it, and one undo the other's write.
#[test]
fn a_second_purlis_taker_never_takes_over_the_lock_purlis_holds() {
    let dir = tempfile::tempdir().expect("a folder");
    let (state, lock, _) = a_state_file_to_keep(dir.path());
    let first = claude_wrap::StateLock::take(&state, std::time::Duration::from_millis(200))
        .expect("the first takes it");
    left_long_ago(&lock);

    let second = std::thread::scope(|scope| {
        scope
            .spawn(|| claude_wrap::StateLock::take(&state, std::time::Duration::from_millis(300)))
            .join()
            .expect("it ends")
    });

    let why = second
        .err()
        .expect("the second waits for the first, past its wait")
        .why;
    assert!(why.contains("stayed locked for 0.3 s"), "{why}");
    assert!(lock.is_dir(), "the first's lock stays");
    drop(first);
}

/// **purlis lets go only of a lock that is still its own** (#7947): where a taker found it stale
/// and made its own in its place, the new holder's lock stays as purlis lets go.
#[test]
fn letting_go_leaves_a_lock_another_holder_made_in_its_place() {
    let dir = tempfile::tempdir().expect("a folder");
    let (state, lock, _) = a_state_file_to_keep(dir.path());
    let held = claude_wrap::StateLock::take(&state, std::time::Duration::from_millis(200))
        .expect("purlis takes it");
    std::fs::remove_dir(&lock).expect("taken over as stale");
    // A folder between, so the new lock is not given the old one's number again.
    std::fs::create_dir(dir.path().join("between")).expect("a folder between");
    std::thread::sleep(std::time::Duration::from_millis(20));
    std::fs::create_dir(&lock).expect("the new holder's lock");

    drop(held);

    assert!(lock.is_dir(), "the new holder's lock stays");
}

/// **A chat whose state file purlis cannot lock is not started, in words** (#7947): without its
/// trust and onboarding marks Claude Code would stop at its first-run questions, so the start
/// says why and what to do instead.
#[test]
fn a_chat_purlis_cannot_ready_under_the_state_files_lock_is_refused_in_words() {
    let place = place(FULL, true);
    let home = place.home.join("work");
    std::fs::create_dir_all(&home).expect("a folder");
    let state = home.join(claude_wrap::STATE_FILE);
    std::fs::write(&state, r#"{"numStartups":4}"#).expect("its state");
    std::fs::create_dir(claude_wrap::purlis_lock_of(&state)).expect("a folder where it goes");
    let wrap = wrap_of(&started(&place, &home));

    let readied = claude_wrap::prepare(&wrap, place.plane.path());

    let why = readied.expect_err("the start is refused");
    assert!(why.starts_with("purlis did not start the chat: "), "{why}");
    assert!(
        why.ends_with(&format!(
            "Remove {}, then start the chat again.",
            claude_wrap::purlis_lock_of(&state).display()
        )),
        "{why}"
    );
    assert_eq!(
        std::fs::read_to_string(&state).expect("it reads"),
        r#"{"numStartups":4}"#
    );
}

/// **A chat whose state file stays locked past the wait is not started, in words** (#7947), and
/// is told to start again in a few seconds: here another purlis taker holds the lock.
#[test]
fn a_chat_whose_state_file_stays_locked_is_refused_in_words() {
    let place = place(FULL, true);
    let home = place.home.join("work");
    std::fs::create_dir_all(&home).expect("a folder");
    let state = home.join(claude_wrap::STATE_FILE);
    std::fs::write(&state, r#"{"numStartups":4}"#).expect("its state");
    let held = claude_wrap::StateLock::take(&state, std::time::Duration::from_millis(200))
        .expect("another taker holds it");
    let wrap = wrap_of(&started(&place, &home));

    let readied = claude_wrap::prepare_within(
        &wrap,
        place.plane.path(),
        std::time::Duration::from_millis(200),
    );

    let why = readied.expect_err("the start is refused");
    assert_eq!(
        why,
        format!(
            "purlis did not start the chat: {} stayed locked for 0.2 s, so it could not mark the \
             chat's folder trusted in Claude Code's state file. Start the chat again in a few \
             seconds.",
            state.display()
        )
    );
    assert_eq!(
        std::fs::read_to_string(&state).expect("it reads"),
        r#"{"numStartups":4}"#
    );
    drop(held);
}

/// **purlis's own lock file is opened as the crate's other lock files are, never through a
/// link** (#7947), and a keep that finds one there says which path to remove.
#[test]
fn purlis_s_own_lock_file_is_never_opened_through_a_link() {
    let dir = tempfile::tempdir().expect("a folder");
    let (state, lock, planted) = a_state_file_to_keep(dir.path());
    let ours = claude_wrap::purlis_lock_of(&state);
    let elsewhere = dir.path().join("elsewhere");
    std::os::unix::fs::symlink(&elsewhere, &ours).expect("a link");

    let kept =
        claude_wrap::keep_mcp_servers_within(&state, None, std::time::Duration::from_millis(200));

    let why = kept.expect_err("the keep fails");
    assert!(
        why.ends_with(&format!(
            "Remove {}, then keep the profile again",
            ours.display()
        )),
        "{why}"
    );
    assert!(!elsewhere.exists(), "nothing is made through the link");
    assert_eq!(std::fs::read_to_string(&state).expect("it reads"), planted);
    assert!(!lock.exists());
}

/// A Claude Code profile purlis made, whose config folder is `config`.
fn a_made_profile_in(config: &Path) -> crate::profiles::Profile {
    let record = crate::profilestore::MachineProfile {
        name: "work".to_owned(),
        harness: "claude".to_owned(),
        title: "work".to_owned(),
        folders: crate::profilestore::Folders {
            config: config.to_path_buf(),
            data: None,
        },
        adopted: None,
        imported: None,
        sign_in: None,
        pinned: None,
        sandbox_only: false,
        kept_for: None,
        rest: Default::default(),
    };
    crate::profiles::of_record(&record).expect("a made profile runs")
}

/// **A chat started right after a keep does not wait for the stale mark** (#8057). After each
/// keep the runner asks Claude Code's `auth status` whether the profile is signed in, and Claude
/// Code 2.1.332 leaves its lock on the state file behind as that check saves its first-run marks.
/// The chat started next then waited up to [`claude_wrap::STATE_LOCK_STALE`] for that lock to
/// turn stale. The check runs under the lock purlis holds, so it makes none to leave.
#[test]
fn a_chat_started_right_after_a_keep_does_not_wait_for_the_stale_mark() {
    let place = place(FULL, true);
    let home = place.home.join("work");
    std::fs::create_dir_all(&home).expect("a folder");
    let state = home.join(claude_wrap::STATE_FILE);
    let servers = serde_json::json!({"docs": {"command": "npx"}});
    claude_wrap::keep_mcp_servers(&state, Some(&servers)).expect("kept");
    let profile = a_made_profile_in(&home);
    assert_eq!(
        crate::profilestore::sign_in::standing(&profile, &stand_in::ClaudeCodesAuthStatus(0)),
        crate::profilestore::sign_in::Standing::SignedIn
    );
    let wrap = wrap_of(&started(&place, &home));

    let started_at = std::time::Instant::now();
    claude_wrap::prepare(&wrap, place.plane.path()).expect("the chat is readied");

    let waited = started_at.elapsed();
    assert!(
        waited < std::time::Duration::from_secs(2),
        "the chat waited {waited:?} for a lock the check left"
    );
    assert!(
        !claude_wrap::state_lock_of(&state).exists(),
        "no lock stays"
    );
    let doc: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&state).expect("it reads")).expect("JSON");
    assert_eq!(doc["migrationVersion"], 15, "the check's save stays: {doc}");
    assert_eq!(doc["hasCompletedOnboarding"], true, "{doc}");
}

/// **A sign-in check whose state file another holds past its wait is asked all the same**
/// (#8057), without the lock, once [`CHECK_LOCK_WAIT`](crate::profilestore::sign_in::CHECK_LOCK_WAIT)
/// is over: a check never stops on a lock, and the other holder's lock stays.
#[test]
fn a_sign_in_check_is_asked_all_the_same_while_another_holds_the_lock() {
    let dir = tempfile::tempdir().expect("a folder");
    let home = dir.path().join("work");
    std::fs::create_dir_all(&home).expect("a folder");
    let state = home.join(claude_wrap::STATE_FILE);
    std::fs::write(&state, r#"{"numStartups":4}"#).expect("its state");
    let lock = claude_wrap::state_lock_of(&state);
    std::fs::create_dir(&lock).expect("another's lock, fresh");
    let profile = a_made_profile_in(&home);

    let asked_at = std::time::Instant::now();
    let said =
        crate::profilestore::sign_in::standing(&profile, &stand_in::ClaudeCodesAuthStatus(0));

    assert_eq!(said, crate::profilestore::sign_in::Standing::SignedIn);
    let waited = asked_at.elapsed();
    assert!(
        waited < crate::profilestore::sign_in::CHECK_LOCK_WAIT * 2,
        "the check waited {waited:?} for the lock"
    );
    assert!(lock.is_dir(), "the other holder's lock stays");
}

/// **A sign-in check that says signed out, holding the lock, leaves no lock either** (#8057):
/// Claude Code's `auth status` exits 1 on a profile with no sign-in, and saves its first-run
/// marks all the same.
#[test]
fn a_check_that_says_signed_out_under_the_lock_leaves_no_lock() {
    let dir = tempfile::tempdir().expect("a folder");
    let home = dir.path().join("work");
    std::fs::create_dir_all(&home).expect("a folder");
    let state = home.join(claude_wrap::STATE_FILE);
    std::fs::write(&state, r#"{"mcpServers":{}}"#).expect("its state, as a keep leaves it");
    let profile = a_made_profile_in(&home);

    let said =
        crate::profilestore::sign_in::standing(&profile, &stand_in::ClaudeCodesAuthStatus(1));

    assert_eq!(said, crate::profilestore::sign_in::Standing::SignedOut);
    assert!(
        !claude_wrap::state_lock_of(&state).exists(),
        "no lock stays"
    );
    let doc: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&state).expect("it reads")).expect("JSON");
    assert_eq!(doc["migrationVersion"], 15, "the check's save stays: {doc}");
}
