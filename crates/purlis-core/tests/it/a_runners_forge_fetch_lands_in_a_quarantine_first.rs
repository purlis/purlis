// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A runner's host fetches proven commits from a forge into a quarantine first** (#9362, G2 of
//! the code-to-runners effort #9337, D6): each test stands up the fixture forge (B1) on this
//! machine's loopback, with its own CA, and fetches through `codelink::quarantine` as a runner's
//! host does, into a code store and a project's clone in folders of its own.
//!
//! Every refusal D6 names is one test: an address git would be sent elsewhere by, a redirect, an
//! authority outside the image's store, a planted setting, hook, attributes or alternate, a tag
//! or a submodule, a want the forge does not serve, too many bytes, too long, a drop, and a fetch
//! a kill left unfinished. The window's half (which wants, proven how) is G3a's.

#![cfg(unix)]

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use fixture_forge::{Forge, Repository};
use purlis_core::codelink::quarantine::{self, Ended, FORGE, Fetch, HELD};
use purlis_core::codelink::store;
use purlis_core::forge::fetchaddress::FetchAddress;
use purlis_host::protocol::session::{FetchPhase, ForgeRole, ForgeWant};

/// The project's id the fetches are for, kept beside each forge repository.
const PROJECT: &str = "01J9PRJCT00000000000000000";

/// git, in `dir`, for what a test sets up or reads: never the code under test.
fn git(dir: &Path, args: &[&str]) -> (bool, String) {
    let out = purlis_core::forklock::output(
        Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_AUTHOR_NAME", "Fixture")
            .env("GIT_AUTHOR_EMAIL", "fixture@example.invalid")
            .env("GIT_COMMITTER_NAME", "Fixture")
            .env("GIT_COMMITTER_EMAIL", "fixture@example.invalid"),
    )
    .expect("git runs");
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).trim().to_owned(),
    )
}

fn must(dir: &Path, args: &[&str]) -> String {
    let (ok, out) = git(dir, args);
    assert!(ok, "git {args:?} in {}", dir.display());
    out
}

/// A blob of `content` in `repo`.
fn blob(repo: &Repository, content: &[u8]) -> String {
    let file = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(file.path(), content).unwrap();
    must(
        repo.git_dir(),
        &["hash-object", "-w", &file.path().display().to_string()],
    )
}

/// A commit on `branch` of `repo` whose tree is `listing`, as `git mktree` reads one.
fn commit_with(repo: &Repository, branch: &str, listing: &str) -> String {
    let dir = repo.git_dir();
    let file = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(file.path(), listing).unwrap();
    // `forklock::output` closes stdin, so a program that is fed is spawned and waited for.
    let out = purlis_core::forklock::spawn(
        Command::new("git")
            .arg("-C")
            .arg(dir)
            .arg("mktree")
            .stdin(std::fs::File::open(file.path()).unwrap())
            .stdout(std::process::Stdio::piped()),
    )
    .unwrap()
    .wait_with_output()
    .unwrap();
    assert!(out.status.success());
    let tree = String::from_utf8(out.stdout).unwrap().trim().to_owned();
    let reference = format!("refs/heads/{branch}");
    let (has_parent, parent) = git(dir, &["rev-parse", "--verify", "--quiet", &reference]);
    let mut args = vec!["commit-tree", tree.as_str(), "-m", "a commit"];
    if has_parent {
        args.extend(["-p", parent.as_str()]);
    }
    let oid = must(dir, &args);
    must(dir, &["update-ref", &reference, &oid]);
    oid
}

/// A commit on `branch` of `repo` whose tree holds one file of `bytes` bytes no other commit has.
fn commit_of_size(repo: &Repository, branch: &str, bytes: usize) -> String {
    let mut content = Vec::with_capacity(bytes);
    let mut seed: u64 = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos() as u64
        ^ bytes as u64
        | 1;
    while content.len() < bytes {
        // Incompressible, so the pack is as large as the file.
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        content.extend_from_slice(&seed.to_le_bytes());
    }
    let data = blob(repo, &content);
    commit_with(repo, branch, &format!("100644 blob {data}\tdata.bin\n"))
}

/// One runner, as a test holds it: its code store, a project's clone, and the fixture forge.
struct Runner {
    _home: tempfile::TempDir,
    store: PathBuf,
    projects: PathBuf,
    clone: PathBuf,
}

