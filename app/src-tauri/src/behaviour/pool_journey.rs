// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The whole way a person goes through a Docker pool, in one test** (#2041's runners): the
//! pool path had never run end to end with a real profile, so each bug of it reached the person
//! first. Here a pool is added from the runner image as it ships, with no harness in it; a
//! profile with a settings folder as large as a real one goes to its runner; the runner fetches
//! Claude Code from its vendor's release; a chat runs on it; a chat moves back and there again;
//! the container is removed outside purlis and the runner made again; an update is followed.
//! Each step checks what the window would show.
//!
//! Three things stand in, and only these. **The sign-in**: no account signs in on CI, so the
//! profile's folder on the runner is given a credentials file of a token no service would take,
//! as Claude Code's own login writes it, and Claude Code itself says it is signed in there. No
//! model answers. **The image's name**: an update is followed only between images of purlis's
//! own name, and this build's is in the job's registry, so the `docker` this test's pool uses
//! is the real one, told the job's registry wherever a command names purlis's, and naming
//! purlis's again in what it answers. The digests are real. **The runner contract**: both
//! images say one older than this build's (`tests/parity/build-images.sh`), so each update the
//! journey makes is one its runner has to follow (#10066): one within the contract keeps the
//! runner, which `purlis_core::pools`'s own tests hold.

use purlis_core::profilestore::onrunner::{self, Kept};
use purlis_core::profilestore::sign_in::Standing;
use purlis_core::profilestore::{self, Folders, MachineProfile};

use super::*;
use crate::host::{Moving, Named};
use crate::runnerlinks::{Machine, ToARunner};

/// The variable naming the digest of the runner image as it ships, and of the one an update
/// moves to, both in the parity job's registry (`.github/workflows/ci.yml`).
const IMAGE: &str = "DOCKER_POOL_JOURNEY_IMAGE";
const NEXT_IMAGE: &str = "DOCKER_POOL_JOURNEY_NEXT_IMAGE";

/// Where the parity job keeps them.
const REGISTRY_NAME: &str = "localhost:5000/purlis-runner";

/// The Claude Code version purlis supports, which the profile is pinned to.
const SUPPORTED: &str = include_str!("../../../../tests/fixtures/harness-versions/claude.txt");

/// A fetch from the vendor's release, and a large settings folder over a link, take a while.
const LONG: Duration = Duration::from_secs(300);

const PROFILE: &str = "work";
const WORKSPACE: &str = "app";

/// The most files a profile sends by default, which the journey goes over.
const MOST_DEFAULT_FILES: usize = 8192;

/// How many skills the profile's settings hold, each of three files, and how large each one's
/// data is: about 40 MiB in 4,500 files, as a person's folder of skills is.
const SKILLS: usize = 1500;
const SKILL_DATA_BYTES: usize = 26 * 1024;

/// The `docker` the pool uses: the real one, told the job's registry in place of purlis's name.
fn a_docker_of_the_jobs_registry(folder: &Path) -> purlis_core::dockerpool::Docker {
    use std::os::unix::fs::PermissionsExt as _;
    let path = purlis_core::envvar::var("PATH");
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let real = purlis_core::dockerpool::Docker::on_this_machine(path.as_deref(), home.as_deref())
        .expect("docker is on this machine");
    let script = folder.join("docker");
    let own = purlis_core::dockerpool::PURLIS_RUNNER_IMAGE.replace('/', "\\/");
    let registry = REGISTRY_NAME.replace('/', "\\/");
    let (sed_own, sed_registry) = (own.replace('.', "\\."), registry.replace('.', "\\."));
    // What it answers names purlis's image again, as a pool checks the image its container runs.
    // Never a stream: `exec` and `attach` carry the link between hosts as they are.
    std::fs::write(
        &script,
        format!(
            "#!/bin/bash\n\
             args=()\n\
             stream=\n\
             for word in \"$@\"; do\n  \
               case \"$word\" in exec|attach) stream=yes ;; esac\n  \
               args+=(\"${{word//{own}/{registry}}}\")\n\
             done\n\
             [ -n \"$stream\" ] && exec '{real}' \"${{args[@]}}\"\n\
             '{real}' \"${{args[@]}}\" | sed 's/{sed_registry}/{sed_own}/g'\n\
             exit \"${{PIPESTATUS[0]}}\"\n",
            real = real.program().display(),
        ),
    )
    .expect("its script");
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).expect("it runs");
    purlis_core::dockerpool::Docker::at(script.into_os_string())
}

/// Bytes that do not compress, different for each `seed`.
pub(super) fn data(seed: usize, size: usize) -> Vec<u8> {
    use sha2::{Digest as _, Sha256};
    let mut bytes = Vec::with_capacity(size + 32);
    let mut block = Sha256::digest(seed.to_le_bytes()).to_vec();
    while bytes.len() < size {
        bytes.extend_from_slice(&block);
        block = Sha256::digest(&block).to_vec();
    }
    bytes.truncate(size);
    bytes
}

/// A settings folder as large as a real one, with what never travels inside it.
fn a_large_settings_folder(folder: &Path) {
    let write = |path: &str, bytes: &[u8]| {
        let path = folder.join(path);
        std::fs::create_dir_all(path.parent().expect("under the folder")).expect("its folder");
        std::fs::write(path, bytes).expect("it is written");
    };
    write("CLAUDE.md", b"# Be kind.\n");
    write(
        "settings.json",
        b"{\"permissions\":{\"allow\":[\"Read\"]}}\n",
    );
    for skill in 0..SKILLS {
        let name = format!("skills/skill-{skill:04}");
        write(
            &format!("{name}/SKILL.md"),
            format!("---\nname: skill-{skill:04}\ndescription: Skill {skill}.\n---\n").as_bytes(),
        );
        write(&format!("{name}/reference.md"), b"How it is done.\n");
        write(&format!("{name}/data.bin"), &data(skill, SKILL_DATA_BYTES));
    }
    // What a skill has no use for on a runner, large enough to be noticed if it went.
    write("skills/skill-0000/node_modules/left/index.js", b"left\n");
    write(
        "skills/skill-0000/node_modules/left/big.bin",
        &data(SKILLS, 16 << 20),
    );
    write("skills/skill-0001/.git/HEAD", b"ref: refs/heads/main\n");
    write(".git/HEAD", b"ref: refs/heads/main\n");
}

/// The desktop's profile: its settings `folder`, pinned to the version purlis supports, in this
/// machine's store as the window makes one and in the project as a chat's move finds it.
fn the_desktops_profile(machine: &Machine, root: &Path, folder: &Path) {
    let version = SUPPORTED.split(' ').next().expect("a version").trim();
    profilestore::update(&machine.config, |store| {
        store.profiles.push(MachineProfile {
            name: PROFILE.to_owned(),
            harness: "claude".to_owned(),
            title: PROFILE.to_owned(),
            folders: Folders {
                config: folder.to_path_buf(),
                data: None,
            },
            adopted: None,
            imported: None,
            sign_in: None,
            pinned: Some(profilestore::pin::Pinned {
                version: version.to_owned(),
                at: 1,
            }),
            sandbox_only: false,
            kept_for: None,
            rest: Default::default(),
        });
    })
    .expect("the profile is kept");
    let persona = root.join("personas").join("steward");
    std::fs::create_dir_all(&persona).expect("its persona");
    std::fs::write(persona.join("persona.md"), "# steward\n").expect("its persona");
    std::fs::write(
        root.join(purlis_core::profiles::LOCAL_FILE),
        format!(
            "[harness.{PROFILE}]\nkind = \"claude\"\ncommand = [\"claude\"]\nenv = {{ CLAUDE_CONFIG_DIR = {:?} }}\n",
            folder.display().to_string()
        ),
    )
    .expect("its profile");
    let declared = purlis_core::profiles::current(root);
    purlis_core::profiletrust::record_launched(
        root,
        PROFILE,
        &purlis_core::profiletrust::fingerprint(declared.get(PROFILE).expect("declared")),
    )
    .expect("approved");
}

/// The pool's runner now: an update and Make the runner again change it.
fn the_runner(machine: &Machine, pool: &str) -> OnTheRunner {
    let kept = purlis_core::runners::runner_for(&machine.config, pool).expect("its runner is kept");
    // Through the pool's own engine, which may be on another machine.
    let docker = machine.for_pool(pool).expect("its engine answers").docker;
    OnTheRunner::in_a_container(docker, kept.made.container.as_str(), pool)
}

