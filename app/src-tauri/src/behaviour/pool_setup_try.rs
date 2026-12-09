// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Try it, the whole of it, on a real Docker pool** (#4977, #4483): a project's window presses
//! Try it as Pool setup's last step does (`poolsetuptab::try_it`). It chooses the profile whose
//! harness reports its start, starts a chat in a workspace that runs its chats on this machine,
//! routed to the pool by the start's own `runs_on` alone, hears the harness's `SessionStart` hook
//! cross from the runner (ADR 0076, nothing printed is read), closes the chat and keeps that it
//! started in `pool-setup.json`. The harness waits before it reports its start, so Try it looks
//! for the chat in the host's running list first, and a pool's host that didn't list it yet would
//! end the try. Run by the parity job.
//!
//! **Then its forge lines** (#8288, #8734): with the chat closed, Try it runs a Probe on the same
//! runner, whose `gh api user` and dry-run `git push` go through the desktop's route, and reads
//! its exit into two lines. Where this process runs no forge routes, as the app does with no
//! sign-in, the pool's runner keeps its token connection and the lines say so
//! ([`in_a_docker_pool`]). Where it runs them, they go to a stand-in forge behind the desktop's
//! own listener (`crates/fake-forge`, journey J4's, through `CoreListenerTo`), which answers both
//! ([`the_forge_answers`]), refuses the person's `gh` call ([`gh_is_refused`]) or refuses the
//! push ([`the_push_is_refused`]); or the chat leaves the runner's clone with no commit, so the
//! Probe cannot set its push up ([`the_clone_has_no_commit`]). The chat makes the same two calls
//! itself first, so a chat on the pool is proved as a Probe is. The container reaches no forge of
//! its own: every call it makes crosses the link to this desktop.

use super::*;

use purlis_core::forge::proxy::listener::{
    Upstream, UpstreamError, UpstreamRequest, UpstreamResponse,
};

/// The workspace Try it starts its chat in: one set to run its chats on this machine, so only
/// the start's own choice of the pool puts it on the runner.
const WORKSPACE: &str = "app";

/// The workspace's clone the Probe pushes from, of the stand-in forge's one repository.
const CLONE: &str = "web";

/// The Claude Code profile Try it has to choose.
const PROFILE: &str = "work";

/// The project's default, a Codex profile, which doesn't report its chat's start.
const QUIET: &str = "quiet";

/// What the harness leaves on the runner's container once it runs there, and nowhere else.
const RAN_ON_THE_RUNNER: &str = "/tmp/try-it-ran-in-a-container";

/// The person's sign-in, which only the stand-in forge may see.
const SIGN_IN: &str = "TryItFORGEtoken-8288";

/// The person's account on `github.com`.
const ACCOUNT: &str = "01TRYITACCOUNT";

/// What the stand-in forge refuses, or what the chat leaves the Probe.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Refuses {
    Nothing,
    /// The person's `gh api user`: as a forge refuses an ended sign-in.
    Gh,
    /// Git's push to the repository: as a forge refuses a sign-in that may not push there.
    Push,
    /// Nothing, and the chat leaves the runner's clone with no commit, so the Probe there cannot
    /// set its push up (exit 30): the forge is not at fault.
    NothingButTheCloneHasNoCommit,
}

/// **Try it on a Docker pool, its forge lines on the token connection** (#8288): this process
/// runs no forge routes, so the pool's runner keeps its own, and no line claims the person's
/// sign-in is used there.
#[test]
fn in_a_docker_pool() {
    let Some(Tried { tried, .. }) = tried_on_a_pool(None) else {
        return;
    };
    assert_eq!(
        tried.forge,
        crate::poolsetuptab::forge_lines_unchecked(crate::poolsetuptab::POOL_ON_A_TOKEN_CONNECTION),
        "the pool's runner is on its token connection, and says so"
    );
}

/// **Both lines pass where the forge answers** (#8288, #8734): `gh api user` and the dry-run push
/// went through the desktop's route with the person's sign-in, and nothing was pushed.
#[cfg(feature = "forge-wiring")]
mod the_forge_answers {
    use super::*;

    #[test]
    fn in_a_docker_pool() {
        let Some(Tried { tried, asked }) = tried_on_a_pool(Some(Refuses::Nothing)) else {
            return;
        };
        assert_eq!(
            verdicts(&tried.forge),
            [("gh works as your sign-in", "ok"), (PUSH_WORKS, "ok")],
            "both forge lines passed: {:?}",
            tried.forge
        );
        // The chat's own two calls, then the Probe's, each through the desktop's route.
        assert_eq!(
            gh_and_push_reads(&asked),
            (2, 2),
            "the chat and the Probe each asked gh api user and git's push read: {asked:#?}"
        );
    }
}