impl Runner {
    fn new() -> Runner {
        let home = tempfile::tempdir().unwrap();
        let data = home.path().join("data");
        let projects = data.join("projects");
        let clone = projects.join(PROJECT).join("workspaces/w/app");
        std::fs::create_dir_all(&clone).unwrap();
        must(&clone, &["init", "--quiet"]);
        Runner {
            store: data.join(store::DIR),
            projects,
            clone,
            _home: home,
        }
    }

    /// The forge repository of `address` in the quarantine.
    fn quarantined(&self, address: &FetchAddress) -> PathBuf {
        quarantine::repository_of(&self.store, address).unwrap()
    }
}

/// What a fetch told of its progress.
#[derive(Default)]
struct Heard(Mutex<Vec<(u64, FetchPhase)>>);

impl Heard {
    fn most(&self) -> u64 {
        self.0
            .lock()
            .unwrap()
            .iter()
            .map(|(b, _)| *b)
            .max()
            .unwrap_or(0)
    }
}

/// Fetches `wants` from `address` into `runner`, with `most` bytes and `within` time.
fn fetched(
    runner: &Runner,
    address: &FetchAddress,
    wants: &[ForgeWant],
    bases: &[String],
    (most, within): (u64, Duration),
    dropped: &AtomicBool,
    heard: &Heard,
) -> Result<Vec<ForgeWant>, Ended> {
    let told = |bytes, phase| heard.0.lock().unwrap().push((bytes, phase));
    quarantine::fetch(
        &runner.store,
        &runner.clone,
        &Fetch {
            address,
            wants,
            bases,
            most_bytes: most,
            until: Instant::now() + within,
            dropped,
            told: &told,
            project: PROJECT,
        },
    )
}

/// [`fetched`], with room and time enough and nothing dropped.
fn fetch(
    runner: &Runner,
    address: &FetchAddress,
    wants: &[ForgeWant],
) -> Result<Vec<ForgeWant>, Ended> {
    fetched(
        runner,
        address,
        wants,
        &[],
        (1 << 30, Duration::from_secs(60)),
        &AtomicBool::new(false),
        &Heard::default(),
    )
}

fn want(role: ForgeRole, oid: &str) -> ForgeWant {
    ForgeWant {
        role,
        oid: oid.to_owned(),
    }
}

/// A forge holding `acme/app` with two commits on `main`, and its address with the forge's CA.
fn forge() -> (Forge, Repository, FetchAddress) {
    let forge = Forge::start();
    let app = forge.repository("acme/app");
    app.commit("main", "first");
    app.commit("main", "second");
    let address = FetchAddress::fixture(&forge.url(&app), forge.ca_pem()).unwrap();
    (forge, app, address)
}

fn tip(repo: &Repository) -> String {
    must(repo.git_dir(), &["rev-parse", "refs/heads/main"])
}

/// The refs `dir` holds under `under`, as `<oid> <name>` lines.
fn refs(dir: &Path, under: &str) -> String {
    must(
        dir,
        &["for-each-ref", "--format=%(objectname) %(refname)", under],
    )
}

#[test]
fn a_fetch_lands_in_the_forge_repositorys_own_quarantine_then_in_the_clone() {
    purlis_core::unsteered!();
    let (_forge, app, address) = forge();
    let runner = Runner::new();
    let oid = tip(&app);

    let held = fetch(&runner, &address, &[want(ForgeRole::Upstream, &oid)]).unwrap();

    assert_eq!(held, [want(ForgeRole::Upstream, &oid)]);
    let quarantined = runner.quarantined(&address);
    let port = _forge.listening().port();
    assert_eq!(
        quarantined,
        runner
            .store
            .join(store::QUARANTINE)
            .join(format!("localhost_{port}/acme/app.git"))
    );
    assert_eq!(refs(&quarantined, HELD), format!("{oid} {HELD}{oid}"));
    // The clone holds it as its forge ref, and nothing of the quarantine's names.
    assert_eq!(refs(&runner.clone, FORGE), format!("{oid} {FORGE}upstream"));
    assert_eq!(refs(&runner.clone, HELD), "");
    assert!(
        git(
            &runner.clone,
            &["cat-file", "-e", &format!("{oid}^{{commit}}")]
        )
        .0
    );
}