/// The variable naming an image beside the parity one in the other machine's registry: the parity
/// image with a layer more (`tests/remote-docker/up.sh`), so a pool there can move to it.
const REMOTE_NEXT_IMAGE: &str = "REMOTE_DOCKER_TEST_REGISTRY_DOWN_IMAGE";

/// Moves a pool on another machine to its next image, as [`moved_to`] does.
fn moved_there(machine: &Machine, pool: &str) {
    let next = std::env::var(REMOTE_NEXT_IMAGE).expect("tests/remote-docker/up.sh names it");
    moved_to(machine, pool, &next);
}

/// Moves a pool to the image `next`, its old runner draining with no look at it yet. An update
/// goes only between images of purlis's own name, so this is the person's change of image.
fn moved_to(machine: &Machine, pool: &str, next: &str) {
    let next = purlis_core::dockerpool::Image::pinned(next).expect("named by digest");
    let docker = machine.for_pool(pool).expect("its engine answers").docker;
    docker.declared(&next).expect("it is there");
    purlis_core::pools::change_kind(
        &machine.config,
        &docker,
        pool,
        purlis_core::runnerimage::Kind::Runner,
        &next,
        &machine.desktop().expect("this desktop").pinned(),
    )
    .expect("the pool moves")
    .expect("a runner of its own");
}

/// Moves a pool on this machine to `next`, as an update does, its old runner kept by a chat.
fn moved_here(machine: &Machine, next: &purlis_core::dockerpool::Image) {
    crate::poolfollow::follow_and_drain(
        machine,
        Some(next),
        &|_| Ok(1),
        &|_| Ok(Vec::new()),
        &crate::runnerlinks::repos_held_on,
    );
}

/// The two images of a pool on this machine, where the job names them, and its `docker`.
fn the_journeys_images() -> Option<(String, purlis_core::dockerpool::Image)> {
    use purlis_core::dockerpool::{Image, PURLIS_RUNNER_IMAGE};
    let (Ok(image), Ok(next)) = (std::env::var(IMAGE), std::env::var(NEXT_IMAGE)) else {
        assert!(
            std::env::var_os(PARITY).is_none(),
            "{PARITY} is set and {IMAGE} names no runner image: the parity job built none"
        );
        return None;
    };
    Some((
        format!("{PURLIS_RUNNER_IMAGE}@{image}"),
        Image::pinned(&format!("{PURLIS_RUNNER_IMAGE}@{next}")).expect("named by digest"),
    ))
}

/// Keeps `kept` on pool `pool`'s runner over a link of its own, as a start and a pool's row do
/// (`crate::poolprofiles::Linked`, whose machine has this build's keyring): how its harness
/// stands there.
fn keep(machine: &Machine, pool: &str, kept: &Kept) -> Result<Option<Standing>, String> {
    let runner =
        purlis_core::runners::runner_for(&machine.config, pool).map_err(|why| why.to_string())?;
    let to = ToARunner::of_kept_waking(machine, &runner)?;
    let Some(said) = crate::runnerlinks::keep_profiles(&to, vec![kept.clone()])? else {
        return Ok(None);
    };
    said.into_iter()
        .next()
        .unwrap_or_else(|| Err("the runner did not answer".into()))
        .map(|kept| Some(onrunner::standing_on_the_wire(kept.standing)))
        .map_err(|why| {
            purlis_core::poollimits::hits_on(pool, &why.hits);
            why.said
        })
}

/// What a start on the pool asks first (`Chats`'s start, through `Linked`).
fn ready_to_start(machine: &Machine, root: &Path, pool: &str) -> Result<(), String> {
    onrunner::ready_on(&machine.config, root, pool, PROFILE, &|kept| {
        keep(machine, pool, kept)
    })
}

/// Waits until the pool's row says `wanted` of the profile, as the window asks again while the
/// runner fetches its harness (#4008).
///
/// Each ask is a link made anew (`ToARunner::keep`): the container checked, `docker exec` of the
/// runner's `purlis bridge` and the handshake, given `ANSWER_WITHIN` (20 s) before it says
/// [`crate::runnerlinks::LATE`]. In the parity job this step runs while the runner downloads its
/// harness and some eight other Docker-pool tests share the one Docker engine. One ask came back
/// `LATE` 90 s into the step with the runner's host up and `ready` (#4894, run 41505160992); the
/// other waits that say `LATE` are two minutes (a staged keep) and ten (the whole call), so it was
/// the link's 20 s. The window's row says so and asks again, so a late answer is a "not yet" here
/// too, said on stderr. The deadline still fails a runner that never answers, and any other
/// answer (a refusal) fails at once.
fn the_row_says(machine: &Machine, pool: &str, wanted: &Standing) {
    let record = profilestore::list(&machine.config)
        .expect("the store reads")
        .into_iter()
        .find(|record| record.name == PROFILE)
        .expect("the profile");
    let kept = Kept::of(&record)
        .expect("it goes to a runner")
        .with_settings_of(&record);
    let deadline = Instant::now() + LONG;
    loop {
        let said = match keep(machine, pool, &kept) {
            Ok(said) => Some(said.expect("this runner keeps profiles")),
            Err(why) if why == crate::runnerlinks::LATE => {
                // As the journey's steps are said: read where it fails or runs out of time.
                use std::io::Write as _;
                let _ = writeln!(
                    std::io::stderr(),
                    "the row's ask was not answered in time; it asks again"
                );
                None
            }
            Err(why) => panic!("the runner did not keep the profile: {why}"),
        };
        if said.as_ref() == Some(wanted) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "the row says {said:?}, and never {wanted:?}"
        );
        std::thread::sleep(Duration::from_secs(1));
    }
}

/// The profile's settings folder on `runner`, found where its settings went.
fn the_settings_on(runner: &OnTheRunner) -> String {
    let skill = runner.prints("find \"$HOME\" -path '*/skills/skill-0000/SKILL.md' -print -quit");
    let skill = skill.trim();
    assert!(!skill.is_empty(), "the runner has none of the skills");
    skill
        .strip_suffix("/skills/skill-0000/SKILL.md")
        .expect("found by that path")
        .to_owned()
}

/// Every skill reached `runner` whole, and what never travels did not.
fn the_settings_went_whole_to(runner: &OnTheRunner, folder: &Path) {
    let there = the_settings_on(runner);
    let count = |name: &str| {
        runner
            .prints(&format!("find '{there}' -name '{name}' | wc -l"))
            .trim()
            .to_owned()
    };
    assert_eq!(count("SKILL.md"), SKILLS.to_string(), "every skill went");
    assert_eq!(
        runner
            .prints(&format!("find '{there}/skills' -type f | wc -l"))
            .trim(),
        (SKILLS * 3).to_string(),
        "every file of every skill went, and nothing else of them"
    );
    assert_eq!(count("node_modules"), "0", "a skill's node_modules stays");
    assert_eq!(count(".git"), "0", "a .git stays");
    assert_eq!(
        runner
            .prints(&format!("wc -c < '{there}/skills/skill-1499/data.bin'"))
            .trim(),
        SKILL_DATA_BYTES.to_string(),
    );
    assert!(folder.join("skills/skill-0000/node_modules").exists());
}

/// The test's sign-in on `runner`: a credentials file as Claude Code's own login writes it,
/// of a token no service would take. See the module's words.
///
/// It holds nothing to renew with: a wrapped Claude Code renews a token the service refuses
/// (#10438), and one whose renewal is refused too empties this file, as 2.1.357 was seen to. The
/// journey's chats would then sign the profile out, and it follows that sign-in from runner to
/// runner.
fn signed_in_on(runner: &OnTheRunner) {
    let there = the_settings_on(runner);
    runner.runs(
        false,
        &format!("umask 077 && cat > '{there}/.credentials.json'"),
        br#"{"claudeAiOauth":{"accessToken":"parity-not-a-token","refreshToken":null,"expiresAt":4102444800000,"scopes":["user:inference","user:profile"],"subscriptionType":"max"}}"#,
    );
}

fn a_chat(first_message: Option<&str>, resume: Option<String>) -> Named {
    Named {
        runner: None,
        its_code_is_there: false,
        asked_to_run: crate::host::AskedToRun::default(),
        workspace: Some(WORKSPACE.to_owned()),
        first_message: first_message.map(str::to_owned),
        resume,
        ..named("", false)
    }
}