/// **The gh line fails where the forge refuses the person's call** (#8288): the Probe exits 10,
/// and the push, never tried, is not checked.
#[cfg(feature = "forge-wiring")]
mod gh_is_refused {
    use super::*;

    #[test]
    fn in_a_docker_pool() {
        let Some(Tried { tried, .. }) = tried_on_a_pool(Some(Refuses::Gh)) else {
            return;
        };
        assert_eq!(
            verdicts(&tried.forge),
            [
                ("gh failed on the pool's runner", "missing"),
                ("git push wasn't checked", "skip")
            ],
            "gh failed and the push was not tried: {:?}",
            tried.forge
        );
    }
}

/// **The push line fails where the forge refuses the push** (#8288): `gh` passed, and the Probe
/// exits 20.
#[cfg(feature = "forge-wiring")]
mod the_push_is_refused {
    use super::*;

    #[test]
    fn in_a_docker_pool() {
        let Some(Tried { tried, .. }) = tried_on_a_pool(Some(Refuses::Push)) else {
            return;
        };
        assert_eq!(
            verdicts(&tried.forge),
            [
                ("gh works as your sign-in", "ok"),
                (
                    "git push to acme/app failed on the pool's runner",
                    "missing"
                )
            ],
            "gh passed and the push failed: {:?}",
            tried.forge
        );
    }
}

/// **The push line is not checked where the runner's clone has no commit** (#8288): `gh`
/// passed, and the Probe exits 30, which says nothing of the forge.
#[cfg(feature = "forge-wiring")]
mod the_clone_has_no_commit {
    use super::*;

    #[test]
    fn in_a_docker_pool() {
        let Some(Tried { tried, .. }) =
            tried_on_a_pool(Some(Refuses::NothingButTheCloneHasNoCommit))
        else {
            return;
        };
        assert_eq!(
            verdicts(&tried.forge),
            [
                ("gh works as your sign-in", "ok"),
                ("git push wasn't checked", "skip")
            ],
            "gh passed and the push could not be set up: {:?}",
            tried.forge
        );
        assert!(
            tried.forge[1]
                .more
                .as_deref()
                .is_some_and(|why| why.contains("couldn't set the push up")),
            "the push line says the runner could not set it up: {:?}",
            tried.forge
        );
    }
}

/// The push line's title where it passed.
const PUSH_WORKS: &str = "git push to acme/app works (a dry run, nothing pushed)";

/// Each forge line's title and verdict.
fn verdicts(lines: &[crate::poolsetuptab::PoolSetupCheck]) -> Vec<(&str, &str)> {
    lines
        .iter()
        .map(|line| (line.title.as_str(), line.verdict.as_str()))
        .collect()
}

