// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What `chats_plane_updated`'s skill half reads per ask** (#8320): each open chat's plane
//! skill set as it would be now, against how many chats are open.

use std::path::Path;

use purlis_core::forklock::counting;
use purlis_core::harness::Harness;
use purlis_core::reopen::Fresh;

use super::tests::{a_resumable_chat_in, restartable_chats_of};
use super::*;
use crate::host::pretend::Pretend;

/// A plane shaped like the one the slow log came from: 41 project skills, one kept local, a
/// workspace and a persona with skills of their own, in a git repository.
fn a_plane() -> tempfile::TempDir {
    let plane = tempfile::tempdir().expect("a plane");
    let root = plane.path();
    std::fs::write(root.join("charter.toml"), "schema = 1\n").expect("a manifest");
    let skill = |at: &str, name: &str| {
        let folder = root.join(at).join(name);
        std::fs::create_dir_all(&folder).expect("a skill folder");
        std::fs::write(
            folder.join("SKILL.md"),
            format!("---\nname: {name}\ndescription: Does {name}.\n---\n\nThe steps.\n"),
        )
        .expect("a skill");
    };
    for one in 0..41 {
        let name = format!("project-{one}");
        skill("skills", &name);
        std::fs::write(
            root.join(format!("skills/{name}.toml")),
            "grant = \"all\"\n",
        )
        .expect("its grant");
    }
    skill("skills.local", "mine");
    std::fs::create_dir_all(root.join("workspaces/alpha")).expect("alpha");
    std::fs::write(root.join("workspaces/alpha/workspace.md"), "# alpha\n").expect("its md");
    for one in 0..2 {
        skill("workspaces/alpha/skills", &format!("alpha-{one}"));
    }
    std::fs::create_dir_all(root.join("personas/scribe")).expect("a persona");
    std::fs::write(
        root.join("personas/scribe/persona.md"),
        "---\nname: scribe\ndelegate_when: writing\nskills:\n  - project-1\n---\n# scribe\n",
    )
    .expect("its md");
    skill("personas/scribe/skills", "scribe-own");
    std::fs::write(root.join(".gitignore"), "skills.local/\n").expect("an ignore");
    for args in [
        &["init", "--quiet", "--initial-branch=main"][..],
        &["add", "--all"],
        &[
            "-c",
            "user.name=Team",
            "-c",
            "user.email=team@example.com",
            "commit",
            "--quiet",
            "--message",
            "A plane",
        ],
    ] {
        let status = purlis_core::forklock::status(
            std::process::Command::new("git")
                .current_dir(root)
                .args(args),
        )
        .expect("git runs");
        assert!(status.success(), "git {args:?}");
    }
    plane
}

/// `count` chats open on `root`, each in workspace `alpha` as `scribe`, each as it started.
fn open_chats(root: &Path, count: u32) -> Chats {
    let chats = restartable_chats_of(root, Pretend::default());
    chats.skills_now().watched(true);
    let harness = Harness::ClaudeCode;
    let start = purlis_core::hoststart::ChatSkills {
        on: true,
        root: root.to_path_buf(),
        workspace: Some("alpha".to_owned()),
        persona: Some("scribe".to_owned()),
        ..Default::default()
    };
    // Every chat starts alike, so its stamp at the start is read once, not once a chat.
    let stamp = purlis_core::skills::stamp_of(&purlis_core::skills::Running {
        plane: root,
        workspace: Some("alpha"),
        persona: Some("scribe"),
        harness,
        built_in: None,
        plane_skills: true,
        start: Some(&start),
    });
    for session in 1..=count {
        lock(&chats.open).insert(
            session,
            Running {
                chat: a_resumable_chat_in(root),
                how: Reopened::Fresh(Fresh::NoConversationRecorded),
                harness: Some(harness),
                declared: None,
                workspace: Some("alpha".to_owned()),
                confinement: None,
                confines: None,
                started_with: StartedWith::default(),
                composed_by_its_host: false,
                pools_unknown: false,
                ran: None,
                grants_as: None,
                skills: Some(stamp.clone()),
                plane_skills: true,
                skills_read: start.clone(),
                last_prompt: None,
                runs_as: None,
                runners_word: None,
                reports_verified: false,
                clones_at_start: None,
                prompt_key: None,
            },
        );
    }
    for running in lock(&chats.open).values_mut() {
        running.chat.persona = Some("scribe".to_owned());
    }
    chats
}

/// One ask after the plane's instructions changed, its answer and what it cost.
fn asked_after_a_change(chats: &Chats) -> (Vec<u32>, counting::Tally, std::time::Duration) {
    chats.skills_now().forget();
    let began = std::time::Instant::now();
    let (changed, tally) = counting::counted(|| chats.skills_changed_while_on());
    let took = began.elapsed();
    (
        changed.into_iter().map(|(session, _)| session).collect(),
        tally,
        took,
    )
}