/// The conversation Claude Code itself keeps on `runner`, once it has kept one: what a screen
/// naming the product does not prove, that the harness took the chat's first message.
fn a_conversation_on(runner: &OnTheRunner) -> String {
    let there = the_settings_on(runner);
    let deadline = Instant::now() + LONG;
    loop {
        let found = runner.prints(&format!(
            "find '{there}/projects' -name '*.jsonl' 2>/dev/null | head -n 1"
        ));
        if let Some(stem) = Path::new(found.trim()).file_stem() {
            return stem.to_string_lossy().into_owned();
        }
        assert!(Instant::now() < deadline, "the chat kept no conversation");
        std::thread::sleep(Duration::from_secs(1));
    }
}

/// A chat started as the window starts one on a pool: its profile readied, then started, and
/// real Claude Code drawing in its pane.
fn a_chat_runs(target: &Target, machine: &Machine, pool: &str, chat: &Named) -> (u32, Pane) {
    ready_to_start(machine, &target.root, pool)
        .unwrap_or_else(|why| panic!("the chat is not ready to start: {why}"));
    let id = target
        .sessions
        .open_named(None, chat, Hearing::default(), &|_| {})
        .unwrap_or_else(|why| {
            let runner = the_runner(machine, pool);
            let held = runner.prints(&format!(
                "for at in {}/{}/*; do echo \"$at\"; find \"$at\" -maxdepth 3 -not -path '*/.git/*' | head -30; done",
                purlis_core::datahome::IN_A_RUNNER_CONTAINER,
                purlis_core::datahome::PROJECTS,
            ));
            panic!("the chat starts on the runner: {why}\nthe runner holds: {held}")
        })
        .number;
    let pane = Pane::on(target, id);
    pane.shows_within("Claude Code", LONG);
    assert!(
        !purlis_core::runnertaint::pool_ran_unsandboxed(&machine.config, pool),
        "a chat in the sandbox leaves its runner trusted"
    );
    (id, pane)
}