/// #9929: **a first fetch brings each want's tip alone**, so a pool's code size measures what a
/// chat needs and not the forge's whole history, and the clone records the cut as git's shallow
/// history.
#[test]
fn a_first_fetch_brings_the_tip_alone_and_the_clone_holds_it_shallow() {
    purlis_core::unsteered!();
    let (_forge, app, address) = forge();
    commit_of_size(&app, "main", 200_000);
    let small = blob(&app, b"small\n");
    let oid = commit_with(&app, "main", &format!("100644 blob {small}\tsmall.txt\n"));
    let runner = Runner::new();
    let heard = Heard::default();

    let held = fetched(
        &runner,
        &address,
        &[want(ForgeRole::Upstream, &oid)],
        &[],
        (1 << 30, Duration::from_secs(60)),
        &AtomicBool::new(false),
        &heard,
    )
    .unwrap();

    assert_eq!(held, [want(ForgeRole::Upstream, &oid)]);
    assert!(heard.most() < 20_000, "only the tip came: {}", heard.most());
    let forge_ref = format!("{FORGE}upstream");
    assert_eq!(
        must(&runner.clone, &["rev-parse", "--is-shallow-repository"]),
        "true"
    );
    assert_eq!(
        must(&runner.clone, &["rev-list", "--count", &forge_ref]),
        "1"
    );
}

/// #9929: **two wants whose histories part are each fetched as their tip alone**: the second
/// stands on nothing the first brought, and still brings none of its history.
#[test]
fn two_wants_whose_histories_part_are_each_fetched_as_their_tip_alone() {
    purlis_core::unsteered!();
    let (_forge, app, address) = forge();
    let big = commit_of_size(&app, "main", 200_000);
    let small = blob(&app, b"small\n");
    let upstream = commit_with(&app, "main", &format!("100644 blob {small}\tmain.txt\n"));
    must(app.git_dir(), &["update-ref", "refs/heads/feature", &big]);
    let other = blob(&app, b"other\n");
    let default = commit_with(
        &app,
        "feature",
        &format!("100644 blob {other}\tfeature.txt\n"),
    );
    let runner = Runner::new();
    let heard = Heard::default();

    let held = fetched(
        &runner,
        &address,
        &[
            want(ForgeRole::Upstream, &upstream),
            want(ForgeRole::BaseDefault, &default),
        ],
        &[],
        (1 << 30, Duration::from_secs(60)),
        &AtomicBool::new(false),
        &heard,
    )
    .unwrap();

    assert_eq!(
        held,
        [
            want(ForgeRole::Upstream, &upstream),
            want(ForgeRole::BaseDefault, &default),
        ]
    );
    assert!(
        heard.most() < 100_000,
        "only the tips came, not the 200,000 bytes behind them: {}",
        heard.most()
    );
}

/// #9929: **the quarantine records only the cuts its own fetches made**: a base the clone holds
/// cut is not taken from it, and the forge sends it instead.
#[test]
fn a_base_the_clone_holds_cut_is_not_taken_and_the_quarantine_records_only_its_own_cuts() {
    purlis_core::unsteered!();
    let (_forge, app, address) = forge();
    let base = tip(&app);
    let first_runner = Runner::new();
    fetch(&first_runner, &address, &[want(ForgeRole::Upstream, &base)]).unwrap();
    let runner = Runner::new();
    let held_ref = format!("{FORGE}upstream");
    must(
        &runner.clone,
        &[
            "fetch",
            "--quiet",
            "--update-shallow",
            &first_runner.clone.display().to_string(),
            &format!("{held_ref}:{held_ref}"),
        ],
    );
    let newer = app.commit("main", "small");

    let held = fetched(
        &runner,
        &address,
        &[want(ForgeRole::Upstream, &newer)],
        std::slice::from_ref(&base),
        (1 << 30, Duration::from_secs(60)),
        &AtomicBool::new(false),
        &Heard::default(),
    )
    .unwrap();

    assert_eq!(held, [want(ForgeRole::Upstream, &newer)]);
    let cut = std::fs::read_to_string(runner.quarantined(&address).join("shallow")).unwrap();
    assert_eq!(cut.lines().collect::<Vec<_>>(), [newer.as_str()]);
}