/// **Try it on a pool of this run's runner image**, its forge lines proved through a stand-in
/// forge refusing what `forge` says, or on the token connection where it is none. Checks what
/// holds for every case: the chat ran on the runner, is closed and its start kept, and nothing of
/// the Probe is left, here or there. None where no runner image is named outside the parity job.
fn tried_on_a_pool(forge: Option<Refuses>) -> Option<Tried> {
    let Ok(image) = std::env::var(super::DOCKER_POOL_IMAGE) else {
        assert!(
            std::env::var_os(super::PARITY).is_none(),
            "{} is set and {} names no runner image: the parity job built none",
            super::PARITY,
            super::DOCKER_POOL_IMAGE
        );
        return None;
    };
    let docker = purlis_core::dockerpool::Docker::at(
        std::env::var_os("DOCKER_POOL_TEST_DOCKER").unwrap_or("docker".into()),
    );
    let (target, machine, pool, again) = super::a_window_again_on_a_pool_of(&image, docker);
    let root = target.root.clone();
    let runner = target.runner.as_ref().expect("a runner's target");
    let step = |what: &str| {
        use std::io::Write as _;
        let _ = writeln!(std::io::stderr(), "Try it, whole: {what}");
    };

    step("a workspace that runs its chats on this machine, and a Claude Code profile");
    let folder = root.join("workspaces").join(WORKSPACE);
    std::fs::create_dir_all(&folder).expect("its folder");
    std::fs::write(folder.join("workspace.md"), format!("# {WORKSPACE}\n")).expect("written");
    {
        use std::io::Write as _;
        let mut ignores = std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(root.join(".gitignore"))
            .expect("its ignores");
        writeln!(ignores, "/{}", purlis_core::profiles::LOCAL_FILE).expect("its ignores");
        // The workspace's clone is a repository of its own, as a workspace's clones are.
        writeln!(ignores, "/workspaces/{WORKSPACE}/{CLONE}/").expect("its ignores");
    }
    super::git(&root, &["add", "workspaces", ".gitignore"]);
    let commit = |dir: &Path, message: &str| {
        super::git(
            dir,
            &[
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
                "commit",
                "-q",
                "-m",
                message,
            ],
        )
    };
    commit(&root, "a workspace");
    // The clone the Probe pushes from: one commit, its origin the stand-in's repository.
    let clone = folder.join(CLONE);
    std::fs::create_dir_all(&clone).expect("the clone's folder");
    super::git(&clone, &["init", "-q", "-b", "main"]);
    std::fs::write(clone.join("README.md"), "web\n").expect("written");
    super::git(&clone, &["add", "README.md"]);
    commit(&clone, "one");
    super::git(
        &clone,
        &["remote", "add", "origin", "https://github.com/acme/app.git"],
    );
    purlis_core::machine::update(&machine.config, |store| {
        store.remember(&root, 1);
        store
            .set_chats_run_here(&root, WORKSPACE)
            .expect("the workspace's setting");
    })
    .expect("kept");

    // The desktop's forge routes, as the app's setup makes them, with the stand-in forge behind
    // its listener, the person's sign-in in memory and the one repository recorded for the
    // project; the runner's pairing is read from the machine store the pool was added in.
    let routes = tempfile::Builder::new()
        .prefix("fr")
        .tempdir_in("/tmp")
        .expect("the routes' folder");
    #[cfg(feature = "forge-wiring")]
    let stand_in = forge.map(|refuses| {
        let forge = tempfile::tempdir().expect("the stand-in forge's folder");
        let fake = fake_forge::FakeForge::new(forge.path());
        fake.expect_token(SIGN_IN);
        let seams = crate::forgeroute::Seams {
            listener: Arc::new(crate::forgeroute::prod::CoreListenerTo(Arc::new(
                Refusing {
                    fake: Arc::clone(&fake),
                    refuses,
                },
            ))),
            credentials: Arc::new(SignedIn),
            recorded: Arc::new(OneRepo {
                clone: clone.clone(),
            }),
            runner_link: Arc::new(crate::forgeroute::pairings::DesktopPairings::from_store(
                &machine.config,
            )),
            ..crate::forgeroute::Seams::stubs()
        };
        crate::forgeroute::install_for_a_test(
            routes.path().to_path_buf(),
            PathBuf::from(purlis()),
            seams,
        );
        (forge, fake)
    });
    #[cfg(not(feature = "forge-wiring"))]
    assert!(
        forge.is_none(),
        "a build without forge routes has no stand-in forge"
    );

    // Claude Code's start, as its hook reports it, a while after it is spawned, and only where
    // it runs in a container: Docker writes `/.dockerenv` in every container it runs. The wait
    // is far past Try it's first look at the host's running list (half a second after its start
    // returns), so a pool's host that didn't list the chat yet ends the try first.
    // Where the desktop runs forge routes, the chat makes the same two calls a Probe makes, in
    // its own sandbox on the runner, so a chat is proved as well as a Probe (#8734): what it
    // prints is not read, and the stand-in forge says what reached it.
    let chat_calls = match forge {
        None => String::new(),
        Some(refuses) => format!(
            "[ -e /.dockerenv ] && {{ gh api user >/dev/null 2>&1; \
             git -C {CLONE} push --dry-run origin HEAD:refs/heads/purlis-chat >/dev/null 2>&1; }}\n{}",
            if refuses == Refuses::NothingButTheCloneHasNoCommit {
                format!("[ -e /.dockerenv ] && git -C {CLONE} update-ref -d refs/heads/main\n")
            } else {
                String::new()
            }
        ),
    };
    let bin = tempfile::tempdir().expect("a folder for the harness");
    let harness = stand_in::claude_code(
        bin.path(),
        "claude",
        &format!(
            "#!/bin/sh\n[ -e /.dockerenv ] && : > {RAN_ON_THE_RUNNER}\n{chat_calls}sleep 5\n\
             PURLIS_HARNESS=claude '{}' hook sessionstart </dev/null\nread line\n",
            purlis()
        ),
    );
    a_profile(&target, PROFILE, &harness);
    // The project's default is a Codex profile, whose harness doesn't say when its chat has
    // started, so Try it has to pass over it for the Claude Code one. The pool keeps only that
    // one, as its Sign-ins step does, and the runner's `claude auth status` says it is signed in
    // (`tests/parity/runner.Dockerfile`).
    let quiet = stand_in::program(bin.path(), "codex", "#!/bin/sh\nread line\n");
    // Written whole, as `a_profile` writes `work`, with the default and the Codex one beside it.
    std::fs::write(
        root.join(purlis_core::profiles::LOCAL_FILE),
        format!(
            "[harness]\ndefault = \"{QUIET}\"\n\n[harness.{PROFILE}]\nkind = \"claude\"\n\
             command = [{:?}]\n\n[harness.{QUIET}]\nkind = \"codex\"\ncommand = [{:?}]\n",
            harness.display().to_string(),
            quiet.display().to_string()
        ),
    )
    .expect("its profiles");
    let declared = purlis_core::profiles::current(&root);
    for name in [PROFILE, QUIET] {
        purlis_core::profiletrust::record_launched(
            &root,
            name,
            &purlis_core::profiletrust::fingerprint(declared.get(name).expect("declared")),
        )
        .expect("approved");
    }
    purlis_core::runners::set_pool_profiles(&machine.config, &pool, Some(vec![PROFILE.to_owned()]))
        .expect("the pool keeps the profile");

    step("the project, held as the window holds it, its chats routed as the settings say");
    again.cut();
    let again = Arc::new(again);
    let planes = crate::planes::Planes::telling(
        Arc::new(|_| {}),
        crate::Shipped::default(),
        Some(machine.config.clone()),
    )
    .running_sessions_on(Arc::new({
        let again = Arc::clone(&again);
        move |_, root: &Path| Box::new(again.routed_sessions_of(root)) as Box<dyn SessionHost>
    }))
    .hearing_hooks_through_the_host()
    .keeping_pools_in(Some(machine.config.clone()));
    let plane = planes.open(&root);
    let held = planes.held(&plane).expect("the project is held");

    step("Try it");
    let tried = crate::poolsetuptab::try_it(
        &held,
        &machine.config,
        Some(&machine.docker),
        &pool,
        Some(WORKSPACE),
    )
    .expect("Try it answers");
    // Readied as the runner judges it (#2446), so on a Linux desktop, where a sandboxed Claude
    // Code chat runs only on a sandbox-only profile (ADR 0067 as amended 2026-11-10), the pool's
    // `work` is tried as it is everywhere else.
    assert!(
        tried.failed.is_none() && !tried.cancelled,
        "Try it passed: {tried:?}"
    );
    // A pool on this machine has no link to another to measure (#6272).
    assert_eq!(tried.link, None);
    assert_eq!(tried.workspace.as_deref(), Some(WORKSPACE));

    step("its chat ran on the pool's runner, is closed, and its start is kept");
    assert_eq!(
        runner
            .prints(&format!(
                "if [ -e {RAN_ON_THE_RUNNER} ]; then echo there; fi"
            ))
            .trim(),
        "there",
        "the chat ran on the pool's runner, by the start's choice alone"
    );
    assert_eq!(
        held.chats().sessions().running(),
        Vec::<u32>::new(),
        "Try it's chat is closed, and its Probe is no chat"
    );
    let kept = purlis_core::poolsetup::read_choices(&machine.config).expect("pool-setup.json");
    assert!(
        kept.tried.contains_key(&pool),
        "pool-setup.json keeps that a chat started on {pool}: {:?}",
        kept.tried
    );

    #[cfg_attr(not(feature = "forge-wiring"), allow(unused_mut))]
    let mut asked = Vec::new();
    #[cfg(feature = "forge-wiring")]
    if let Some((_forge, fake)) = &stand_in {
        step("the Probe's route is gone, and every call it made carried the person's sign-in");
        let left: Vec<_> = std::fs::read_dir(routes.path())
            .expect("the routes' folder")
            .filter_map(Result::ok)
            .map(|entry| entry.file_name())
            .collect();
        assert!(left.is_empty(), "the Probe's route is let go of: {left:?}");
        let seen = fake.seen();
        assert!(
            !seen.is_empty(),
            "the Probe's calls reached the stand-in forge"
        );
        for request in seen.iter() {
            assert!(
                request.headers.iter().any(|(name, value)| {
                    name.eq_ignore_ascii_case("authorization")
                        && fake_forge::authorization_carries(value, SIGN_IN)
                }),
                "{} {} carried the person's sign-in",
                request.method,
                request.url
            );
            assert!(
                !(request.method == "POST" && request.url.contains("git-receive-pack")),
                "a dry run pushes nothing: {}",
                request.url
            );
        }
        asked = seen
            .iter()
            .map(|request| format!("{} {}", request.method, request.url))
            .collect();
        drop(seen);
        assert_eq!(
            fake.unknown(),
            Vec::<String>::new(),
            "nothing unknown asked"
        );
    }
    drop(held);
    planes.close(&plane).expect("the project is let go");
    Some(Tried { tried, asked })
}