fn in_the_journey(
    target: &Target,
    machine: &Machine,
    pool: &str,
    next: &purlis_core::dockerpool::Image,
    first: &purlis_core::dockerpool::Image,
) {
    // How far it got and how long each step took, read where it fails or runs out of time.
    let began = Instant::now();
    let step = |what: &str| {
        use std::io::Write as _;
        let _ = writeln!(
            std::io::stderr(),
            "[{:>4}s] {what} (marked: {})",
            began.elapsed().as_secs(),
            purlis_core::runnertaint::pool_ran_unsandboxed(&machine.config, pool)
        );
    };
    step("the pool is added");
    // Add a pool from the runner image: its row is there, and nothing says it was removed.
    let shown = crate::dockerpools::pools_on(&machine.config).expect("the pools read");
    assert_eq!(
        shown.pools.iter().map(|row| &row.name).collect::<Vec<_>>(),
        [pool],
    );
    assert!(
        crate::dockerpools::removed_on(machine)
            .expect("asked")
            .is_empty()
    );
    let runner = the_runner(machine, pool);
    assert_eq!(
        runner.prints("command -v claude || echo none").trim(),
        "none",
        "the runner image ships no harness"
    );

    step("a profile with a large settings folder");
    // Keep a profile with a large settings folder: all of it travels.
    let settings = tempfile::tempdir().expect("the profile's folder");
    let settings = settings.path().canonicalize().expect("its folder");
    a_large_settings_folder(&settings);
    the_desktops_profile(machine, &target.root, &settings);
    let clone = target.root.join("workspaces").join(WORKSPACE).join("web");
    std::fs::create_dir_all(&clone).expect("its clone");
    std::fs::write(clone.join("README.md"), "# web\n").expect("its file");
    a_repository(&clone);

    step("the runner fetches the harness");
    // Fetch the harness: asked of its row, the runner fetches it from the vendor's release, and
    // Claude Code itself then says it is signed out there.
    the_row_says(machine, pool, &Standing::SignedOut);
    the_settings_went_whole_to(&runner, &settings);

    step("a start while signed out");
    // A start while signed out starts nothing, and says what to do.
    let refused = ready_to_start(machine, &target.root, pool)
        .expect_err("a signed-out profile starts nothing");
    assert!(refused.contains("is not signed in on pool"), "{refused}");
    assert!(refused.contains("Sign in on pool"), "{refused}");

    step("a real Claude Code chat");
    // Start a real Claude Code chat.
    signed_in_on(&runner);
    the_row_says(machine, pool, &Standing::SignedIn);
    let (id, pane) = a_chat_runs(target, machine, pool, &a_chat(Some("Say hello."), None));
    pane.shows_within("Say hello.", LONG);
    let conversation = a_conversation_on(&runner);
    target.sessions.close(id).expect("it closes");

    step("a profile over its pool's limit");
    // Over the limit a start says what is needed and what to raise it to; the suggestion, applied
    // to the pool, takes it past what a runner stages by default, and the chat starts.
    let many = settings.join("skills/many");
    std::fs::create_dir_all(&many).expect("its folder");
    for one in 0..=MOST_DEFAULT_FILES {
        std::fs::write(many.join(format!("{one}.md")), "x").expect("it is written");
    }
    let (refused, over) = purlis_core::poollimits::attempt(|| {
        ready_to_start(machine, &target.root, pool).expect_err("it is over the limit")
    });
    let over = over.unwrap_or_else(|| panic!("a limit refused it: {refused}"));
    assert_eq!(over.pool, pool);
    let hit = over.hits[0];
    let raised = hit.suggested.expect("a value to raise it to");
    assert!(hit.needed > hit.in_force && raised >= hit.needed, "{hit:?}");
    purlis_core::runners::set_pool_limit(&machine.config, pool, hit.limit, Some(raised))
        .expect("it is saved to the pool");
    assert_eq!(
        purlis_core::runners::chosen_limits_of(&machine.config, pool)
            .expect("the pool reads")
            .get(hit.limit),
        Some(raised),
        "the value is the person's own"
    );
    ready_to_start(machine, &target.root, pool).expect("the raised limit holds it");
    assert_eq!(
        runner
            .prints(&format!(
                "find '{}/skills/many' -type f | wc -l",
                the_settings_on(&runner)
            ))
            .trim(),
        (MOST_DEFAULT_FILES + 1).to_string(),
        "all of it reached the runner"
    );
    let (id, pane) = a_chat_runs(
        target,
        machine,
        pool,
        &a_chat(Some("Past the limit."), None),
    );
    pane.shows_within("Past the limit.", LONG);
    target.sessions.close(id).expect("it closes");
    std::fs::remove_dir_all(&many).expect("the extra files go");
    purlis_core::runners::set_pool_limit(&machine.config, pool, hit.limit, None)
        .expect("back to the default");

    step("code over its pool's limit");
    // Over the limit on code nothing goes, and the suggestion, applied, starts the chat.
    use purlis_core::poollimits::{self, LimitId};
    let clone = target.root.join("workspaces").join(WORKSPACE).join("web");
    std::fs::write(clone.join("large.bin"), data(7, 3 << 20)).expect("its file");
    purlis_core::runners::set_pool_limit(&machine.config, pool, LimitId::CodeSize, Some(1))
        .expect("the limit is lowered");
    let (refused, hit) = poollimits::attempt(|| {
        target
            .sessions
            .open_named(
                None,
                &a_chat(Some("Past the code limit."), None),
                Hearing::default(),
                &|_| {},
            )
            .map(|_| ())
            .expect_err("the code is over the limit")
    });
    let hits = hit
        .unwrap_or_else(|| panic!("a limit refused it: {refused}"))
        .hits;
    let raised = hits[0].suggested.expect("a value to raise it to");
    assert_eq!(hits[0].limit, LimitId::CodeSize, "{refused}");
    purlis_core::runners::set_pool_limit(&machine.config, pool, LimitId::CodeSize, Some(raised))
        .expect("it is saved to the pool");
    let (id, pane) = a_chat_runs(
        target,
        machine,
        pool,
        &a_chat(Some("Past the code limit."), None),
    );
    pane.shows_within("Past the code limit.", LONG);
    target.sessions.close(id).expect("it closes");
    std::fs::remove_file(clone.join("large.bin")).expect("the file goes");
    purlis_core::runners::set_pool_limit(&machine.config, pool, LimitId::CodeSize, None)
        .expect("back to the default");

    step("the chat moves back");
    // Move it back here: its conversation and the work done there come with it.
    let on_the_runner = format!(
        "{}/workspaces/{WORKSPACE}/web",
        target.project_on_its_runner(&runner)
    );
    runner.runs(
        false,
        &format!("printf 'made there\\n' > '{on_the_runner}/there.txt'"),
        b"",
    );
    let moving = [Moving {
        workspace: WORKSPACE.to_owned(),
        profile: PROFILE.to_owned(),
        conversation: conversation.clone(),
    }];
    target
        .sessions
        .move_out(pool, &moving)
        .unwrap_or_else(|why| panic!("the chat moves back: {why}"));
    assert_eq!(
        std::fs::read_to_string(clone.join("there.txt")).expect("the work came back"),
        "made there\n"
    );
    let here = settings.join("projects");
    assert!(
        walkdir_finds(&here, &format!("{conversation}.jsonl")),
        "its conversation came back into {}",
        here.display()
    );

    step("the chat moves there again");
    // And there again: what was done here goes with it, and the chat goes on where it was.
    std::fs::write(clone.join("here.txt"), "made here\n").expect("its file");
    onrunner::ready_to_move_on(&machine.config, pool, PROFILE, &|kept| {
        keep(machine, pool, kept)
    })
    .unwrap_or_else(|why| panic!("the profile is ready for the move: {}", why.said()));
    target
        .sessions
        .move_in(pool, &moving)
        .unwrap_or_else(|why| panic!("the chat moves there: {why}"));
    assert_eq!(
        runner.prints(&format!("cat '{on_the_runner}/here.txt'")),
        "made here\n"
    );
    let (id, pane) = a_chat_runs(
        target,
        machine,
        pool,
        &a_chat(None, Some(conversation.clone())),
    );
    pane.shows_within("Say hello.", LONG);
    target.sessions.close(id).expect("it closes");

    step("the container is removed outside purlis");
    // Delete the container outside purlis: the pool's row says so, a start says what to do,
    // and it is made again with its sign-ins and its settings.
    let out =
        purlis_core::forklock::output(std::process::Command::new(machine.docker.program()).args([
            "rm",
            "--force",
            runner.container(),
        ]))
        .expect("docker runs");
    assert!(out.status.success(), "removed outside purlis: {out:?}");
    let removed = crate::dockerpools::removed_on(machine).expect("asked");
    assert_eq!(
        removed,
        [crate::dockerpools::PoolRemoved {
            name: pool.to_owned(),
            home_kept: true,
        }],
    );
    let refused =
        ready_to_start(machine, &target.root, pool).expect_err("nothing starts on it now");
    assert!(refused.contains("removed outside purlis"), "{refused}");

    let marked = purlis_core::runnertaint::pool_ran_unsandboxed(&machine.config, pool);
    let again = crate::dockerpools::make_again_on(machine, pool)
        .unwrap_or_else(|why| panic!("the runner is made again: {why}"));
    assert!(
        again.sign_ins_kept,
        "its home was there, so its sign-ins came (marked before the make: {marked})"
    );
    // Its home holds the first chat's conversation, so it is kept, held (#4859).
    assert_eq!(
        again.old_home,
        crate::dockerpools::OldHome::Held,
        "its home holds a conversation"
    );
    assert!(
        crate::dockerpools::removed_on(machine)
            .expect("asked")
            .is_empty()
    );
    let runner = the_runner(machine, pool);
    the_row_says(machine, pool, &Standing::SignedIn);
    the_settings_went_whole_to(&runner, &settings);
    // Once the runner made again keeps the pool's profile, as the window has it keep them, the
    // conversation is brought back to it, and the gone runner goes.
    let gone = purlis_core::runners::draining(&machine.config)
        .expect("read")
        .into_iter()
        .find(|kept| kept.held)
        .expect("the gone runner is kept, held");
    let brought =
        purlis_core::pools::bring_back(&machine.config, &machine.docker, gone.name(), None)
            .expect("the gone runner's conversations are brought back");
    assert_eq!(brought.left, 0, "{brought:?}");
    assert!(brought.removed.is_some_and(|removed| removed.forgotten));
    let (old_chat, old_pane) =
        a_chat_runs(target, machine, pool, &a_chat(Some("Hello again."), None));
    a_conversation_on(&runner);

    step("an update is followed");
    // Follow an update: new chats start on a runner of the new image, the old one keeps its
    // chat until it ends. Its conversations are then carried to the new one (#10753), and it is
    // removed with no press, its sign-ins following.
    let chats_on = |to: &ToARunner| crate::runnerlinks::chats_on(to);
    // What the runner holds is proved against this project's folder, as a window's own drain
    // proves it against each project the machine knows.
    let root = target.root.clone();
    let left_on = |to: &ToARunner| {
        crate::runnerlinks::repos_held_on(to).and_then(|listed| {
            crate::runnerlinks::left_of(
                listed,
                |held, unread| {
                    Ok(purlis_core::pools::left_beyond_a_fetch_in(
                        &[root.as_path()],
                        held,
                        unread,
                    ))
                },
                // The journey's runner is this build's, which lists what it holds.
                || Ok(Vec::new()),
            )
        })
    };
    let said = crate::poolfollow::follow_and_drain(
        machine,
        Some(next),
        &chats_on,
        &left_on,
        &crate::runnerlinks::repos_held_on,
    );
    assert!(
        said.iter()
            .any(|line| line.contains("starts its new chats on runner")),
        "{said:?}"
    );
    assert_eq!(crate::poolfollow::waiting_on(&machine.config, pool), 1);
    let followed = the_runner(machine, pool);
    assert_ne!(
        followed.container(),
        runner.container(),
        "a runner of its own"
    );
    assert_eq!(
        crate::dockerpools::pools_on(&machine.config)
            .expect("the pools read")
            .pools[0]
            .image,
        next.as_str(),
    );
    the_row_says(machine, pool, &Standing::SignedOut);
    the_settings_went_whole_to(&followed, &settings);
    let refused = ready_to_start(machine, &target.root, pool)
        .expect_err("a sign-in follows only once the old runner has drained");
    assert!(refused.contains("is not signed in on pool"), "{refused}");
    // Signed in there too, a start while the old runner drains just works: it runs on the pool's
    // runner, and the chat that stayed on the old one stays reachable (#4248).
    signed_in_on(&followed);
    the_row_says(machine, pool, &Standing::SignedIn);
    let conversations_on_the_old = || {
        runner.prints(&format!(
            "find '{}/projects' -name '*.jsonl' | wc -l",
            the_settings_on(&runner)
        ))
    };
    let before = conversations_on_the_old();
    let (during, during_pane) = a_chat_runs(
        target,
        machine,
        pool,
        &a_chat(Some("While it drains."), None),
    );
    during_pane.shows_within("While it drains.", LONG);
    // Each runner lists its own chat, as a look at it does: the new chat is on the pool's runner.
    let on_the_new = purlis_core::runners::runner_for(&machine.config, pool).expect("its runner");
    let chats_there = |kept: &purlis_core::runners::Kept| {
        crate::runnerlinks::chats_on(&ToARunner::of_kept(machine, kept).expect("a link to it"))
            .expect("it lists its chats")
    };
    let draining = purlis_core::runners::draining(&machine.config).expect("read");
    let (there_new, there_old) = (chats_there(&on_the_new), chats_there(&draining[0]));
    assert_eq!(
        (there_new, there_old),
        (1, 1),
        "the new chat runs on the pool's runner, and the draining one keeps its one chat"
    );
    assert_eq!(
        conversations_on_the_old(),
        before,
        "the draining runner starts no chat"
    );
    old_pane.shows_within("Hello again.", LONG);
    target
        .sessions
        .input(old_chat, b"\x1b")
        .expect("the chat on the draining runner is reached");
    target.sessions.close(old_chat).expect("it closes");
    let its_conversations = the_conversations_on(&runner);
    assert!(!its_conversations.is_empty(), "its chats left some");
    its_older_runner_goes(machine, &chats_on, &left_on);
    assert_eq!(crate::poolfollow::waiting_on(&machine.config, pool), 0);
    let carried = the_conversations_on(&followed);
    assert!(
        its_conversations.iter().all(|one| carried.contains(one)),
        "{its_conversations:?} are where Claude Code resumes them: {carried:?}"
    );
    assert_eq!(
        target.sessions.reconnecting(),
        Vec::<u32>::new(),
        "the old runner's going dims no chat on the new one"
    );
    target
        .sessions
        .input(during, b"\x1b")
        .expect("the chat on the new runner goes on");
    target.sessions.close(during).expect("it closes");
    assert_eq!(
        crate::dockerpools::removed_on(machine)
            .expect("asked")
            .len(),
        0,
        "the pool's own runner is there"
    );
    let out =
        purlis_core::forklock::output(std::process::Command::new(machine.docker.program()).args([
            "ps",
            "--all",
            "--quiet",
            "--filter",
            &format!("id={}", runner.container()),
        ]))
        .expect("docker runs");
    assert!(out.stdout.is_empty(), "the old runner's container is gone");
    the_row_says(machine, pool, &Standing::SignedIn);
    let (id, _pane) = a_chat_runs(
        target,
        machine,
        pool,
        &a_chat(Some("After the update."), None),
    );
    a_conversation_on(&followed);
    target.sessions.close(id).expect("it closes");

    step("an update with no chat running");
    // The plain way (#4248): nothing runs, and the project's link is still on the old runner. The
    // pool's runner is had to keep the profile as the window's row has it, through this machine's
    // own docker, which a look by itself does through the desktop's. The closed chats'
    // conversations are carried (#10753), the sign-ins follow, and a new chat just starts on it.
    crate::poolfollow::follow_and_drain(
        machine,
        Some(first),
        &|_| Ok(1),
        &left_on,
        &crate::runnerlinks::repos_held_on,
    );
    the_row_says(machine, pool, &Standing::SignedOut);
    let its_conversations = the_conversations_on(&followed);
    its_older_runner_goes(machine, &chats_on, &left_on);
    assert_eq!(crate::poolfollow::waiting_on(&machine.config, pool), 0);
    let updated = the_runner(machine, pool);
    let carried = the_conversations_on(&updated);
    assert!(
        its_conversations.iter().all(|one| carried.contains(one)),
        "{its_conversations:?} are where Claude Code resumes them: {carried:?}"
    );
    assert_ne!(
        updated.container(),
        followed.container(),
        "a runner of its own"
    );
    the_row_says(machine, pool, &Standing::SignedIn);
    let (id, pane) = a_chat_runs(
        target,
        machine,
        pool,
        &a_chat(Some("After a plain update."), None),
    );
    pane.shows_within("After a plain update.", LONG);
    let on_it = purlis_core::runners::runner_for(&machine.config, pool).expect("its runner");
    assert_eq!(
        crate::runnerlinks::chats_on(&ToARunner::of_kept(machine, &on_it).expect("a link to it"))
            .expect("it lists its chats"),
        1,
        "the chat runs on the new runner"
    );
    target.sessions.close(id).expect("it closes");

    step("a runner with only its home left");
    // A drain began and took its container, and not its home volume (#4298). Nothing is left to
    // ask, so a look only removes what is left.
    crate::poolfollow::follow_and_drain(
        machine,
        Some(next),
        &|_| Ok(1),
        &left_on,
        &crate::runnerlinks::repos_held_on,
    );
    let draining = purlis_core::runners::draining(&machine.config).expect("read");
    let old = draining.first().expect("the old runner drains");
    let locked = purlis_core::runners::lock(&machine.config);
    purlis_core::runners::note_locked(
        &machine.config,
        old.name(),
        |kept| kept.carried = true,
        &locked,
    )
    .expect("noted");
    drop(locked);
    let removed =
        purlis_core::forklock::output(std::process::Command::new(machine.docker.program()).args([
            "container",
            "rm",
            "--force",
            old.made.container.as_str(),
        ]))
        .expect("docker runs");
    assert!(removed.status.success(), "{removed:?}");
    let said = crate::poolfollow::follow_and_drain(
        machine,
        None,
        &|_| panic!("nothing is left to ask"),
        &|_| panic!("nothing is left to ask"),
        &crate::runnerlinks::repos_held_on,
    );
    assert!(
        said.iter().any(|line| line.contains("had no chat left")),
        "{said:?}"
    );
    assert_eq!(
        purlis_core::runners::draining(&machine.config)
            .expect("read")
            .len(),
        0,
        "{said:?}"
    );
}