#[test]
fn an_unclean_name_gets_a_safe_folder_or_no_fetch() {
    purlis_core::unsteered!();
    let made = |url: &str| quarantine::name_of(&FetchAddress::new(url).unwrap());
    assert_eq!(
        made("https://GitHub.COM/Acme/App.git").unwrap(),
        PathBuf::from("github.com/Acme/App.git")
    );
    assert_eq!(
        made("https://github.com/acme/app").unwrap(),
        PathBuf::from("github.com/acme/app.git")
    );
    // `..` is resolved by the URL's own rules before a part is read: never above the host.
    assert_eq!(
        made("https://github.com/acme/../../../etc/app.git").unwrap(),
        PathBuf::from("github.com/etc/app.git")
    );
    for refused in [
        "https://github.com/acme/app.git.git",
        "https://github.com/.acme/app.git",
        "https://github.com/acme/.app.git",
        "https://github.com/acme/%2e%2e/app.git",
        "https://github.com/acme/a..b.git",
        "https://github.com/acme/app.lock",
        "https://github.com/app.git",
        "https://github.com/acme/ap%20p.git",
    ] {
        assert!(made(refused).is_err(), "{refused} gets no folder");
    }
}

#[test]
fn an_address_git_would_be_sent_elsewhere_by_is_never_made() {
    purlis_core::unsteered!();
    for refused in [
        "http://github.com/acme/app.git",
        "ssh://git@github.com/acme/app.git",
        "file:///tmp/acme/app.git",
        "git://github.com/acme/app.git",
        "https://127.0.0.1/acme/app.git",
        "https://[::1]/acme/app.git",
        "https://user@github.com/acme/app.git",
        "https://user:token@github.com/acme/app.git",
    ] {
        assert!(FetchAddress::new(refused).is_err(), "{refused} is refused");
    }
    // And no address a runner makes carries an authority beside the image's store.
    let made = FetchAddress::new("https://github.com/acme/app.git").unwrap();
    assert_eq!(made.ca(), None);
}

#[test]
fn a_forge_outside_the_images_store_is_not_trusted() {
    purlis_core::unsteered!();
    let (forge, app, _) = forge();
    let runner = Runner::new();
    let unvouched = FetchAddress::new(&forge.url(&app)).unwrap();

    let held = fetch(
        &runner,
        &unvouched,
        &[want(ForgeRole::Upstream, &tip(&app))],
    )
    .unwrap();

    assert!(held.is_empty(), "nothing is held from an untrusted forge");
    assert_eq!(refs(&runner.clone, FORGE), "");
}

#[test]
fn a_redirect_is_never_followed() {
    purlis_core::unsteered!();
    let (forge, app, address) = forge();
    forge.switch(|switches| switches.redirects = true);
    let runner = Runner::new();

    let held = fetch(&runner, &address, &[want(ForgeRole::Upstream, &tip(&app))]).unwrap();

    assert!(held.is_empty());
    assert!(
        forge
            .requests()
            .iter()
            .all(|request| !request.contains("/moved")),
        "{:?}",
        forge.requests()
    );
}

#[test]
fn a_tag_and_a_submodule_are_never_fetched() {
    purlis_core::unsteered!();
    let (forge, app, address) = forge();
    let first = tip(&app);
    // A tip whose tree names a submodule on another host, which no fetch here follows.
    let modules = blob(
        &app,
        b"[submodule \"sub\"]\n\tpath = sub\n\turl = https://localhost:1/evil.git\n",
    );
    let oid = commit_with(
        &app,
        "main",
        &format!("100644 blob {modules}\t.gitmodules\n160000 commit {first}\tsub\n"),
    );
    must(app.git_dir(), &["tag", "v1", &oid]);
    must(
        app.git_dir(),
        &["tag", "-a", "v2", "-m", "annotated", &first],
    );
    let runner = Runner::new();

    let held = fetch(&runner, &address, &[want(ForgeRole::Upstream, &oid)]).unwrap();

    assert_eq!(held, [want(ForgeRole::Upstream, &oid)]);
    let quarantined = runner.quarantined(&address);
    assert_eq!(refs(&quarantined, "refs/tags/"), "");
    assert_eq!(refs(&runner.clone, "refs/tags/"), "");
    assert!(!quarantined.join("modules").exists());
    assert!(
        forge
            .requests()
            .iter()
            .all(|request| request.contains("acme/app")),
        "{:?}",
        forge.requests()
    );
}