/// What Try it said, and what reached the stand-in forge, as `<method> <url>`, in order.
struct Tried {
    tried: crate::poolsetuptab::PoolSetupTried,
    #[cfg_attr(not(feature = "forge-wiring"), allow(dead_code))]
    asked: Vec<String>,
}

/// How many of `asked` were `gh api user`, and how many git's read of where it may push.
#[cfg(feature = "forge-wiring")]
fn gh_and_push_reads(asked: &[String]) -> (usize, usize) {
    let count = |what: &dyn Fn(&str) -> bool| asked.iter().filter(|one| what(one)).count();
    (
        count(&|one| one.starts_with("GET ") && one.ends_with("api.github.com/user")),
        count(&|one| {
            one.starts_with("GET ")
                && one.contains("acme/app.git/info/refs")
                && one.ends_with("service=git-receive-pack")
        }),
    )
}

/// **The stand-in forge, refusing what the case says**: `fake-forge` answers everything else.
#[cfg(feature = "forge-wiring")]
struct Refusing {
    fake: Arc<fake_forge::FakeForge>,
    refuses: Refuses,
}

#[cfg(feature = "forge-wiring")]
impl Upstream for Refusing {
    fn send(&self, request: UpstreamRequest) -> Result<UpstreamResponse, UpstreamError> {
        let refused = match self.refuses {
            Refuses::Nothing => None,
            Refuses::Gh if request.url.ends_with("api.github.com/user") => Some(401),
            Refuses::Push if request.url.contains("service=git-receive-pack") => Some(403),
            Refuses::Gh | Refuses::Push | Refuses::NothingButTheCloneHasNoCommit => None,
        };
        let Some(status) = refused else {
            return self.fake.send(request);
        };
        let body = br#"{"message":"Refused by the stand-in forge"}"#.to_vec();
        Ok(UpstreamResponse {
            status,
            headers: vec![
                ("Content-Type".into(), "application/json".into()),
                ("Content-Length".into(), body.len().to_string()),
            ],
            body: Box::new(std::io::Cursor::new(body)),
        })
    }
}