/// Looks until the older runner is gone, with no press (#10753). A closed chat's branches come back
/// on a thread of their own, and the runner waits for them: the first look may find their fetch
/// still running.
fn its_older_runner_goes(
    machine: &Machine,
    chats_on: &dyn Fn(&ToARunner) -> Result<u32, String>,
    left_on: &dyn Fn(&ToARunner) -> Result<Vec<String>, String>,
) {
    let deadline = Instant::now() + LONG;
    loop {
        let said = crate::poolfollow::follow_and_drain(
            machine,
            None,
            chats_on,
            left_on,
            &crate::runnerlinks::repos_held_on,
        );
        let draining = purlis_core::runners::draining(&machine.config).expect("read");
        if draining.is_empty() {
            return;
        }
        assert!(
            draining.iter().all(|kept| !kept.held),
            "its conversations were not all carried: {said:?}"
        );
        assert!(Instant::now() < deadline, "it never went: {said:?}");
        std::thread::sleep(Duration::from_secs(1));
    }
}

/// Each transcript of the journey's profile on `runner`, by its place among them.
fn the_conversations_on(runner: &OnTheRunner) -> Vec<String> {
    runner
        .prints(&format!(
            "cd '{}/projects' && find . -name '*.jsonl'",
            the_settings_on(runner)
        ))
        .lines()
        .map(str::to_owned)
        .collect()
}

/// Whether `file` is anywhere under `folder`.
fn walkdir_finds(folder: &Path, file: &str) -> bool {
    std::fs::read_dir(folder).is_ok_and(|entries| {
        entries.filter_map(Result::ok).any(|entry| {
            entry.file_name() == file
                || (entry.file_type().is_ok_and(|kind| kind.is_dir())
                    && walkdir_finds(&entry.path(), file))
        })
    })
}

/// Run by the parity job, which names both images; elsewhere it runs nothing.
#[test]
fn in_a_docker_pool() {
    use purlis_core::dockerpool::{Image, PURLIS_RUNNER_IMAGE};
    let (Ok(image), Ok(next)) = (std::env::var(IMAGE), std::env::var(NEXT_IMAGE)) else {
        assert!(
            std::env::var_os(PARITY).is_none(),
            "{PARITY} is set and {IMAGE} names no runner image: the parity job built none"
        );
        return;
    };
    let scripts = tempfile::tempdir().expect("a folder for its docker");
    let docker = a_docker_of_the_jobs_registry(scripts.path());
    let (target, machine, pool) =
        a_window_on_a_pool_of(&format!("{PURLIS_RUNNER_IMAGE}@{image}"), docker);
    let next = Image::pinned(&format!("{PURLIS_RUNNER_IMAGE}@{next}")).expect("named by digest");
    let first = Image::pinned(&format!("{PURLIS_RUNNER_IMAGE}@{image}")).expect("named by digest");
    in_the_journey(&target, &machine, &pool, &next, &first);
}

/// **A window started again takes back its chats on a pool's runners** (#4271), each on a real
/// container: one on the pool's runner now, and one on a runner that drains after an update.
mod a_window_started_again {
    use super::*;