#[test]
fn a_want_the_forge_does_not_serve_costs_only_itself() {
    purlis_core::unsteered!();
    let (forge, app, address) = forge();
    let first = must(app.git_dir(), &["rev-parse", "refs/heads/main~1"]);
    let second = tip(&app);
    let other = app.commit("other", "elsewhere");
    forge.switch(|switches| {
        switches.refused.insert(second.clone());
    });
    let runner = Runner::new();

    let held = fetch(
        &runner,
        &address,
        &[
            want(ForgeRole::Upstream, &second),
            want(ForgeRole::Default, &other),
            want(ForgeRole::BaseUpstream, &first),
        ],
    )
    .unwrap();

    assert_eq!(
        held,
        [
            want(ForgeRole::Default, &other),
            want(ForgeRole::BaseUpstream, &first)
        ]
    );
}

#[test]
fn a_later_fetch_brings_only_what_is_new_and_lets_go_of_what_it_reaches() {
    purlis_core::unsteered!();
    let (_forge, app, address) = forge();
    commit_of_size(&app, "main", 200_000);
    let older = tip(&app);
    let runner = Runner::new();
    let first = Heard::default();
    fetched(
        &runner,
        &address,
        &[want(ForgeRole::Upstream, &older)],
        &[],
        (1 << 30, Duration::from_secs(60)),
        &AtomicBool::new(false),
        &first,
    )
    .unwrap();
    let newer = app.commit("main", "small");

    let second = Heard::default();
    let held = fetched(
        &runner,
        &address,
        &[want(ForgeRole::Upstream, &newer)],
        &[],
        (1 << 30, Duration::from_secs(60)),
        &AtomicBool::new(false),
        &second,
    )
    .unwrap();

    assert_eq!(held, [want(ForgeRole::Upstream, &newer)]);
    assert!(
        first.most() > 200_000,
        "the first brought the file: {}",
        first.most()
    );
    assert!(
        second.most() < 20_000,
        "the second only what is new: {}",
        second.most()
    );
    // The held ref the new one reaches is let go of.
    let quarantined = runner.quarantined(&address);
    assert_eq!(refs(&quarantined, HELD), format!("{newer} {HELD}{newer}"));
    // And a want a held one reaches asks the forge nothing.
    let asked = _forge.requests().len();
    let held = fetch(&runner, &address, &[want(ForgeRole::BaseDefault, &older)]).unwrap();
    assert_eq!(held, [want(ForgeRole::BaseDefault, &older)]);
    assert_eq!(_forge.requests().len(), asked);
}

#[test]
fn the_clones_named_bases_are_taken_from_it_before_the_forge_is_asked() {
    purlis_core::unsteered!();
    let (_forge, app, address) = forge();
    commit_of_size(&app, "main", 200_000);
    let base = tip(&app);
    // The clone holds the base already, as a runner the link reached.
    let first_runner = Runner::new();
    fetch(&first_runner, &address, &[want(ForgeRole::Upstream, &base)]).unwrap();
    let runner = Runner::new();
    // `git clone` takes only branches and tags, and the base is held at a forge ref, so the
    // clone is handed that ref the way a person's clone holds what a first fetch left in it.
    let held_ref = format!("{FORGE}upstream");
    must(
        &runner.clone,
        &[
            "fetch",
            "--quiet",
            // The first runner's clone holds the base without its history (#9929).
            "--update-shallow",
            &first_runner.clone.display().to_string(),
            &format!("{held_ref}:{held_ref}"),
        ],
    );
    let newer = app.commit("main", "small");
    let heard = Heard::default();

    let held = fetched(
        &runner,
        &address,
        &[want(ForgeRole::Upstream, &newer)],
        std::slice::from_ref(&base),
        (1 << 30, Duration::from_secs(60)),
        &AtomicBool::new(false),
        &heard,
    )
    .unwrap();

    assert_eq!(held, [want(ForgeRole::Upstream, &newer)]);
    assert!(
        heard.most() < 20_000,
        "the forge sent only what is new: {}",
        heard.most()
    );
}

