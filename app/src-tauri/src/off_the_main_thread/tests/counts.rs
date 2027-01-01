// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The core's spawn-count gate** (#7892, FS-G2): what each read the window makes when a project
//! comes in front costs in programs started, held to its class ([`Class`]) by count, never by
//! the clock.
//!
//! - **Asked as the command's own body runs**: each read is its command's function, driven to
//!   its answer on this thread, so the counting scope it opens ([`counting::counted`]) is the
//!   one the door carries to the blocking thread ([`crate::answer`]). Tauri's invoke
//!   would run the body on a runtime thread the scope never reaches.
//! - **Starts and warm**: cold is the first ask of a project the app has just opened, once what
//!   the open reads on threads of its own has been read ([`app_holding`]); warm is the
//!   same ask again at once, with whatever the first kept. **The warm column runs with git's
//!   config-listing cache off** (`purlis_core::worktree::git`'s `listing`): a scope that counts
//!   neither keeps a listing nor is handed one, since whether one is kept turns on the clock, so
//!   warm counts every listing again and is no lower than the app's own second ask.
//! - **Per fixture**: a project whose sandbox is on, with a local settings file beside its
//!   manifest, which makes the sandbox's state ask git (`sandbox on`); and one whose committed
//!   manifest turns the sandbox off for the team, which makes it read git's history
//!   (`team off committed`).
//! - **What a process asks once is asked before the count**: each read is asked first of a
//!   project of its own, uncounted ([`primed`]), so no count depends on which test ran first.

use std::path::Path;

use purlis_core::forklock::counting::{self, Tally};
use tauri::Manager;
use tauri::test::{MockRuntime, mock_builder};

use crate::off_the_main_thread::{ANSWER_CLASSES, Class, answer_class};
use crate::planes::{PlaneId, Planes};

/// A project the ceilings are recorded on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fixture {
    SandboxOn,
    TeamOffCommitted,
}

const FIXTURES: [Fixture; 2] = [Fixture::SandboxOn, Fixture::TeamOffCommitted];

impl Fixture {
    fn made(self) -> tempfile::TempDir {
        match self {
            Self::SandboxOn => super::costs::a_project(),
            Self::TeamOffCommitted => team_off_committed(),
        }
    }
}