    #[test]
    fn in_a_docker_pool() {
        use purlis_core::dockerpool::{Image, PURLIS_RUNNER_IMAGE};
        let (Ok(image), Ok(next)) = (std::env::var(IMAGE), std::env::var(NEXT_IMAGE)) else {
            assert!(
                std::env::var_os(PARITY).is_none(),
                "{PARITY} is set and {IMAGE} names no runner image: the parity job built none"
            );
            return;
        };
        let scripts = tempfile::tempdir().expect("a folder for its docker");
        let docker = a_docker_of_the_jobs_registry(scripts.path());
        let (target, machine, pool, again) =
            a_window_again_on_a_pool_of(&format!("{PURLIS_RUNNER_IMAGE}@{image}"), docker);
        let next =
            Image::pinned(&format!("{PURLIS_RUNNER_IMAGE}@{next}")).expect("named by digest");
        let a_chat_that_answers = |said: &str| {
            let id = target
                .sessions
                .open(
                    None,
                    &a_shell(&format!(
                        "printf '{said}.'; read line; printf ' got %s.' \"$line\"; read line"
                    )),
                    &|_| {},
                )
                .expect("it starts on the runner");
            Pane::on(&target, id).shows_within(&format!("{said}."), LONG);
            id
        };

        // How far it got, read where it fails or runs out of time.
        let step = |what: &str| {
            use std::io::Write as _;
            let _ = writeln!(std::io::stderr(), "a window started again: {what}");
        };
        step("a chat starts on the pool's runner");
        let on_the_old = a_chat_that_answers("on the old");
        let chats_on = |to: &ToARunner| crate::runnerlinks::chats_on(to);
        // What the runner holds is proved against this project's folder, as a window's own drain
        // proves it against each project the machine knows.
        let root = target.root.clone();
        let left_on = |to: &ToARunner| {
            crate::runnerlinks::repos_held_on(to).and_then(|listed| {
                crate::runnerlinks::left_of(
                    listed,
                    |held, unread| {
                        Ok(purlis_core::pools::left_beyond_a_fetch_in(
                            &[root.as_path()],
                            held,
                            unread,
                        ))
                    },
                    // The journey's runner is this build's, which lists what it holds.
                    || Ok(Vec::new()),
                )
            })
        };
        let said = crate::poolfollow::follow_and_drain(
            &machine,
            Some(&next),
            &chats_on,
            &left_on,
            &crate::runnerlinks::repos_held_on,
        );
        assert_eq!(
            crate::poolfollow::waiting_on(&machine.config, &pool),
            1,
            "the old runner keeps its chat: {said:?}"
        );
        step("a chat starts on the runner the pool followed");
        let on_the_new = a_chat_that_answers("on the new");

        step("the window is cut and started again");
        again.cut();
        let back = again.sessions_of(&target.root);

        for (id, said) in [(on_the_new, "on the new"), (on_the_old, "on the old")] {
            step(&format!("the window looks for the chat {said}"));
            let deadline = Instant::now() + Duration::from_secs(60);
            while !back.left_running_in(id, None) {
                assert!(
                    Instant::now() < deadline,
                    "the window started again never found the chat {said}"
                );
                std::thread::sleep(Duration::from_secs(1));
            }
            assert_eq!(back.reattach(id, &|_| {}), Ok(id));
            let pane = Pane::of(&back, id);
            pane.shows_within(&format!("{said}."), LONG);
            back.input(id, b"hello\n").expect("typed to it");
            pane.shows_within(" got hello.", LONG);
        }
        back.close(on_the_old).expect("it closes");
        let deadline = Instant::now() + LONG;
        while crate::poolfollow::waiting_on(&machine.config, &pool) > 0 {
            let said = crate::poolfollow::follow_and_drain(
                &machine,
                None,
                &chats_on,
                &left_on,
                &crate::runnerlinks::repos_held_on,
            );
            assert!(Instant::now() < deadline, "it never drained: {said:?}");
            std::thread::sleep(Duration::from_secs(1));
        }
        let deadline = Instant::now() + LONG;
        while !purlis_core::runners::draining(&machine.config)
            .expect("read")
            .is_empty()
        {
            let said = crate::poolfollow::follow_and_drain(
                &machine,
                None,
                &chats_on,
                &left_on,
                &crate::runnerlinks::repos_held_on,
            );
            assert!(Instant::now() < deadline, "it was never removed: {said:?}");
            std::thread::sleep(Duration::from_secs(1));
        }
        back.close(on_the_new).expect("it closes");
    }
}

/// **A chat on a pool its workspace has left is taken back from there, and that pool is sent
/// nothing** (#4590), on a real container: the chat answers through a window started after the
/// setting moved, and a commit made since never reaches the runner.
mod a_chat_on_a_pool_its_workspace_left {
    use super::*;

    #[test]
    fn in_a_docker_pool() {
        use purlis_core::dockerpool::PURLIS_RUNNER_IMAGE;
        let Ok(image) = std::env::var(IMAGE) else {
            assert!(
                std::env::var_os(PARITY).is_none(),
                "{PARITY} is set and {IMAGE} names no runner image: the parity job built none"
            );
            return;
        };
        let scripts = tempfile::tempdir().expect("a folder for its docker");
        let docker = a_docker_of_the_jobs_registry(scripts.path());
        let (target, machine, pool, again) =
            a_window_again_on_a_pool_of(&format!("{PURLIS_RUNNER_IMAGE}@{image}"), docker);
        let root = target.root.clone();
        let step = |what: &str| {
            use std::io::Write as _;
            let _ = writeln!(std::io::stderr(), "a pool its workspace left: {what}");
        };
        let runs_on = |place: Option<&str>| {
            purlis_core::machine::update(&machine.config, |store| {
                store.remember(&root, 1);
                store
                    .set_chats_run_on(&root, WORKSPACE, place)
                    .expect("the setting");
            })
            .expect("the setting is kept");
        };

        step("a chat of the workspace starts on the pool's runner");
        runs_on(Some(pool.as_str()));
        again.cut();
        let window = again.sessions_of(&root).every_start_in(WORKSPACE);
        let id = window
            .open(
                None,
                &a_shell(
                    "printf 'on the pool.'; read line; printf ' got %s.' \"$line\"; read line",
                ),
                &|_| {},
            )
            .expect("it starts on the runner");
        Pane::of(&window, id).shows_within("on the pool.", LONG);
        window.chats_kept_settled();
        let head = || git(&root, &["rev-parse", "HEAD"]);
        let sent = head();

        step("the setting moves off the pool, and the project moves on here");
        runs_on(None);
        std::fs::write(root.join("since.txt"), "since the chat started\n").expect("written");
        git(&root, &["add", "since.txt"]);
        git(
            &root,
            &[
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "-q",
                "-m",
                "since",
            ],
        );
        let since = head();

        step("the window is cut and started again");
        again.cut();
        let back = again.routed_sessions_of(&root);
        assert_eq!(
            back.pool_for(Some(WORKSPACE), None),
            None,
            "it runs here now"
        );
        let deadline = Instant::now() + Duration::from_secs(60);
        while !back.left_running_in(id, Some(WORKSPACE)) {
            assert!(
                Instant::now() < deadline,
                "the window started again never found the chat"
            );
            std::thread::sleep(Duration::from_secs(1));
        }
        assert_eq!(back.pool_of(id).as_deref(), Some(pool.as_str()));
        assert_eq!(back.reattach(id, &|_| {}), Ok(id));
        let pane = Pane::of(&back, id);
        pane.shows_within("on the pool.", LONG);
        back.input(id, b"hello\n").expect("typed to it");
        pane.shows_within(" got hello.", LONG);

        step("what the runner holds of the project");
        let project = purlis_core::scaffold::planefile::id_to_hold_by(&root).expect("its id");
        let held = the_runner(&machine, &pool).prints(&format!(
            "git -C {}/{}/{project} rev-list --all",
            purlis_core::datahome::IN_A_RUNNER_CONTAINER,
            purlis_core::datahome::PROJECTS,
        ));
        assert!(held.contains(&sent), "the start sent it: {held}");
        assert!(
            !held.contains(&since),
            "the relaunch sent the pool code: {held}"
        );

        back.close(id).expect("it closes");
    }
}

/// **A runner stopped as it drained goes without a press, and its chats' conversations are on the
/// pool's runner** (#10753), on real containers: the home is read and copied from by containers of
/// the new image as Docker runs them, and each conversation lands where Claude Code resumes it.
mod a_stopped_runners_conversations_are_carried {
    use super::*;

    #[test]
    fn in_a_docker_pool() {
        let Some((image, next)) = the_journeys_images() else {
            return;
        };
        let scripts = tempfile::tempdir().expect("a folder for its docker");
        let docker = a_docker_of_the_jobs_registry(scripts.path());
        let (_target, machine, pool) = a_window_on_a_pool_of(&image, docker);
        are_carried(&machine, &pool, || moved_here(&machine, &next));
    }

    #[test]
    fn in_a_remote_docker_pool() {
        let Some((_target, machine, pool, _again)) = super::super::a_remote_docker_pool() else {
            return;
        };
        are_carried(&machine, &pool, || moved_there(&machine, &pool));
    }

    fn are_carried(machine: &Machine, pool: &str, moves: impl FnOnce()) {
        let old = the_runner(machine, pool);
        let old_kept = purlis_core::runners::runner_for(&machine.config, pool).expect("its runner");
        // A chat's transcript in a made profile's folder, its subagent's beside it, and one in
        // Claude Code's default folder: each where the harness keeps it.
        let conversations = [
            ".local/share/purlis/profiles/work/config/projects/-home-purlis-p/0b5e7c1d.jsonl",
            ".local/share/purlis/profiles/work/config/projects/-home-purlis-p/0b5e7c1d/subagents/agent-a.jsonl",
            ".claude/projects/-home-purlis-p/1c6f8d2e.jsonl",
        ];
        for conversation in conversations {
            let folder = Path::new(conversation).parent().expect("a folder");
            old.runs(
                false,
                &format!(
                    "umask 077 && mkdir -p \"$HOME/{}\" && cat > \"$HOME/{conversation}\"",
                    folder.display()
                ),
                format!("{{\"said\":\"{conversation}\"}}\n").as_bytes(),
            );
        }
        // The pool's runner has the profile's place, as once the window keeps the pool's profile
        // there. Claude Code's default folder is not there: a carry makes it.
        moves();
        let now = the_runner(machine, pool);
        assert_ne!(now.container(), old.container(), "a runner of its own");
        now.runs(
            false,
            "umask 077 && mkdir -p \"$HOME/.local/share/purlis/profiles/work/config\"",
            b"",
        );
        let docker = machine.for_pool(pool).expect("its engine answers").docker;
        docker.stop(&old_kept.made).expect("it stops");

        its_older_runner_goes(machine, &|to| crate::runnerlinks::chats_on(to), &|_| {
            Ok(Vec::new())
        });

        for conversation in conversations {
            assert_eq!(
                now.prints(&format!("cat \"$HOME/{conversation}\"")),
                format!("{{\"said\":\"{conversation}\"}}\n"),
                "each is where Claude Code resumes it on the new runner"
            );
        }
        assert!(
            purlis_core::runners::named(&machine.config, old_kept.name())
                .expect("read")
                .is_none()
        );
    }
}