#[test]
fn a_fetch_past_its_bytes_is_ended_and_what_it_brought_removed() {
    purlis_core::unsteered!();
    let (_forge, app, address) = forge();
    let big = commit_of_size(&app, "main", 3_000_000);
    let runner = Runner::new();

    let ended = fetched(
        &runner,
        &address,
        &[want(ForgeRole::Upstream, &big)],
        &[],
        (100_000, Duration::from_secs(60)),
        &AtomicBool::new(false),
        &Heard::default(),
    );

    assert_eq!(ended, Err(Ended::OverSize { most: 100_000 }));
    let packs = runner.quarantined(&address).join("objects/pack");
    let left: Vec<String> = std::fs::read_dir(&packs)
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    assert!(left.is_empty(), "nothing of it is left: {left:?}");
    assert_eq!(refs(&runner.clone, FORGE), "");
}

#[test]
fn a_fetch_that_ended_early_keeps_nothing_it_brought_and_the_next_fetch_starts_afresh() {
    purlis_core::unsteered!();
    let (_forge, app, address) = forge();
    let big = commit_of_size(&app, "main", 3_000_000);
    let runner = Runner::new();
    let ended = fetched(
        &runner,
        &address,
        &[want(ForgeRole::Upstream, &big)],
        &[],
        (100_000, Duration::from_secs(60)),
        &AtomicBool::new(false),
        &Heard::default(),
    );
    assert_eq!(ended, Err(Ended::OverSize { most: 100_000 }));
    let repo = runner.quarantined(&address);
    // Anything under `objects/`, not only in `pack/`, is what the fetch brought.
    let mut files = Vec::new();
    let mut folders = vec![repo.join("objects")];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                folders.push(path);
            } else {
                files.push(path);
            }
        }
    }
    assert!(files.is_empty(), "nothing it brought is kept: {files:?}");
    assert!(
        quarantine::unfinished(&repo),
        "the repository is made again by the next fetch"
    );

    let held = fetch(&runner, &address, &[want(ForgeRole::Upstream, &big)]).unwrap();

    assert_eq!(held, [want(ForgeRole::Upstream, &big)]);
    assert!(!quarantine::unfinished(&repo));
}

#[test]
fn a_fetch_past_its_time_is_ended() {
    purlis_core::unsteered!();
    let (forge, app, address) = forge();
    forge.switch(|switches| switches.silent = true);
    let runner = Runner::new();
    let began = Instant::now();

    let ended = fetched(
        &runner,
        &address,
        &[want(ForgeRole::Upstream, &tip(&app))],
        &[],
        (1 << 30, Duration::from_secs(2)),
        &AtomicBool::new(false),
        &Heard::default(),
    );

    assert_eq!(ended, Err(Ended::OutOfTime));
    assert!(
        began.elapsed() < Duration::from_secs(20),
        "{:?}",
        began.elapsed()
    );
}

#[test]
fn a_dropped_fetch_is_ended() {
    purlis_core::unsteered!();
    let (forge, app, address) = forge();
    forge.switch(|switches| switches.silent = true);
    let runner = Runner::new();
    let dropped = AtomicBool::new(false);
    let began = Instant::now();

    let ended = std::thread::scope(|scope| {
        scope.spawn(|| {
            std::thread::sleep(Duration::from_millis(500));
            dropped.store(true, Ordering::SeqCst);
        });
        fetched(
            &runner,
            &address,
            &[want(ForgeRole::Upstream, &tip(&app))],
            &[],
            (1 << 30, Duration::from_secs(60)),
            &dropped,
            &Heard::default(),
        )
    });

    assert_eq!(ended, Err(Ended::Dropped));
    assert!(
        began.elapsed() < Duration::from_secs(20),
        "{:?}",
        began.elapsed()
    );
}

#[test]
fn the_forges_own_words_reach_nobody() {
    purlis_core::unsteered!();
    let (forge, app, address) = forge();
    let said = "the forge's own words, never the window's";
    forge.switch(|switches| {
        switches.sideband = Some(said.to_owned());
    });
    let runner = Runner::new();
    let heard = Heard::default();

    let held = fetched(
        &runner,
        &address,
        &[want(ForgeRole::Upstream, &tip(&app))],
        &[],
        (1 << 30, Duration::from_secs(60)),
        &AtomicBool::new(false),
        &heard,
    );

    assert!(!format!("{held:?}").contains(said));
    // What a fetch tells is a count and a phase: there is no field its words could ride in.
    assert!(!heard.0.lock().unwrap().is_empty());
}