/// A git repository whose one commit's manifest turns the sandbox off for the team, with a
/// workspace and a persona.
fn team_off_committed() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("a temp dir");
    let root = dir.path();
    std::fs::write(
        root.join("charter.toml"),
        "schema = 1\n\n[sandbox]\nmode = \"off\"\n",
    )
    .expect("charter.toml");
    std::fs::create_dir_all(root.join("workspaces/alpha")).expect("alpha");
    std::fs::write(root.join("workspaces/alpha/workspace.md"), "# alpha\n").expect("its md");
    std::fs::create_dir_all(root.join("personas/scribe")).expect("a persona");
    std::fs::write(
        root.join("personas/scribe/persona.md"),
        "---\nname: scribe\ndelegate_when: writing\n---\n# scribe\n",
    )
    .expect("its md");
    for args in [
        &["init", "--quiet", "--initial-branch=main"][..],
        &["add", "--all"],
        &["commit", "--quiet", "--message", "Turn the sandbox off"],
    ] {
        let mut git = std::process::Command::new("git");
        git.current_dir(root)
            .args([
                "-c",
                "user.name=Team",
                "-c",
                "user.email=team@example.com",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .env("GIT_CONFIG_NOSYSTEM", "1");
        let done = purlis_core::forklock::output(&mut git).expect("git runs");
        assert!(done.status.success(), "git {args:?}: {done:?}");
    }
    dir
}

/// The app on Tauri's mock runtime, holding the project at `root`, **with what its open reads
/// on a thread of its own already read**: the prerequisites' first evaluation (ADR 0130 §2),
/// which reads a committed off's history and keeps it by the folder (#7901). Left to run
/// beside the count, whichever of it and the first ask reads first starts git, so a cold count
/// was 3 or 0 by which won (#8087's e2e job, 2026-11-29). Waited for here, the first ask is
/// always the one after it, as in the window, which asks once the project has opened.
fn app_holding(root: &Path) -> (tauri::App<MockRuntime>, PlaneId) {
    let planes = Planes::telling(std::sync::Arc::new(|_| {}), crate::Shipped::default(), None);
    let plane = planes.open(root);
    // Evaluated here where the open's has not finished: an evaluation under way is waited for,
    // and one that comes after this reads what this one kept.
    // Of the root the plane holds, as its open and its asks read it, not `root` as given
    // (on macOS, `/private/tmp` for `/tmp`).
    let held = planes.held(&plane).expect("held");
    held.prerequisites().current(held.root());
    let app = mock_builder()
        .manage(planes)
        .manage(crate::mergewatch::tests::for_a_test())
        .build(tauri_context!(test = true))
        .expect("the app builds");
    (app, plane)
}

/// `asked` driven to its answer on this thread, counted.
fn counted<T>(asked: impl Future<Output = Result<T, String>>) -> Tally {
    counting::counted(|| tauri::async_runtime::block_on(asked)).1
}

/// `pool_setup_standing` as [`MEASURED`] asks it: pool `builds`, of a config home of the
/// test's own, which keeps no pool (#8972). The command's own home is this machine's, outside
/// the test fence, and a fenced build's door caught the fence's panic on each ask.
async fn pool_setup_standing_asked() -> Result<crate::poolsetuptab::PoolSetupStanding, String> {
    #[cfg(unix)]
    {
        let home = tempfile::tempdir().expect("a config home");
        let config = home.path().to_path_buf();
        crate::answer(
            "pool_setup_standing",
            "reading where a pool's link stands",
            move || crate::poolsetuptab::standing_under(&config, "builds"),
        )
        .await
    }
    #[cfg(not(unix))]
    {
        crate::poolsetuptab::pool_setup_standing("builds".to_owned()).await
    }
}

/// `act` on a mark the project `plane` does not have, as the main window asks it by `command`.
async fn set_aside_act(
    app: &tauri::AppHandle<MockRuntime>,
    plane: &PlaneId,
    command: &'static str,
    act: crate::setaside::SetAsideAct,
) -> Result<crate::foldersapply::Accepted, String> {
    let named = ("alpha".to_owned(), ulid::Ulid::nil().to_string());
    let doing = act.doing();
    let hand = crate::setaside::handed(
        &app.state::<Planes>(),
        crate::windows::MAIN,
        plane,
        named,
        act,
    )?;
    crate::answer(command, doing, hand).await
}

/// A clone of `acme/api` on GitHub in workspace `alpha` of the project the app holds as
/// `plane`, made once and uncounted, for `work_model` to name by its `origin`.
fn a_clone_in_alpha(app: &tauri::AppHandle<MockRuntime>, plane: &PlaneId) -> std::path::PathBuf {
    let root = app
        .state::<Planes>()
        .held(plane)
        .expect("held")
        .root()
        .to_path_buf();
    let clone = root.join("workspaces/alpha/api");
    if !clone.join(".git").exists() {
        std::fs::create_dir_all(&clone).expect("the clone's folder");
        for args in [
            &["init", "--quiet", "--initial-branch=main"][..],
            &["remote", "add", "origin", "https://github.com/acme/api.git"],
        ] {
            let mut git = std::process::Command::new("git");
            git.current_dir(&clone)
                .args(args)
                .env("GIT_CONFIG_NOSYSTEM", "1");
            let done = purlis_core::forklock::output(&mut git).expect("git runs");
            assert!(done.status.success(), "git {args:?}: {done:?}");
        }
    }
    root
}

/// `work_model` as [`MEASURED`] asks it, of workspace `alpha` of the project at `root`, with an
/// empty item cache of the test's own: the command's own cache is this machine's, outside the
/// test fence, as `pool_setup_standing`'s home is.
async fn work_model_asked(root: std::path::PathBuf) -> Result<crate::workmodel::WorkModel, String> {
    let cache = tempfile::tempdir().expect("an item cache");
    crate::answer("work_model", "reading the workspace's work", move || {
        let cache = purlis_core::work::cache::ItemCache::at(cache.path());
        crate::workmodel::answer(&root, "alpha", Some(&cache), &[])
    })
    .await
}

/// One read, asked of the project `plane` the app `app` holds, and what it cost.
type Ask = fn(&tauri::AppHandle<MockRuntime>, &PlaneId) -> Tally;

/// The reads the window makes as a project comes in front, each as its command asks it. A
/// chat-keyed one names chat 1, which is not open: it measures what the command reads before it
/// looks for the chat. `chat_usage` and `finished_turns` answer such a chat before the door, so
/// they wait, `Unmeasured`, for a fixture with a chat on the board. `chats_on_older_sandbox` and
/// `chats_level_why` ask git for each open chat, and these fixtures open none, so a count here
/// would be the loop not running: they wait, `Unmeasured`, for a fixture with an open sandboxed
/// chat.
const MEASURED: &[(&str, Ask)] = &[
    ("sandbox_state", |app, plane| {
        counted(crate::sandboxing::sandbox_state(app.state(), plane.clone()))
    }),
    ("persona_grants_held", |app, plane| {
        counted(crate::sandboxing::persona_grants_held(
            app.state(),
            plane.clone(),
            1,
        ))
    }),
    ("sandbox_network", |app, plane| {
        counted(crate::network::sandbox_network(app.state(), plane.clone()))
    }),
    ("chat_network", |app, plane| {
        counted(crate::network::chat_network(app.state(), plane.clone(), 1))
    }),
    ("sandbox_kept_blocked", |app, plane| {
        counted(crate::network::sandbox_kept_blocked(
            app.state(),
            plane.clone(),
        ))
    }),
    ("dispatch_grants_needed", |app, plane| {
        counted(crate::dispatchgrants::dispatch_grants_needed(
            app.state(),
            plane.clone(),
            1,
        ))
    }),
    ("dispatch_standing", |app, plane| {
        counted(crate::dispatchgrants::dispatch_standing(
            app.state(),
            plane.clone(),
        ))
    }),
    ("dispatch_away", |app, plane| {
        counted(crate::dispatchaway::dispatch_away(
            app.state(),
            plane.clone(),
        ))
    }),
    ("grantable_folders", |app, plane| {
        counted(crate::sandboxing::grantable_folders(
            app.state(),
            plane.clone(),
        ))
    }),
    ("project_harness_declarations", |app, plane| {
        counted(crate::harnessdecls::project_harness_declarations(
            app.state(),
            plane.clone(),
        ))
    }),
    ("project_read_only", |app, plane| {
        counted(crate::readonly::project_read_only(
            app.state(),
            plane.clone(),
        ))
    }),
    ("plane_pins", |app, plane| {
        counted(crate::plane_pins(app.state(), plane.clone()))
    }),
    ("plane_pin", |app, plane| {
        counted(crate::pin::plane_pin(app.state(), plane.clone()))
    }),
    ("session_record", |app, plane| {
        counted(crate::session_record(
            app.state(),
            plane.clone(),
            "sessions/20261002-090000-record.md".to_owned(),
        ))
    }),
    ("chat_work_item", |app, plane| {
        counted(crate::worklinks::chat_work_item(
            app.state(),
            plane.clone(),
            1,
        ))
    }),
    // Read from the links the window keeps and the pools' file: no pool here, so refused, and
    // nothing started either way.
    ("pool_setup_standing", |_, _| {
        counted(pool_setup_standing_asked())
    }),
    ("tasks_sharing_a_folder", |app, plane| {
        counted(crate::taskchanges::tasks_sharing_a_folder(
            app.state(),
            plane.clone(),
            1,
        ))
    }),
    ("task_folder_shared", |app, plane| {
        counted(crate::taskchanges::task_folder_shared(
            app.state(),
            plane.clone(),
            1,
            Some("alpha".to_owned()),
        ))
    }),
    ("opened_chats", |app, plane| {
        counted(crate::opened_chats(app.state(), plane.clone()))
    }),
    ("asks_waiting", |app, plane| {
        counted(crate::asking::asks_waiting(app.state(), plane.clone()))
    }),
    ("chats_plane_updated", |app, plane| {
        counted(crate::chats_plane_updated(app.state(), plane.clone()))
    }),
    ("plane_sidebar", |app, plane| {
        counted(crate::plane_sidebar(app.state(), plane.clone()))
    }),
    // A project held with no sweeper here: the model of nothing heard. Its reads with a sweeper
    // are [`the_repos_reads_start_no_process`]'s.
    ("repos_model", |app, plane| {
        counted(crate::reposmodel::tests::answer(
            &app.state(),
            &crate::reposevents::Viewers::default(),
            crate::windows::MAIN,
            plane,
        ))
    }),
    // Why a folder was kept (F2.1), of a row of the model of nothing heard: no row, so nothing
    // is read again. A row's, with a sweeper, is [`the_repos_reads_start_no_process`]'s.
    ("folder_why_kept", |app, plane| {
        counted(crate::reposmodel::folder_why_kept(
            app.state(),
            plane.clone(),
            "alpha".to_owned(),
            "no-such-row".to_owned(),
        ))
    }),
    // The lists a person says yes to (F2.2), of the model of nothing heard. A project's, with a
    // sweeper, are [`the_repos_reads_start_no_process`]'s.
    ("folders_preview", |app, plane| {
        counted(crate::reposmodel::folders_preview(
            app.state(),
            plane.clone(),
            "alpha".to_owned(),
            purlis_core::reposmodel::ConfirmAction::Remove,
            vec!["no-such-row".to_owned()],
        ))
    }),
    ("proposal_preview", |app, plane| {
        counted(crate::reposmodel::proposal_preview(
            app.state(),
            plane.clone(),
        ))
    }),
    // The yes to one (F2.2), handed to no sweeper: the act itself runs on the sweeper's thread.
    ("folders_apply", |app, plane| {
        counted(crate::foldersapply::tests::hand(
            &app.state(),
            plane,
            purlis_core::reposmodel::ConfirmList::default(),
        ))
    }),
    // What the person does with a set-aside folder (M4), of a mark the project does not have. The
    // acts run on the sweeper's thread; the question reads the walk kept of the folder.
    ("folder_put_back", |app, plane| {
        counted(set_aside_act(
            app,
            plane,
            "folder_put_back",
            crate::setaside::SetAsideAct::PutBack,
        ))
    }),
    ("set_aside_delete", |app, plane| {
        let act = crate::setaside::SetAsideAct::Delete {
            seen: String::new(),
        };
        counted(set_aside_act(app, plane, "set_aside_delete", act))
    }),
    ("set_aside_delete_question", |app, plane| {
        counted(crate::setaside::set_aside_delete_question(
            app.state(),
            plane.clone(),
            "alpha".to_owned(),
            ulid::Ulid::nil().to_string(),
        ))
    }),
    // The person's start of a task that waits for disk (D5): the cut and the start are on a thread of
    // their own, and here none waits.
    ("task_start_anyway", |app, plane| {
        counted(crate::startanyway::task_start_anyway(
            app.state(),
            plane.clone(),
            7,
        ))
    }),
    // The Work model of `alpha` (W5), with one clone made before the count: it asks git for
    // the clone's `origin`.
    ("work_model", |app, plane| {
        let root = a_clone_in_alpha(app, plane);
        counted(work_model_asked(root))
    }),
    // The window's focus, told to the merge watches (C2): it reads nothing of the project.
    ("merge_watch_focus", |app, _| {
        counted(crate::mergewatch::merge_watch_focus(
            app.state(),
            crate::mergewatch::MergeFocus::Workspace,
        ))
    }),
];

/// **Each Git-class read's ceiling**: the programs it starts, cold and warm, on each fixture
/// (`[sandbox on, team off committed]`). Recorded on 2026-11-27 (#7892). **Each is an exact
/// count, not a bound**: the gate fails on fewer as on more, so a change that lowers one lowers
/// it here, and one that raises one says why in its pull request. Warm is counted with the
/// config-listing cache off ([module docs](self)).
const CEILINGS: &[(&str, [Starts; 2])] = &[
    // The sandbox's state (#7900, FS-C1a): one git ask (at most 2 program starts) whether the
    // local file is ignored, which is one `git status` and the hardened runner's listing of the
    // folder's config before it (a listing is never kept where a count is taken; in the product a
    // kept one makes a later ask 1 start); a committed off reads the manifest's history once
    // (#7901, FS-C1b: `git show`, `log` and `show` of the commit it arrived in), kept by the
    // content ids it was read from, so the team's off and the level it bounds read it no more,
    // and nor does the next ask while they are unchanged. The project's open reads it first,
    // in its prerequisites' evaluation ([`app_holding`]), so no ask here starts it: its three
    // starts are [`ALLOWED_LEVELS`]' cold, where no app opened the project.
    (
        "sandbox_state",
        [Starts { cold: 2, warm: 2 }, Starts { cold: 0, warm: 0 }],
    ),
    (
        "sandbox_network",
        [Starts { cold: 2, warm: 2 }, Starts { cold: 0, warm: 0 }],
    ),
    // The project's committed policy at `HEAD` (#8068, FS-C1c): read in this process in a
    // repository, where git was asked for `HEAD` and the file before (2 starts); the sandbox-on
    // project is no repository, which git is still asked.
    (
        "dispatch_away",
        [Starts { cold: 3, warm: 3 }, Starts { cold: 0, warm: 0 }],
    ),
    // The Work model (W5): 3 starts for each clone of the workspace, one here, to name the repo
    // it is of (`Repo::of_clone`): the hardened runner's `rev-parse --git-dir` and listing of the
    // clone's config, then `remote get-url origin`. The cache and the link logs are read as
    // files. Recorded 2026-12-10.
    (
        "work_model",
        [Starts { cold: 3, warm: 3 }, Starts { cold: 3, warm: 3 }],
    ),
];

/// **The programs [`purlis_core::sandbox::team::allowed_levels`] starts in the app**, cold and
/// warm, on each fixture (`[sandbox on, team off committed]`), as exact as [`CEILINGS`] (#8068,
/// FS-C1c). In the app it reads the committed manifest at `HEAD`
/// ([`purlis_core::enforcement::in_force`]) in this process, so a repository's starts none for it:
/// a committed off reads the manifest's history once, kept as `sandbox_state`'s is (#7901,
/// FS-C1b). The sandbox-on project is no repository: git is asked once whether it is one
/// (`rev-parse`), and once more, with the config listing before it, whether the local file is
/// ignored.
const ALLOWED_LEVELS: [Starts; 2] = [Starts { cold: 3, warm: 3 }, Starts { cold: 3, warm: 0 }];

/// **What a read reads of the project's sandbox manifest and the sandbox's locks**, on each
/// fixture (`[sandbox on, team off committed]`), the same cold and warm (#7900, FS-C1a). Each
/// is an exact count, as [`CEILINGS`] are: read once and passed down to everything that asks.
const READS: &[(&str, [Reads; 2])] = &[(
    "sandbox_state",
    [
        Reads {
            plane: 1,
            locks: 1,
            denials: 0,
        },
        Reads {
            plane: 1,
            locks: 1,
            denials: 0,
        },
    ],
)];

/// [`READS`] of `sandbox_state` where you set and confirmed a level of your own on this machine,
/// which the state reads as a start takes it ([`purlis_core::sandbox::your_level_read_as`]),
/// on each fixture: the floor where the project's sandbox is on, the full sandbox where the team
/// turned it off. The same reads as without one: the level is judged from what was read once.
const READS_WITH_A_LEVEL_OF_YOURS: [(purlis_core::sandbox::personal::Choice, Reads); 2] = [
    (
        purlis_core::sandbox::personal::Choice::Floor,
        Reads {
            plane: 1,
            locks: 1,
            denials: 0,
        },
    ),
    (
        purlis_core::sandbox::personal::Choice::On,
        Reads {
            plane: 1,
            locks: 1,
            denials: 0,
        },
    ),
];

/// What one ask read of the manifest ([`Tally::plane_reads`]) and of the locks
/// ([`Tally::locks_reads`]), and how many times it built what the sandbox denies a chat
/// ([`Tally::denial_builds`]): none where there is nothing to judge against it, no folder you
/// let chats write and nothing the project expects (#8323), as on both fixtures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Reads {
    plane: usize,
    locks: usize,
    denials: usize,
}