/// **A stopped older runner held for its chats' conversations loses its build outputs and nothing
/// else** (#10754), on real containers: its home is cleared by a container of the pool's image, as
/// the engine runs it, over a chat's branch folder that the chat itself made its work in. **The home
/// is copied to a small disk of the test's own, filled to the floor**, where an ended chat's outputs
/// do not wait their hour: no test can move back when a file last changed. The machine's own disk is
/// never filled.
mod a_stopped_older_runner_loses_its_build_outputs_alone {
    use super::*;
    use crate::poolfollow::{Stopped, stopped_homes_cleared};
    use purlis_core::dockerpool::{Docker, Made};

    const CLONE: &str = "web";
    const TASK: &str = "fix-login-1a2b";

    /// A chat's program: it commits a file, leaves a tracked one changed and another untracked,
    /// and builds.
    const PROGRAM: &str = "#!/bin/sh\n\
        [ \"$1\" = login ] && [ \"$2\" = status ] && exit 0\n\
        for word in \"$@\"; do [ \"$word\" = --version ] && { echo 'codex-cli 0.147.0'; exit 0; }; done\n\
        echo done > task.txt\n\
        purlis worktree commit -m 'the task' task.txt || exit 1\n\
        echo '# changed' >> Cargo.toml\n\
        echo untracked > notes.md\n\
        mkdir -p target/debug && echo made > target/debug/made && echo 'BUILT.'\n\
        read line\n";

    /// How large the small disk is, in MiB.
    const DISK_MIB: u64 = 512;

    /// Leaves half of the floor, a tenth of the disk, free on the small disk, and refuses any other.
    const FILLS_THE_DISK: &str = r#"set -e
set -- $(df -P -B1 "$HOME" | tail -n 1)
[ "$2" -le 536870912 ] || { echo "not the small disk: $*" >&2; exit 1; }
[ "$4" -le $(($2 / 20)) ] || fallocate -l $(($4 - $2 / 20)) "$HOME/fills-the-disk""#;

    /// **A stopped runner's home on a small disk of its own**: a sized volume in memory, there while
    /// a container that only sleeps mounts it. The runner is kept with that home until this is
    /// dropped, which puts its own back and removes the disk, however the test ends.
    struct SmallDisk<'a> {
        docker: &'a Docker,
        config: &'a Path,
        own: Made,
        there: Made,
        keeps: String,
    }

    impl<'a> SmallDisk<'a> {
        fn of(docker: &'a Docker, config: &'a Path, own: &Made) -> SmallDisk<'a> {
            let volume = format!("{}-small-home", own.runner.container());
            let mut there = own.clone();
            there.runner = own
                .runner
                .clone()
                .named_as_kept(own.runner.tag().map(str::to_owned), Some(volume.clone()));
            let disk = SmallDisk {
                docker,
                config,
                own: own.clone(),
                there,
                keeps: format!("{volume}-keeps"),
            };
            let user = own.runner.user();
            let sized = format!("o=size={DISK_MIB}m,uid={0},gid={0},mode=0700", user.uid());
            ran(
                docker,
                &[
                    "volume",
                    "create",
                    "--driver",
                    "local",
                    "--opt",
                    "type=tmpfs",
                    "--opt",
                    "device=tmpfs",
                    "--opt",
                    &sized,
                    &volume,
                ],
            );
            let (user, image) = (user.spelled(), own.runner.image().as_str());
            let to = mount(&disk.there, own.runner.home());
            ran(
                docker,
                &[
                    "run",
                    "--detach",
                    "--rm",
                    "--name",
                    &disk.keeps,
                    "--network",
                    "none",
                    "--user",
                    &user,
                    "--mount",
                    &to,
                    "--entrypoint",
                    "sleep",
                    image,
                    "1200",
                ],
            );
            let from = format!("{},readonly", mount(own, "/from"));
            ran(
                docker,
                &[
                    "run",
                    "--rm",
                    "--network",
                    "none",
                    "--user",
                    &user,
                    "--mount",
                    &from,
                    "--mount",
                    &to,
                    "--entrypoint",
                    "cp",
                    image,
                    "-a",
                    "/from/.",
                    own.runner.home(),
                ],
            );
            disk.keep(&disk.there).expect("kept with the small disk");
            disk
        }

        fn keep(&self, made: &Made) -> Result<(), purlis_core::runners::Refused> {
            let locked = purlis_core::runners::lock(self.config);
            purlis_core::runners::note_locked(
                self.config,
                self.own.runner.name(),
                |kept| kept.made = made.clone(),
                &locked,
            )
        }
    }

    impl Drop for SmallDisk<'_> {
        fn drop(&mut self) {
            let _ = self.keep(&self.own);
            let volume = self.there.runner.volume();
            for words in [
                ["container", "rm", "--force", self.keeps.as_str()],
                ["volume", "rm", "--force", volume.as_str()],
            ] {
                if let Ok(mut command) = self.docker.command() {
                    let _ = purlis_core::forklock::output(command.args(words));
                }
            }
        }
    }

    fn mount(made: &Made, at: &str) -> String {
        format!("type=volume,source={},target={at}", made.runner.volume())
    }

    /// What `docker` prints for `words`.
    fn ran(docker: &Docker, words: &[&str]) -> String {
        let mut command = docker.command().expect("a bare docker command");
        let out = purlis_core::forklock::output(command.args(words)).expect("docker runs");
        assert!(out.status.success(), "{words:?}: {out:?}");
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    #[test]
    fn in_a_docker_pool() {
        // The image that carries the chat's program, as the one that ships does not. The pool
        // moves from it to the one that ships.
        let (Ok(image), Ok(next)) = (std::env::var(DOCKER_POOL_IMAGE), std::env::var(NEXT_IMAGE))
        else {
            assert!(
                std::env::var_os(PARITY).is_none(),
                "{PARITY} is set and {DOCKER_POOL_IMAGE} or {NEXT_IMAGE} names no runner image"
            );
            return;
        };
        let docker =
            Docker::at(std::env::var_os("DOCKER_POOL_TEST_DOCKER").unwrap_or("docker".into()));
        let (target, machine, pool, again) = a_window_again_on_a_pool_of(&image, docker);
        it_does(&target, &machine, &pool, &again, || {
            moved_to(&machine, &pool, &format!("{REGISTRY_NAME}@{next}"));
        });
    }

    #[test]
    fn in_a_remote_docker_pool() {
        let Some((target, machine, pool, again)) = super::super::a_remote_docker_pool() else {
            return;
        };
        it_does(&target, &machine, &pool, &again, || {
            moved_there(&machine, &pool)
        });
    }

    /// What `script` prints in `made`'s home, its runner stopped.
    fn in_its_home(docker: &Docker, made: &Made, script: &str) -> String {
        let (user, image) = (made.runner.user().spelled(), made.runner.image().as_str());
        let home = mount(made, made.runner.home());
        ran(
            docker,
            &[
                "run",
                "--rm",
                "--network",
                "none",
                "--user",
                &user,
                "--mount",
                &home,
                "--entrypoint",
                "sh",
                image,
                "-c",
                script,
            ],
        )
    }

    fn it_does(
        target: &Target,
        machine: &Machine,
        pool: &str,
        again: &AWindowAgain,
        moves: impl FnOnce(),
    ) {
        let old = purlis_core::runners::runner_for(&machine.config, pool).expect("its runner");
        let docker = machine.for_pool(pool).expect("its engine answers").docker;

        // The person's clone, and the branch folder a chat works in on the runner.
        let clone = target.root.join("workspaces").join(WORKSPACE).join(CLONE);
        std::fs::create_dir_all(&clone).expect("its clone");
        git(&clone, &["init", "-q", "-b", "main"]);
        git(&clone, &["config", "user.name", "Person"]);
        git(&clone, &["config", "user.email", "person@example.invalid"]);
        git(&clone, &["config", "commit.gpgsign", "false"]);
        std::fs::write(clone.join("Cargo.toml"), "[workspace]\n").expect("written");
        std::fs::write(clone.join(".gitignore"), "target/\n").expect("written");
        git(&clone, &["add", "."]);
        git(&clone, &["commit", "-q", "-m", "one"]);
        let trees = target.root.join("workspaces").join(WORKSPACE);
        let tree = trees.join(".worktrees").join(CLONE).join(TASK);
        std::fs::create_dir_all(tree.parent().expect("a parent")).expect("its folder");
        let cut = tree.display().to_string();
        git(&clone, &["worktree", "add", "-q", "-b", TASK, &cut]);
        let bin = tempfile::tempdir().expect("a folder for the harness");
        let program = stand_in::program(bin.path(), "codex", PROGRAM);
        a_profile_of(target, "codex", "work", &program);

        let id = target
            .sessions
            .open_named(
                None,
                &Named {
                    workspace: Some(WORKSPACE.to_owned()),
                    folder: Some(tree),
                    ..named("the task", false)
                },
                purlis_core::sandbox::plan::Hearing::default(),
                &|_| {},
            )
            .expect("the task starts on the runner")
            .number;
        Pane::on(target, id).shows_within("BUILT.", LONG);
        target.sessions.close(id).expect("it closes");
        again.cut();

        // A conversation and a sign-in, where a harness keeps them.
        let kept = [
            ".local/share/purlis/profiles/work/config/projects/-home-purlis-p/0b5e7c1d.jsonl",
            ".local/share/purlis/profiles/work/config/.credentials.json",
        ];
        let runner = the_runner(machine, pool);
        for file in kept {
            let folder = Path::new(file).parent().expect("a folder").display();
            runner.runs(
                false,
                &format!("umask 077 && mkdir -p \"$HOME/{folder}\" && cat > \"$HOME/{file}\""),
                file.as_bytes(),
            );
        }

        moves();
        purlis_core::pools::hold(&machine.config, old.name()).expect("held");
        docker.stop(&old.made).expect("it stops");
        let disk = SmallDisk::of(&docker, &machine.config, &old.made);
        in_its_home(&docker, &disk.there, FILLS_THE_DISK);

        let project =
            purlis_core::scaffold::planefile::id_to_hold_by(&target.root).expect("its id");
        // Words of a shell: its data home is a pattern, which quotes would keep as it is.
        let folder = format!(
            "{}/{}/{project}/workspaces/{WORKSPACE}/.worktrees/{CLONE}/{TASK}",
            purlis_core::datahome::IN_A_RUNNER_CONTAINER,
            purlis_core::datahome::PROJECTS,
        );
        let work = format!(
            "cd {folder} && git rev-parse HEAD '{TASK}' && git log -1 --format=%s && \
             git status --porcelain && cat task.txt Cargo.toml notes.md && \
             cd \"$HOME\" && cat '{}' '{}' && ls fills-the-disk",
            kept[0], kept[1]
        );
        let built = format!("ls -d {folder}/target 2>/dev/null || echo none");
        let before = in_its_home(&docker, &disk.there, &work);
        assert!(
            before.contains("the task\n M Cargo.toml\n?? notes.md\n"),
            "{before}"
        );
        assert_ne!(in_its_home(&docker, &disk.there, &built).trim(), "none");

        let said = stopped_homes_cleared(machine, Stopped::Draining);

        assert!(
            said.iter()
                .any(|line| line.contains("build outputs are cleared")),
            "{said:?}"
        );
        assert_eq!(in_its_home(&docker, &disk.there, &built).trim(), "none");
        assert_eq!(
            in_its_home(&docker, &disk.there, &work),
            before,
            "its branch, its uncommitted files, its conversation and its sign-in are as they were"
        );
        assert_eq!(
            stopped_homes_cleared(machine, Stopped::Draining),
            Vec::<String>::new(),
            "once a stop"
        );
        drop(disk);

        // The runner starts while a clearing has its home: the clearing goes first.
        let with = purlis_core::runners::runner_for(&machine.config, pool).expect("its runner");
        let label = purlis_core::runners::desktop_label(&machine.config);
        let args = with.made.clear_home_args(&old.made, &label);
        ran(
            &docker,
            &args.iter().map(String::as_str).collect::<Vec<_>>(),
        );
        let resumed = docker.resumed(&old.made).expect("it starts");
        assert!(resumed.started);
        let names = ran(
            &docker,
            &["container", "ls", "--all", "--format", "{{.Names}}"],
        );
        assert!(
            !names.lines().any(|name| name == old.made.clear_container()),
            "neither the clearing nor the start's hold is left: {names}"
        );
    }
}