/// The person's sign-in, in memory, where the app reads its keyring.
#[cfg(feature = "forge-wiring")]
struct SignedIn;

#[cfg(feature = "forge-wiring")]
impl crate::forgeroute::Credentials for SignedIn {
    fn credential(
        &self,
        _: &str,
        account: &str,
    ) -> Result<purlis_core::forge::proxy::Credential, crate::forgeroute::SignInFailure> {
        Ok(purlis_core::forge::proxy::Credential {
            token_kind: purlis_core::forge::proxy::TokenKind::Oauth,
            secret: purlis_core::secrets::keyring::Secret::new(SIGN_IN.to_owned()),
            account: Some(account.to_owned()),
        })
    }
    fn check(&self, _: &str, _: &str) -> Result<(), crate::forgeroute::SignInFailure> {
        Ok(())
    }
}

/// **The project's record of its repositories**: the stand-in's `acme/app`, served from the
/// workspace's clone, where the app reads its confirmed clones.
#[cfg(feature = "forge-wiring")]
struct OneRepo {
    clone: PathBuf,
}

#[cfg(feature = "forge-wiring")]
impl crate::forgeroute::Recorded for OneRepo {
    fn repos(&self, _: &Path) -> Vec<purlis_core::forge::proxy::AllowedRepo> {
        vec![
            purlis_core::forge::proxy::AllowedRepo::new(
                purlis_core::forge::proxy::Kind::GitHub,
                "github.com",
                443,
                "acme/app",
                "main",
            )
            .expect("acme/app is a repo")
            .with_node_id("R_acme_app")
            .with_forge_id(purlis_core::forge::proxy::ForgeRepoId::for_a_test(41)),
        ]
    }
    fn serving_clones(&self, _: &Path) -> Vec<(String, String, PathBuf)> {
        vec![(
            "github.com".to_owned(),
            "acme/app".to_owned(),
            self.clone.clone(),
        )]
    }
    fn account(&self, _: &Path, host: &str) -> Option<String> {
        (host == "github.com").then(|| ACCOUNT.to_owned())
    }
}
