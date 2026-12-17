use std::cell::RefCell;
use std::os::unix::fs::PermissionsExt;
use std::process::Command as Process;

use purlis_core::forge::Kind;
use purlis_core::forge::pin::NoPin;

use super::*;

fn git(dir: &Path, args: &[&str]) -> String {
    let out = purlis_core::forklock::output(
        Process::new("git")
            .arg("-C")
            .arg(dir)
            .args([
                "-c",
                "init.templateDir=",
                "-c",
                "commit.gpgsign=false",
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
                "-c",
                "core.excludesFile=/dev/null",
            ])
            .args(args),
    )
    .expect("git runs");
    assert!(out.status.success(), "git {args:?}: {out:?}");
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// A clone of `main`, two MiB its upstream holds, and the pool `pool` weighing from one MiB.
struct World {
    dir: tempfile::TempDir,
    tip: String,
    confirmed: Vec<ConfirmedRepo>,
    asks: Asks,
}

fn world(pool: &str, host: &str) -> World {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path().join("repo");
    std::fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    let mut bytes = vec![0u8; 2 * 1024 * 1024];
    getrandom::fill(&mut bytes).unwrap();
    std::fs::write(repo.join("big"), bytes).unwrap();
    git(&repo, &["add", "big"]);
    git(&repo, &["commit", "-q", "-m", "one"]);
    let tip = git(&repo, &["rev-parse", "HEAD"]);
    let url = format!("https://{host}/acme/app.git");
    git(&repo, &["remote", "add", "origin", &url]);
    git(&repo, &["update-ref", "refs/remotes/origin/main", &tip]);
    git(&repo, &["config", "branch.main.remote", "origin"]);
    git(&repo, &["config", "branch.main.merge", "refs/heads/main"]);
    let config = dir.path().join("config");
    let machine = purlis_core::machine::dir(&config);
    std::fs::create_dir_all(&machine).unwrap();
    let private = |path: &Path, mode| {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    private(&machine, 0o700);
    let settings = machine.join(poolcode::FILE);
    std::fs::write(
        &settings,
        format!(r#"{{"version": 1, "pools": {{"{pool}": {{"forgeFloor": 1}}}}}}"#),
    )
    .unwrap();
    private(&settings, 0o600);
    World {
        confirmed: vec![ConfirmedRepo {
            clone_key: String::new(),
            kind: Kind::GitHub,
            host: host.to_owned(),
            path: "acme/app".to_owned(),
            repo_id: 1,
            account: String::new(),
            client_id: String::new(),
        }],
        asks: Asks {
            pool: pool.to_owned(),
            runner: None,
            config,
            leaves_this_machine: true,
            most_bytes: 1 << 30,
            within: Duration::from_secs(60),
        },
        tip,
        dir,
    }
}

impl World {
    fn history(&self, have: &[String], outside: &Fake) -> Result<Vec<String>, OverLink> {
        self.history_at(Instant::now(), have, outside)
    }

    fn history_at(
        &self,
        now: Instant,
        have: &[String],
        outside: &Fake,
    ) -> Result<Vec<String>, OverLink> {
        let repo = self.dir.path().join("repo");
        let clone = Clone_ {
            repo: &repo,
            branch: "main",
            confirmed: &self.confirmed,
            now,
        };
        history(&self.asks, &clone, have, &NoPin, outside)
    }
}

/// A forge that serves everything, or nothing, and notes each fetch.
struct Fake {
    seen: Seen,
    serves: bool,
    refuses: Option<&'static str>,
    asked: RefCell<Vec<Vec<ForgeWant>>>,
}

fn forge(seen: Seen, serves: bool) -> Fake {
    Fake {
        seen,
        serves,
        refuses: None,
        asked: RefCell::default(),
    }
}

fn public_main() -> Seen {
    Seen::Public {
        default_branch: Some("main".to_owned()),
    }
}

impl Outside for Fake {
    fn seen(&self, _: &ConfirmedRepo) -> Seen {
        self.seen.clone()
    }

    fn fetch(&self, _: &str, wants: &[ForgeWant], _: &[String]) -> Result<Vec<ForgeWant>, Refusal> {
        self.asked.borrow_mut().push(wants.to_vec());
        if let Some(code) = self.refuses {
            return Err(Refusal {
                code: code.to_owned(),
                why: "refused".to_owned(),
                data: None,
            });
        }
        Ok(if self.serves {
            wants.to_vec()
        } else {
            Vec::new()
        })
    }
}

/// R-115 (#9364): a runner that holds the base is asked to fetch nothing, and an empty one is.
#[test]
fn only_a_runner_that_lacks_much_fetches_from_the_forge() {
    let world = world("sizes", "sizes.example");
    let outside = forge(public_main(), true);
    assert_eq!(
        world.history(std::slice::from_ref(&world.tip), &outside),
        Err(OverLink::RunnerHoldsMost)
    );
    assert!(outside.asked.borrow().is_empty());
    let taken = world.history(&[], &outside).unwrap();
    assert!(taken.contains(&world.tip));
    assert_eq!(outside.asked.borrow().len(), 1);
}

/// R-118 (#9364): a repository the forge does not say is public is not fetched.
#[test]
fn a_repository_not_said_to_be_public_is_not_fetched() {
    for (pool, seen) in [("private", Seen::NotPublic), ("silent", Seen::Unknown)] {
        let world = world(pool, &format!("{pool}.example"));
        let outside = forge(seen, true);
        assert_eq!(world.history(&[], &outside), Err(OverLink::NotKnownPublic));
        assert!(outside.asked.borrow().is_empty());
    }
}

/// R-119 (#9364): a runner that got nothing from a forge is not asked of it again for that
/// pool, until the pool's code settings are written again.
#[test]
fn reachability_is_remembered_per_pool_and_host() {
    let first = world("cut-off", "cut.example");
    let outside = forge(public_main(), false);
    assert_eq!(first.history(&[], &outside), Err(OverLink::Unreachable));
    let asked = outside.asked.borrow().len();
    assert_eq!(first.history(&[], &outside), Err(OverLink::Unreachable));
    assert_eq!(outside.asked.borrow().len(), asked);

    let other = world("other-pool", "cut.example");
    assert!(other.history(&[], &forge(public_main(), true)).is_ok());

    let file = purlis_core::machine::dir(&first.asks.config).join(poolcode::FILE);
    let later = SystemTime::now() + Duration::from_secs(5);
    std::fs::File::options()
        .write(true)
        .open(file)
        .unwrap()
        .set_modified(later)
        .unwrap();
    assert!(first.history(&[], &forge(public_main(), true)).is_ok());
}

/// R-116 (#9364): a clone with no confirmed repository goes over the link.
#[test]
fn a_clone_with_no_confirmed_repository_is_not_fetched() {
    let mut world = world("unconfirmed", "unconfirmed.example");
    world.confirmed.clear();
    let outside = forge(public_main(), true);
    assert_eq!(world.history(&[], &outside), Err(OverLink::NoConfirmedRepo));
    assert!(outside.asked.borrow().is_empty());
}

/// R-122 (#9365): a failed fetch keeps the forge off for that pool and host for a time, after
/// which it is asked again.
#[test]
fn a_failed_forge_stays_off_for_a_time() {
    let world = world("fails", "fails.example");
    let failing = Fake {
        refuses: Some(session::OUT_OF_TIME),
        ..forge(public_main(), true)
    };
    let started = Instant::now();
    assert_eq!(
        world.history_at(started, &[], &failing),
        Err(OverLink::FetchFailed)
    );
    let working = forge(public_main(), true);
    let soon = started + OFF_AFTER_A_FAILURE / 2;
    assert_eq!(
        world.history_at(soon, &[], &working),
        Err(OverLink::Unreachable)
    );
    assert!(working.asked.borrow().is_empty());
    let later = started + OFF_AFTER_A_FAILURE;
    assert!(world.history_at(later, &[], &working).is_ok());
}

/// R-123 (#9365): a download over the pool's code size goes over the link and turns nothing
/// off for the next start.
#[test]
fn forge_over_code_size_turns_the_forge_off_with_no_offer() {
    let world = world("too-big", "big.example");
    let over = Fake {
        refuses: Some(session::OVER_SIZE),
        ..forge(public_main(), true)
    };
    assert_eq!(world.history(&[], &over), Err(OverLink::OverSize));
    assert!(world.history(&[], &forge(public_main(), true)).is_ok());
}

/// R-124 (#9365): a fetch's line names where it went, what was asked and held, and how it ended,
/// a link that ended under it included.
#[test]
fn a_dropped_link_still_leaves_its_line() {
    let world = world("lined", "lined.example");
    let wants = [ForgeWant {
        role: purlis_session_protocol::session::ForgeRole::Upstream,
        oid: world.tip.clone(),
    }];
    let dropped = Err(Refusal {
        code: String::new(),
        why: "the session host's link ended".to_owned(),
        data: None,
    });
    let said = line(
        &world.asks,
        "https://lined.example/acme/app.git",
        &wants,
        &dropped,
    );
    for part in [
        "pool lined",
        "https://lined.example/acme/app.git",
        world.tip.as_str(),
        "held none",
        "the session host's link ended",
    ] {
        assert!(said.contains(part), "{part}: {said}");
    }
}