/// **A start whose answer was lost does not cost a pool its sign-ins** (#10845), on a real
/// container: it is paused as a chat's start is sent to it, for longer than a link lives unheard,
/// so the answer is lost. The pool is untrusted then, and trusted again on the same runner once
/// that has said what the start did.
mod a_lost_start_is_checked {
    use super::*;
    use purlis_core::runnertaint::{Standing, pool_ran_unsandboxed, standing};

    /// The pool's container paused, and unpaused however the test ends.
    struct Paused<'a> {
        docker: &'a purlis_core::dockerpool::Docker,
        container: String,
    }

    impl Paused<'_> {
        fn asks(&self, verb: &str) -> bool {
            purlis_core::forklock::output(
                self.docker
                    .command()
                    .expect("a docker command")
                    .args([verb, &self.container]),
            )
            .is_ok_and(|said| said.status.success())
        }
    }

    impl Drop for Paused<'_> {
        fn drop(&mut self) {
            if !self.asks("unpause") {
                tracing::warn!("{} was not unpaused", self.container);
            }
        }
    }

    #[test]
    fn in_a_docker_pool() {
        let Ok(image) = std::env::var(DOCKER_POOL_IMAGE) else {
            assert!(
                std::env::var_os(PARITY).is_none(),
                "{PARITY} is set and {DOCKER_POOL_IMAGE} names no runner image: the parity job built none"
            );
            return;
        };
        let docker = purlis_core::dockerpool::Docker::at(
            std::env::var_os("DOCKER_POOL_TEST_DOCKER").unwrap_or("docker".into()),
        );
        let (target, machine, pool, _again) = a_window_again_on_a_pool_of(&image, docker);
        let bin = tempfile::tempdir().expect("a folder for the harness");
        let harness =
            stand_in::claude_code(bin.path(), "claude", "#!/bin/sh\nprintf 'UP.'\nread line\n");
        // A harness chat, which a runner starts inside its sandbox: a bare shell has none there.
        a_profile(&target, "work", &harness);
        let first = target
            .sessions
            .open_named(
                None,
                &named("start here", false),
                Hearing::default(),
                &|_| {},
            )
            .expect("it starts on the runner")
            .number;
        Pane::on(&target, first).shows_within("UP.", LONG);
        assert_eq!(standing(&machine.config, &pool), None, "it is sandboxed");
        let container = the_runner(&machine, &pool).container().to_owned();

        let paused: Mutex<Option<Paused<'_>>> = Mutex::new(None);
        // Announced once all a start asks of the runner before it is sent is answered.
        let pauses = |_: u32| {
            let pausing = Paused {
                docker: &machine.docker,
                container: container.clone(),
            };
            assert!(pausing.asks("pause"), "the runner is paused");
            *paused.lock().expect("the pause") = Some(pausing);
        };
        target
            .sessions
            .open_named(
                None,
                &named("carry on here", false),
                Hearing::default(),
                &pauses,
            )
            .expect_err("a paused runner answers no start");
        // As the start fails, with nothing in between.
        assert!(
            matches!(
                standing(&machine.config, &pool),
                Some(Standing::Checking(_))
            ),
            "its lost start is being checked: {:?}",
            standing(&machine.config, &pool)
        );
        assert!(
            pool_ran_unsandboxed(&machine.config, &pool),
            "no sign-in there while it is not known"
        );

        drop(paused.lock().expect("the pause").take());
        let deadline = Instant::now() + LONG;
        while let Some(still) = standing(&machine.config, &pool) {
            assert!(
                matches!(still, Standing::Checking(_)) && Instant::now() < deadline,
                "the runner did not say what the start did: {still:?}"
            );
            std::thread::sleep(Duration::from_millis(500));
        }
        assert_eq!(
            the_runner(&machine, &pool).container(),
            container,
            "on the runner it had, not one made again"
        );
    }
}