/// #8320's gate: **an ask after the instructions changed reads the plane's skills once, however
/// many chats are open.** Each chat used to read every level for itself, so its local skill was
/// asked of git once per chat, two programs each (git's config, then `check-ignore`): 20 starts
/// at 10 chats, 100 at 50, a second and more on the plane the slow log came from. Counted, never
/// timed.
#[test]
fn an_ask_after_an_instruction_change_reads_the_skills_once_for_10_or_50_chats() {
    let plane = a_plane();
    for count in [10, 50] {
        let chats = open_chats(plane.path(), count);
        let (changed, tally, _) = asked_after_a_change(&chats);
        assert!(changed.is_empty(), "nothing changed since they started");
        // The positive control: the read did reach the local skill's `git check-ignore`.
        // Two: the one local skill's `git check-ignore`, and the read of git's config before it.
        assert_eq!(
            tally.started, 2,
            "{count} chats: one read of the levels, its one local skill asked of git once \
             ({:?})",
            tally.programs
        );
        // And the answer is still each chat's own.
        let mine = plane.path().join("skills/project-3/SKILL.md");
        std::fs::write(
            &mine,
            "---\nname: project-3\ndescription: Does more.\n---\n",
        )
        .expect("an edit");
        let (changed, _, _) = asked_after_a_change(&chats);
        assert_eq!(changed, (1..=count).collect::<Vec<_>>(), "{count} chats");
        std::fs::write(
            &mine,
            "---\nname: project-3\ndescription: Does project-3.\n---\n\nThe steps.\n",
        )
        .expect("put back");
    }
}

/// H15 (#8320): **the asks that come while a read of `chats_plane_updated` runs wait for the
/// next read**, and share it. A change on disk is an ask from each reader the window counts it
/// in, eight to ten at once on the plane the slow log came from, and each one read every chat.
#[test]
fn chats_plane_updated_asked_while_a_read_runs_waits_for_the_next_read() {
    let dir = tempfile::tempdir().expect("a dir");
    let root = dir.path().join("project");
    std::fs::create_dir_all(&root).expect("a project");
    let planes = crate::planes::Planes::telling(
        std::sync::Arc::new(|_| {}),
        crate::Shipped::default(),
        None,
    );
    let id = planes.open(&root);
    let held = planes.held(&id).expect("held");
    let (inside, started) = std::sync::mpsc::channel::<()>();
    let (release, hold) = std::sync::mpsc::channel::<()>();
    let held = &held;
    let burst = &held.bursts().plane_updated;
    std::thread::scope(|scope| {
        let running = scope.spawn(move || {
            burst.ask(|| {
                inside.send(()).expect("told");
                hold.recv().expect("released");
                Vec::new()
            })
        });
        started.recv().expect("the read runs");
        let asks: Vec<_> = (0..2)
            .map(|_| scope.spawn(move || held.plane_updated()))
            .collect();
        // Both asks wait on the burst, or one was answered beside it and never will.
        while burst.waiting() < 2 && !asks.iter().any(|ask| ask.is_finished()) {
            std::thread::yield_now();
        }
        let answered_beside = asks.iter().any(|ask| ask.is_finished());
        // Released before the verdict, so a red run ends rather than waits on the held read.
        release.send(()).expect("released");
        assert!(
            !answered_beside,
            "an ask was answered beside the read that was running"
        );
        assert!(running.join().expect("the read").is_empty());
        for ask in asks {
            assert!(ask.join().expect("an ask").is_empty());
        }
    });
}

/// Measured by hand: `cargo test -p purlis-app --lib skills_read -- --ignored --nocapture`.
#[test]
#[ignore = "a measure, printed"]
fn what_an_ask_after_an_instruction_change_reads() {
    let plane = a_plane();
    for count in [1, 10, 24, 50] {
        let chats = open_chats(plane.path(), count);
        // Warm the process's own once-only reads.
        let _ = chats.skills_changed_while_on();
        let mut took = Vec::new();
        let mut started = 0;
        for _ in 0..5 {
            let (changed, tally, spent) = asked_after_a_change(&chats);
            assert!(changed.is_empty());
            took.push(spent);
            started = tally.started;
        }
        took.sort();
        // Eight reads of the chats' skills at once, each its own: what a burst of asks cost
        // before the window's Burst shared one read among them, not what it costs now.
        chats.skills_now().forget();
        let began = std::time::Instant::now();
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| chats.skills_changed_while_on());
            }
        });
        let burst = began.elapsed();
        // Warm: a mount with no change.
        let began = std::time::Instant::now();
        let _ = chats.skills_changed_while_on();
        let warm = began.elapsed();
        println!(
            "{count:>3} chats: cold median {:?}, {started} programs started; \
             8 at once {burst:?}; warm {warm:?}",
            took[2]
        );
    }
}