#[test]
fn what_was_planted_in_the_quarantine_is_not_read() {
    purlis_core::unsteered!();
    let (_forge, app, address) = forge();
    let runner = Runner::new();
    fetch(&runner, &address, &[want(ForgeRole::Upstream, &tip(&app))]).unwrap();
    let quarantined = runner.quarantined(&address);
    let pwned = runner.store.parent().unwrap().join("pwned");
    // A config a chat under an older host could have written: an address rewritten elsewhere,
    // and a helper that runs a program.
    std::fs::write(
        quarantined.join("config"),
        format!(
            "[core]\n\tbare = true\n\
             [url \"https://localhost:1/\"]\n\tinsteadOf = {}\n\
             [credential]\n\thelper = \"!touch {}\"\n\
             [include]\n\tpath = /etc/passwd\n",
            _forge.base(),
            pwned.display()
        ),
    )
    .unwrap();
    let newer = app.commit("main", "after the plant");

    let held = fetch(&runner, &address, &[want(ForgeRole::Upstream, &newer)]).unwrap();

    assert_eq!(held, [want(ForgeRole::Upstream, &newer)]);
    assert!(!pwned.exists());
    assert_eq!(
        std::fs::read_to_string(quarantined.join("config")).unwrap(),
        quarantine::CONFIG
    );
}

#[test]
fn a_planted_hook_attributes_or_alternate_makes_the_repository_again() {
    purlis_core::unsteered!();
    for plant in [
        "hooks/reference-transaction",
        "info/attributes",
        "objects/info/alternates",
    ] {
        let (_forge, app, address) = forge();
        let runner = Runner::new();
        fetch(&runner, &address, &[want(ForgeRole::Upstream, &tip(&app))]).unwrap();
        let quarantined = runner.quarantined(&address);
        let ran = runner.store.parent().unwrap().join("ran");
        let planted = quarantined.join(plant);
        std::fs::create_dir_all(planted.parent().unwrap()).unwrap();
        std::fs::write(&planted, format!("#!/bin/sh\ntouch {}\n", ran.display())).unwrap();
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&planted, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let left = quarantined.join("left-by-the-plant");
        std::fs::write(&left, "").unwrap();
        let newer = app.commit("main", "after the plant");

        let held = fetch(&runner, &address, &[want(ForgeRole::Upstream, &newer)]).unwrap();

        assert_eq!(held, [want(ForgeRole::Upstream, &newer)], "{plant}");
        assert!(!ran.exists(), "{plant}: nothing it names ran");
        assert!(!planted.exists(), "{plant}: made again from nothing");
        assert!(!left.exists(), "{plant}: made again from nothing");
    }
}

#[test]
fn a_fetch_a_kill_left_unfinished_makes_the_repository_again() {
    purlis_core::unsteered!();
    for left in [
        "packed-refs.lock",
        "objects/pack/tmp_pack_x1y2z3",
        "purlis-fetching",
    ] {
        let (_forge, app, address) = forge();
        let runner = Runner::new();
        fetch(&runner, &address, &[want(ForgeRole::Upstream, &tip(&app))]).unwrap();
        let quarantined = runner.quarantined(&address);
        std::fs::write(quarantined.join(left), "").unwrap();
        let marked = quarantined.join("before-the-kill");
        std::fs::write(&marked, "").unwrap();
        let newer = app.commit("main", "after the kill");

        let held = fetch(&runner, &address, &[want(ForgeRole::Upstream, &newer)]).unwrap();

        assert_eq!(held, [want(ForgeRole::Upstream, &newer)], "{left}");
        assert!(
            !marked.exists(),
            "{left}: made again, its lock never broken in place"
        );
        assert!(!quarantined.join(left).exists(), "{left}");
    }
}

#[test]
fn a_store_the_host_did_not_make_is_cleared_and_no_link_is_followed() {
    purlis_core::unsteered!();
    let (_forge, app, address) = forge();
    let runner = Runner::new();
    // A store and a quarantine an older host's chat could have made first, and a link where a
    // forge host's folder goes, to a folder of the chat's.
    let chats = runner.store.parent().unwrap().join("chats-own");
    std::fs::create_dir_all(&chats).unwrap();
    std::fs::create_dir_all(runner.store.join(store::QUARANTINE)).unwrap();
    let port = _forge.listening().port();
    std::os::unix::fs::symlink(
        &chats,
        runner
            .store
            .join(store::QUARANTINE)
            .join(format!("localhost_{port}")),
    )
    .unwrap();

    let held = fetch(&runner, &address, &[want(ForgeRole::Upstream, &tip(&app))]).unwrap();

    assert_eq!(held.len(), 1);
    assert_eq!(
        std::fs::read_dir(&chats).unwrap().count(),
        0,
        "nothing was written through the link"
    );
    let host_folder = runner
        .store
        .join(store::QUARANTINE)
        .join(format!("localhost_{port}"));
    assert!(
        !std::fs::symlink_metadata(&host_folder)
            .unwrap()
            .is_symlink()
    );
    assert!(runner.store.join(store::MADE).is_file());
    assert!(
        runner
            .store
            .join(store::QUARANTINE)
            .join(store::MADE)
            .is_file()
    );
}