impl Reads {
    fn of(tally: &Tally) -> Self {
        Self {
            plane: tally.plane_reads,
            locks: tally.locks_reads,
            denials: tally.denial_builds,
        }
    }
}

/// A ceiling's two columns: the programs started by the first ask, and by the one straight
/// after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Starts {
    cold: usize,
    warm: usize,
}

/// Every read asked once of a project of each fixture, uncounted, so what this process asks
/// once (git's version, this user's temporary directory) is asked before any count, and no count
/// depends on which test ran first.
fn primed() {
    for fixture in FIXTURES {
        let primer = fixture.made();
        let (app, plane) = app_holding(primer.path());
        for (_, ask) in MEASURED {
            ask(app.handle(), &plane);
        }
    }
}

/// What `ask` cost on `fixture`, cold and warm.
fn measured(ask: Ask, fixture: Fixture) -> (Tally, Tally) {
    let project = fixture.made();
    let (app, plane) = app_holding(project.path());
    let handle = app.handle();
    let cold = ask(handle, &plane);
    let warm = ask(handle, &plane);
    (cold, warm)
}

#[test]
fn every_measured_read_starts_no_more_programs_than_its_class_allows() {
    primed();
    let mut table = vec![format!(
        "{:<30} {:<10} {:>18} {:>18}",
        "command", "class", "sandbox on c/w", "team off c/w"
    )];
    let mut wrong = Vec::new();
    for (command, ask) in MEASURED {
        let class = answer_class(command);
        let counts: Vec<(Tally, Tally)> = FIXTURES.iter().map(|f| measured(*ask, *f)).collect();
        let column = |(cold, warm): &(Tally, Tally)| format!("{}/{}", cold.started, warm.started);
        let mut started_what = Vec::new();
        table.push(format!(
            "{command:<30} {:<10} {:>18} {:>18}   doors {}/{} {}/{}   manifest, locks read cold {}, {} and {}, {}",
            format!("{class:?}"),
            column(&counts[0]),
            column(&counts[1]),
            counts[0].0.doors,
            counts[0].1.doors,
            counts[1].0.doors,
            counts[1].1.doors,
            counts[0].0.plane_reads,
            counts[0].0.locks_reads,
            counts[1].0.plane_reads,
            counts[1].0.locks_reads,
        ));
        let through_the_door = counts
            .iter()
            .all(|(cold, warm)| cold.doors > 0 && warm.doors > 0);
        let ceiling = CEILINGS.iter().find(|(name, _)| name == command);
        for (fixture, (cold, warm)) in FIXTURES.iter().zip(&counts) {
            for (when, tally) in [("cold", cold), ("warm", warm)] {
                for program in &tally.programs {
                    started_what.push(format!("    {fixture:?} {when}: {program}"));
                }
            }
            let started = Starts {
                cold: cold.started,
                warm: warm.started,
            };
            if let Some((_, reads)) = READS.iter().find(|(name, _)| name == command) {
                let at = usize::from(*fixture == Fixture::TeamOffCommitted);
                for (when, tally) in [("cold", cold), ("warm", warm)] {
                    if Reads::of(tally) != reads[at] {
                        wrong.push(format!(
                            "{command} read {:?} {when} on {fixture:?}; its ceiling is {:?}",
                            Reads::of(tally),
                            reads[at]
                        ));
                    }
                }
            }
            match class {
                Class::Model if started != (Starts { cold: 0, warm: 0 }) => wrong.push(format!(
                    "{command} is Model, and started {started:?} on {fixture:?}"
                )),
                Class::Git => {
                    let at = usize::from(*fixture == Fixture::TeamOffCommitted);
                    match ceiling {
                        Some((_, ceilings)) if ceilings[at] == started => {}
                        Some((_, ceilings)) => wrong.push(format!(
                            "{command} started {started:?} on {fixture:?}; its ceiling is {:?}",
                            ceilings[at]
                        )),
                        None => wrong.push(format!("{command} is Git with no ceiling recorded")),
                    }
                }
                _ => {}
            }
        }
        match class {
            Class::Model | Class::Git if !through_the_door => wrong.push(format!(
                "{command} is {class:?}, but its work never reached the door, so nothing it \
                 started was counted"
            )),
            Class::Uncounted if counts.iter().any(|(c, w)| c.doors + w.doors > 0) => {
                wrong.push(format!(
                    "{command} is Uncounted, but its work now goes through the door: record its \
                     class and ceiling"
                ));
            }
            Class::Window | Class::Unmeasured => wrong.push(format!(
                "{command} is measured here, so its class is Model, Git or Uncounted, not \
                 {class:?}"
            )),
            _ => {}
        }
        table.extend(started_what);
    }
    println!("{}", table.join("\n"));
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_class_held_to_a_count_is_measured_and_only_git_has_ceilings() {
    let held_to_a_count: Vec<&str> = ANSWER_CLASSES
        .iter()
        .filter(|(class, _)| matches!(class, Class::Model | Class::Git))
        .flat_map(|(_, commands)| commands.iter().copied())
        .collect();
    let unmeasured: Vec<&&str> = held_to_a_count
        .iter()
        .filter(|name| !MEASURED.iter().any(|(measured, _)| measured == *name))
        .collect();
    assert!(
        unmeasured.is_empty(),
        "held to a count, but not measured here: {unmeasured:?}"
    );
    let not_git: Vec<&str> = CEILINGS
        .iter()
        .map(|(name, _)| *name)
        .filter(|name| answer_class(name) != Class::Git)
        .collect();
    assert!(
        not_git.is_empty(),
        "a ceiling for a read that is not Git: {not_git:?}"
    );
    let reads_unceiled: Vec<&str> = READS
        .iter()
        .map(|(name, _)| *name)
        .filter(|name| !CEILINGS.iter().any(|(ceiled, _)| ceiled == name))
        .collect();
    assert!(
        reads_unceiled.is_empty(),
        "reads held to a count for a read with no ceiling of its starts: {reads_unceiled:?}"
    );
}

#[test]
fn the_bound_on_a_level_starts_no_more_programs_in_the_app_than_its_ceiling() {
    use purlis_core::sandbox::team::allowed_levels;
    /// This thread is the app until the test ends, however it ends.
    struct AsTheApp;
    impl Drop for AsTheApp {
        fn drop(&mut self) {
            purlis_core::enforcement::in_the_app_on_this_thread(None);
        }
    }
    // Only the app reads the project's committed policy for the bound; anywhere else it is what
    // the app answered. This thread alone, so no other count here reads as the app.
    purlis_core::enforcement::in_the_app_on_this_thread(Some(true));
    let _as_the_app = AsTheApp;
    // What this process asks once is asked before the count.
    for fixture in FIXTURES {
        allowed_levels(fixture.made().path());
    }
    let mut wrong = Vec::new();
    for (fixture, ceiling) in FIXTURES.iter().zip(ALLOWED_LEVELS) {
        let project = fixture.made();
        let (_, cold) = counting::counted(|| allowed_levels(project.path()));
        let (_, warm) = counting::counted(|| allowed_levels(project.path()));
        let started = Starts {
            cold: cold.started,
            warm: warm.started,
        };
        if started != ceiling {
            wrong.push(format!(
                "allowed_levels started {started:?} on {fixture:?}; its ceiling is {ceiling:?}\n    \
                 cold: {:?}\n    warm: {:?}",
                cold.programs, warm.programs
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn the_sandbox_state_reads_the_manifest_and_locks_once_with_a_level_of_yours() {
    use purlis_core::sandbox::personal;
    primed();
    let (_, ask) = MEASURED
        .iter()
        .find(|(name, _)| *name == "sandbox_state")
        .expect("sandbox_state is measured");
    let mut wrong = Vec::new();
    for (fixture, (level, reads)) in FIXTURES.iter().zip(READS_WITH_A_LEVEL_OF_YOURS) {
        let project = fixture.made();
        // Said in the local file, beside what it holds already, and confirmed by you.
        let local = purlis_core::names::local_settings(project.path());
        let said = format!("[sandbox]\nlevel = \"{}\"\n", level.word());
        let text = match std::fs::read_to_string(&local) {
            Ok(text) if text.contains("[sandbox]\n") => text.replacen("[sandbox]\n", &said, 1),
            Ok(text) => format!("{text}\n{said}"),
            Err(_) => said,
        };
        std::fs::write(&local, text).expect("the local settings");
        // In a repository the file says something only while git ignores it.
        let exclude = project.path().join(".git/info/exclude");
        if exclude.parent().is_some_and(Path::exists) {
            let name = local.file_name().expect("a file name").to_string_lossy();
            std::fs::write(&exclude, format!("/{name}\n")).expect("git's exclude");
        }
        personal::set_by_you(project.path(), None, Some(level)).expect("your level is kept");
        // Only a level of yours in force reads the level a start takes: the path held here.
        assert_eq!(
            personal::in_force(project.path()).level,
            Some(level),
            "{fixture:?} holds your level"
        );
        let (app, plane) = app_holding(project.path());
        for when in ["cold", "warm"] {
            let read = Reads::of(&ask(app.handle(), &plane));
            if read != reads {
                wrong.push(format!(
                    "sandbox_state read {read:?} {when} on {fixture:?} with your {level:?}; its \
                     ceiling is {reads:?}"
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_burst_of_sandbox_state_asks_reads_the_project_once_after_the_read_running() {
    // The window asks the sandbox's state on every plane change, and a start sends several
    // (H15): every ask that comes while a read runs shares the one read after it.
    let project = Fixture::SandboxOn.made();
    let (app, plane) = app_holding(project.path());
    let app = app.handle().clone();
    let ask = || {
        tauri::async_runtime::block_on(crate::sandboxing::sandbox_state(app.state(), plane.clone()))
    };
    let read_once = counting::counted(ask).1;
    let answer = ask().expect("the state");
    let held = app.state::<Planes>().held(&plane).expect("held");
    let burst = &held.bursts().sandbox_state;

    const ASKS: usize = 8;
    let (inside, started) = std::sync::mpsc::channel::<()>();
    let (release, hold) = std::sync::mpsc::channel::<()>();
    let ((), tally) = counting::counted(|| {
        std::thread::scope(|scope| {
            // A read already running, which no ask after it may take: each waits for the next.
            let running = scope.spawn(move || {
                burst.ask(|| {
                    inside.send(()).expect("told");
                    hold.recv().expect("released");
                    answer.clone()
                })
            });
            started.recv().expect("the read runs");
            let asks: Vec<_> = (0..ASKS)
                .map(|_| {
                    let carried = counting::carried();
                    scope.spawn(move || carried.within(|| ask().expect("the state")))
                })
                .collect();
            // Until every ask waits for the next read, or has answered without one: a burst
            // that no longer joins its asks shows in the count below, not as a hang.
            while burst.waiting() < ASKS && !asks.iter().all(|one| one.is_finished()) {
                std::thread::yield_now();
            }
            release.send(()).expect("released");
            running.join().expect("the running read");
            for one in asks {
                one.join().expect("an ask");
            }
        });
    });

    // The read already running is held and reads nothing, so every manifest read counted is
    // the one read the asks waited for.
    assert!(read_once.plane_reads > 0, "{read_once:?}");
    assert_eq!(
        tally.plane_reads, read_once.plane_reads,
        "{ASKS} asks read the manifest {} times; one read reads it {}",
        tally.plane_reads, read_once.plane_reads
    );
}

#[test]
fn the_sandbox_state_judges_against_the_ground_only_what_there_is_to_judge() {
    // #8323: the ground a grant is judged on resolves every denial, and the state is asked on
    // every plane change. Where there is something to judge, it is still judged against the
    // ground: a folder you let chats write is (once, for Settings' count of folders), and a
    // socket the project expects is (twice: its ground holds the denials and the cache home's).
    // [`READS`] holds the zero where there is nothing.
    primed();
    let (_, ask) = MEASURED
        .iter()
        .find(|(name, _)| *name == "sandbox_state")
        .expect("sandbox_state is measured");
    let project = Fixture::SandboxOn.made();
    let root = project.path();
    let (app, plane) = app_holding(root);
    let elsewhere = tempfile::tempdir().expect("a folder");
    purlis_core::sandbox::local::grant_write(root, elsewhere.path()).expect("a folder you let");
    let granted = ask(app.handle(), &plane);
    let manifest = root.join("charter.toml");
    let text = std::fs::read_to_string(&manifest).expect("the manifest");
    let expects = format!(
        "[sandbox]\n{} = [\"/var/run/docker.sock\"]\n",
        purlis_core::sandbox::services::EXPECTS
    );
    std::fs::write(&manifest, text.replacen("[sandbox]\n", &expects, 1)).expect("expects");
    let expected = ask(app.handle(), &plane);
    assert_eq!(
        (granted.denial_builds, expected.denial_builds),
        (1, 3),
        "a folder you let chats write, then a socket the project expects as well"
    );
}

#[test]
fn a_team_off_projects_counts_do_not_move_once_its_git_files_are_old_enough_to_keep() {
    // #7892: git's config listing is kept only once its files are some seconds old
    // (`worktree::git::listing`'s SETTLED, 2 s), which a slow run passes between `git init`
    // and the ask. Where a count is taken nothing is kept, so a count is the same either way.
    primed();
    let asks: Vec<(&str, Ask)> = MEASURED
        .iter()
        .filter(|(name, _)| CEILINGS.iter().any(|(ceiled, _)| ceiled == name))
        .copied()
        .collect();
    let starts = |ask: Ask, wait: std::time::Duration| {
        let project = Fixture::TeamOffCommitted.made();
        std::thread::sleep(wait);
        let (app, plane) = app_holding(project.path());
        let cold = ask(app.handle(), &plane);
        let warm = ask(app.handle(), &plane);
        (cold.started, warm.started)
    };
    for (name, ask) in asks {
        let fresh = starts(ask, std::time::Duration::ZERO);
        let settled = starts(ask, std::time::Duration::from_millis(2_500));
        assert_eq!(
            fresh, settled,
            "{name}: fresh, then with its git files settled"
        );
    }
}

/// **The Repos view's reads start no process, cold and warm** (R-539, R-480; ADR 0086
/// 2026-11-27 row A1, ceiling 0): `repos_model` asked of a project whose sweeper is held after
/// git's listing, before any folder is read (cold), and again once the open sweep has read
/// every folder (warm). Each ask is counted in a scope carried through the door, which it
/// passes once: the positive control of each zero. So are `folder_why_kept`, `folders_preview`
/// and `proposal_preview`; F3 adds `removed_earlier`.
#[test]
fn the_repos_reads_start_no_process() {
    use crate::reposmodel::tests as model;
    use purlis_core::reposmodel::ReadState;
    let project = model::a_project();
    let (clock, scope, gate) = (
        model::a_clock(),
        model::a_scope(),
        std::sync::Arc::new(model::Gate::default()),
    );
    let planes = model::sweeping(&clock, &scope, &project, Some(&gate));
    let plane = planes.open(&project.root);
    let app = model::an_app(planes);
    let _released = model::Released(std::sync::Arc::clone(&gate));
    gate.until_held();

    let (before, cold) = counting::counted(|| model::asked(&app, &plane));
    let id = model::id_of("web", "dirty");
    let (_, why_cold) = counting::counted(|| model::why_kept(&app, &plane, &id));
    let done = [model::id_of("api", "on-base"), id.clone()];
    let (none, list_cold) = counting::counted(|| model::folders_preview(&app, &plane, &done));
    let clears = || {
        let action = purlis_core::reposmodel::ConfirmAction::ClearBuildOutputs;
        model::preview_of(&app, &plane, action, &done)
    };
    let (_, clears_cold) = counting::counted(clears);
    let (_, first_cold) = counting::counted(|| model::proposal_preview(&app, &plane));
    assert!(none.goes.is_empty(), "nothing not read goes: {none:#?}");
    gate.release();
    clock.until_waiting(1);
    let (after, warm) = counting::counted(|| model::asked(&app, &plane));
    let (said, why_warm) = counting::counted(|| model::why_kept(&app, &plane, &id));
    assert!(!said.is_empty(), "warm, it names why: {after:#?}");
    let (list, list_warm) = counting::counted(|| model::folders_preview(&app, &plane, &done));
    let (_, clears_warm) = counting::counted(clears);
    let (first, first_warm) = counting::counted(|| model::proposal_preview(&app, &plane));
    assert_eq!(
        (list.goes.len(), list.stays.len(), first.goes.len()),
        (1, 1, 1),
        "warm, they list the finished folder: {list:#?} {first:#?}"
    );

    assert!(
        matches!(before.workspaces[0].read, ReadState::Reading { .. }),
        "cold is before the open sweep: {before:#?}"
    );
    assert!(
        matches!(after.workspaces[0].read, ReadState::Read { .. }),
        "warm is after it: {after:#?}"
    );
    for (when, tally) in [("cold", &cold), ("warm", &warm)] {
        assert_eq!(
            (tally.started, tally.doors),
            (0, 1),
            "repos_model {when}: {:?}",
            tally.programs
        );
    }
    for (when, tally) in [("cold", &why_cold), ("warm", &why_warm)] {
        assert_eq!(
            (tally.started, tally.doors),
            (0, 1),
            "folder_why_kept {when}: {:?}",
            tally.programs
        );
    }
    for (name, when, tally) in [
        ("folders_preview", "cold", &list_cold),
        ("folders_preview", "warm", &list_warm),
        ("folders_preview", "cold, of build outputs", &clears_cold),
        ("folders_preview", "warm, of build outputs", &clears_warm),
        ("proposal_preview", "cold", &first_cold),
        ("proposal_preview", "warm", &first_warm),
    ] {
        assert_eq!(
            (tally.started, tally.doors),
            (0, 1),
            "{name} {when}: {:?}",
            tally.programs
        );
        assert_eq!(answer_class(name), Class::Model);
    }
    assert_eq!(answer_class("repos_model"), Class::Model);
    assert_eq!(answer_class("folder_why_kept"), Class::Model);
    drop(project.dir);
}

/// **The count of `pool_setup_standing` is of its answer, not of a fence's panic** (#8972): the
/// ask reads a config home inside the test fence and is refused in words, for the pool it does
/// not keep, so the app's lib run prints no `fence.rs` panic beside whichever test fails.
#[test]
#[cfg(unix)]
fn pool_setup_standing_is_counted_without_reaching_past_the_fence() {
    let answered = tauri::async_runtime::block_on(pool_setup_standing_asked());
    let refused = answered.expect_err("a config home of the test's own keeps no pool");
    assert!(
        refused.contains("no pool named 'builds'"),
        "the ask is refused for the pool it does not keep, not by the fence: {refused}"
    );
}