#[test]
fn a_repository_no_kept_project_uses_or_that_none_used_lately_goes_at_the_hosts_start() {
    purlis_core::unsteered!();
    let (_forge, app, address) = forge();
    let runner = Runner::new();
    fetch(&runner, &address, &[want(ForgeRole::Upstream, &tip(&app))]).unwrap();
    let quarantined = runner.quarantined(&address);
    let now = std::time::SystemTime::now();

    assert_eq!(quarantine::sweep(&runner.store, &runner.projects, now), 0);
    assert!(quarantined.exists(), "a kept project uses it");
    // Unused for longer than it is kept.
    let later = now + quarantine::KEPT_UNUSED + Duration::from_secs(60);
    assert_eq!(quarantine::sweep(&runner.store, &runner.projects, later), 1);
    assert!(!quarantined.exists());

    fetch(&runner, &address, &[want(ForgeRole::Upstream, &tip(&app))]).unwrap();
    assert!(quarantined.exists());
    // No project kept here names it.
    std::fs::remove_dir_all(runner.projects.join(PROJECT)).unwrap();
    assert_eq!(quarantine::sweep(&runner.store, &runner.projects, now), 1);
    assert!(!quarantined.exists());
}

#[test]
fn a_planted_global_or_system_config_is_never_read() {
    purlis_core::unsteered!();
    let child = "a_runners_forge_fetch_lands_in_a_quarantine_first::a_child_fetches_beside_a_planted_config";
    let planted = tempfile::tempdir().unwrap();
    let pwned = planted.path().join("pwned");
    let config = planted.path().join("gitconfig");
    std::fs::write(
        &config,
        format!(
            "[url \"https://localhost:1/\"]\n\tinsteadOf = https://localhost\n\
             [credential]\n\thelper = \"!touch {}\"\n\
             [core]\n\thooksPath = {}\n",
            pwned.display(),
            planted.path().display()
        ),
    )
    .unwrap();
    std::fs::write(
        planted.path().join(".gitconfig"),
        std::fs::read(&config).unwrap(),
    )
    .unwrap();
    std::fs::create_dir_all(planted.path().join("git")).unwrap();
    std::fs::write(
        planted.path().join("git/config"),
        std::fs::read(&config).unwrap(),
    )
    .unwrap();
    purlis_core::testrun::rerun(
        &[child],
        &[
            ("HOME", planted.path().as_os_str()),
            ("XDG_CONFIG_HOME", planted.path().as_os_str()),
            ("GIT_CONFIG_GLOBAL", config.as_os_str()),
            ("GIT_CONFIG_SYSTEM", config.as_os_str()),
            ("GIT_CONFIG_COUNT", OsStr::new("1")),
            ("GIT_CONFIG_KEY_0", OsStr::new("http.sslVerify")),
            ("GIT_CONFIG_VALUE_0", OsStr::new("false")),
            ("FETCH_BESIDE_A_PLANT", OsStr::new("1")),
        ],
    );
    assert!(!pwned.exists());
}

/// The child of [`a_planted_global_or_system_config_is_never_read`]: a fetch that a config read
/// from its environment would send to a port nothing listens on.
#[test]
fn a_child_fetches_beside_a_planted_config() {
    purlis_core::unsteered!();
    if std::env::var_os("FETCH_BESIDE_A_PLANT").is_none() {
        return;
    }
    let (_forge, app, address) = forge();
    let runner = Runner::new();
    let oid = tip(&app);
    let held = fetch(&runner, &address, &[want(ForgeRole::Upstream, &oid)]).unwrap();
    assert_eq!(held, [want(ForgeRole::Upstream, &oid)]);
}
