// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A verb that waits for another's git in the same git directory** (#10527). A fetch may run for
//! as long as it makes progress, so a command waiting behind one must be told that its ask is
//! alive, and why it waits, or it gives up on an app that is about to answer.

use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use super::*;
use crate::hookwire::{Answer, Ask, Asking, ChatTokens, GitAsk, GitWork, Listener, alive, relay};
use crate::pieces::Who;

const WS: &str = "alpha";
const REPO: &str = "widget";
const PIECE: &str = "lane";
const POOL: &str = "builds";

/// How long a test waits for what must come: far past what it takes, for a loaded machine.
const IN_TIME: Duration = Duration::from_secs(10);

fn plain_git(dir: &Path, args: &[&str]) -> String {
    let mut command = std::process::Command::new("git");
    command
        .args(["-c", "user.name=Plain", "-c", "user.email=plain@e.invalid"])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .current_dir(dir);
    let out = crate::forklock::output(&mut command).unwrap();
    assert!(out.status.success(), "{args:?}: {out:?}");
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// A forge with one commit, a clone of it in a workspace, a branch folder cut from it with a
/// commit to push, and a branch fetched from a runner.
struct Place {
    _dir: tempfile::TempDir,
    base: PathBuf,
    plane: PathBuf,
    forge: PathBuf,
    clone: PathBuf,
    folder: PathBuf,
}

fn place() -> Place {
    let dir = tempfile::tempdir().unwrap();
    let base = std::fs::canonicalize(dir.path()).unwrap();
    let plane = base.join("plane");
    let ws = plane.join("workspaces").join(WS);
    std::fs::create_dir_all(&ws).unwrap();
    std::fs::write(plane.join("charter.toml"), "schema = 1\n").unwrap();
    let (forge, theirs) = (base.join("forge.git"), base.join("theirs"));
    let url = format!("file://{}", forge.display());
    plain_git(&base, &["init", "-q", "--bare", "-b", "main", "forge.git"]);
    plain_git(&base, &["clone", "-q", &url, "theirs"]);
    std::fs::write(theirs.join("README.md"), "one\n").unwrap();
    plain_git(&theirs, &["add", "README.md"]);
    plain_git(&theirs, &["commit", "-q", "-m", "one"]);
    plain_git(&theirs, &["push", "-q", "origin", "HEAD:main"]);
    let clone = ws.join(REPO);
    plain_git(&base, &["clone", "-q", &url, clone.to_str().unwrap()]);
    let runners = format!("refs/remotes/{POOL}/task-1");
    plain_git(&clone, &["update-ref", &runners, "HEAD"]);
    let mut said = Vec::new();
    let code = crate::piececmd::add(
        &plane,
        WS,
        REPO,
        PIECE,
        None,
        None,
        None,
        None,
        &Who::here(None, Some("3".to_owned()), None),
        jiff::Timestamp::now(),
        &mut |line| said.push(line),
    );
    assert_eq!(code, 0, "{said:?}");
    let folder = ws.join(".worktrees").join(REPO).join(PIECE);
    std::fs::write(folder.join("mine.txt"), "mine\n").unwrap();
    plain_git(&folder, &["add", "mine.txt"]);
    plain_git(&folder, &["commit", "-q", "-m", "mine"]);
    Place {
        _dir: dir,
        base,
        plane,
        forge,
        clone,
        folder,
    }
}

impl Place {
    /// The lock a verb in the branch folder holds.
    fn lock(&self) -> Arc<Mutex<()>> {
        broker::lock_of(Path::new(&plain_git(
            &self.folder,
            &["rev-parse", "--absolute-git-dir"],
        )))
    }

    /// How many times the forge was asked for its default branch: the first a push asks of it.
    /// Cutting the branch folder asks it too, so a test counts from after its place is made. The
    /// `ls-remote --get-url` purlis runs for its network log asks no forge, and is not counted.
    fn asks_of_the_forge(&self) -> usize {
        git::tally::asked(&self.clone)
            .iter()
            .filter(|args| {
                let has = |word: &str| args.iter().any(|arg| arg == word);
                has("ls-remote") && has("--symref")
            })
            .count()
    }
}

/// `purlis worktree push` of the place's folder, as the app answers it.
fn pushed_in(plane: &Path) -> Answer {
    let mut lines = Vec::new();
    let piece = Piece {
        root: plane,
        ws: WS,
        repo: REPO,
        piece: PIECE,
    };
    let code = push(&piece, &Reach::default(), &mut |line| lines.push(line));
    Answer::Said { lines, code }
}

fn the_ask() -> Ask {
    Ask::Git(Box::new(GitAsk {
        chat: 3,
        workspace: WS.to_owned(),
        work: GitWork::WorktreePush {
            repo: REPO.to_owned(),
            piece: PIECE.to_owned(),
            lease: false,
        },
        alive: true,
    }))
}

/// A forge that holds the first fetch asked of it until this is dropped.
///
/// git reads a repository's `objects/info/alternates` as it serves it. A pipe there is read until
/// whoever writes it closes it. The first reader, a push's `ls-remote`, is let through; the
/// second, its fetch, is held. The file is then gone, and nothing after it waits.
struct Held {
    reached: mpsc::Receiver<()>,
    _release: mpsc::Sender<()>,
}

fn hold_the_fetch(forge: &Path) -> Held {
    let info = forge.join("objects/info");
    std::fs::create_dir_all(&info).unwrap();
    let (at, next) = (info.join("alternates"), info.join("next"));
    for pipe in [&at, &next] {
        let made = crate::forklock::status(std::process::Command::new("mkfifo").arg(pipe));
        assert!(made.unwrap().success(), "mkfifo {}", pipe.display());
    }
    let (reach, reached) = mpsc::channel();
    let (release, released) = mpsc::channel::<()>();
    std::thread::spawn(move || {
        let write = |at: &Path| std::fs::OpenOptions::new().write(true).open(at).unwrap();
        let listing = write(&at);
        std::fs::rename(&next, &at).unwrap();
        drop(listing);
        let fetch = write(&at);
        let _ = reach.send(());
        let _ = released.recv();
        std::fs::remove_file(&at).unwrap();
        drop(fetch);
    });
    Held {
        reached,
        _release: release,
    }
}

#[test]
fn a_push_behind_anothers_long_fetch_is_neither_given_up_on_nor_run_beside_it() {
    let place = place();
    // Kept short: a socket's path has a limit.
    let socket = place.base.join("s");
    let listener = Listener::bind(&place.base, &socket).expect("a socket");
    let token = listener.tokens().issue_to_this_process(3).expect("a token");
    let plane = place.plane.clone();
    let _reading =
        listener.each_answering(Box::new(|_| {}), Box::new(move |_, _| pushed_in(&plane)));
    let ask = |within: Duration| {
        Asking::on(&socket, Some(token.clone()))
            .expect("connected")
            .ask(&the_ask(), within)
    };
    let gives_up_after = Duration::from_secs(5);
    let held = hold_the_fetch(&place.forge);
    let to_cut = place.asks_of_the_forge();

    let (first, second, before, after) = std::thread::scope(|scope| {
        let first = scope.spawn(|| ask(Duration::from_secs(60)));
        let reached = held.reached.recv_timeout(IN_TIME * 3);
        let before = place.asks_of_the_forge() - to_cut;
        let second = scope.spawn(|| ask(gives_up_after));
        if reached.is_ok() {
            std::thread::sleep(gives_up_after * 2);
        }
        let after = place.asks_of_the_forge() - to_cut;
        drop(held);
        let (first, second) = (first.join().unwrap(), second.join().unwrap());
        reached.expect("the first push fetched");
        (first, second, before, after)
    });

    let first = first.expect("the first push is answered");
    assert!(matches!(first, Answer::Said { code: 0, .. }), "{first:?}");
    let second = second.expect("the second push gave up");
    assert!(matches!(second, Answer::Said { code: 0, .. }), "{second:?}");
    assert_eq!(
        before, 1,
        "the first push asked the forge before it fetched"
    );
    assert_eq!(after, 1, "the second push ran while the first was fetching");
}

/// What a pulse wrote to its asker.
#[derive(Clone, Default)]
struct Written(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Written {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Written {
    /// Each line that says the ask is alive, with the words it carries where it carries any.
    fn beats(&self) -> Vec<Option<String>> {
        String::from_utf8(self.0.lock().unwrap().clone())
            .unwrap()
            .lines()
            .map(|line| {
                let line: serde_json::Value = serde_json::from_str(line).unwrap();
                line["alive"]["said"].as_str().map(str::to_owned)
            })
            .collect()
    }

    fn words(&self) -> Vec<String> {
        self.beats().into_iter().flatten().collect()
    }
}

/// A push answered by `answer` while its folder's lock is held until its asker has been told
/// twice why it waits: what the asker was sent, and the answer.
fn waited(place: &Place, answer: &(dyn Fn() -> Answer + Sync)) -> (Written, Answer) {
    let written = Written::default();
    let pulse = alive::Pulse::to(written.clone());
    let lock = place.lock();
    let answered = std::thread::scope(|scope| {
        let held = lock.lock().unwrap();
        let pushing = scope.spawn(|| alive::within(Some(&pulse), answer));
        let until = Instant::now() + IN_TIME;
        while written.words().len() < 2 && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
        drop(held);
        pushing.join().unwrap()
    });
    (written, answered)
}

/// That the asker was told why it waits, again after a while and not at every beat, and that
/// the answer doesn't say it once more.
fn assert_told_why(written: &Written, answered: &Answer) {
    let words = written.words();
    assert!(words.len() >= 2, "said {words:?}");
    for said in &words {
        assert!(said.contains("waiting"), "{said}");
        assert!(said.contains(&format!("{REPO} · {PIECE}")), "{said}");
    }
    let beats = written.beats();
    assert!(beats[0].is_some(), "it waited before it said why");
    assert!(
        beats.len() > words.len(),
        "every beat repeated the words: {beats:?}"
    );
    let Answer::Said { lines, code: 0 } = answered else {
        panic!("{answered:?}");
    };
    assert!(
        !format!("{lines:?}").contains("waiting"),
        "the answer says it again: {lines:?}"
    );
}

#[test]
fn a_push_that_waits_tells_its_asker_why_at_once_and_again_after_a_while() {
    let place = place();
    let (written, answered) = waited(&place, &|| pushed_in(&place.plane));
    assert_told_why(&written, &answered);
}

#[test]
fn why_a_push_waits_in_the_window_reaches_the_asker_its_host_holds() {
    let place = place();
    let plane = place.plane.clone();
    let host = relay::to_a_window_answering(
        Arc::new(ChatTokens::default()),
        Box::new(move |_, _| pushed_in(&plane)),
    );
    let (written, answered) = waited(&place, &|| (host.answer)(42, the_ask()));
    assert_told_why(&written, &answered);
}

/// A verb of this module, run with where its lines go.
type Verb<'a> = &'a (dyn Fn(&mut dyn FnMut(Say)) + Sync);

#[test]
fn every_verb_that_waits_says_so_first_where_no_asker_holds_a_pulse() {
    let place = place();
    let root = place.plane.as_path();
    let reach = Reach::default();
    let piece = Piece {
        root,
        ws: WS,
        repo: REPO,
        piece: PIECE,
    };
    let clone = CloneAt {
        root,
        ws: WS,
        repo: REPO,
    };
    let runners = FromARunner {
        root,
        ws: WS,
        repo: REPO,
        pool: POOL,
        branch: "task-1",
    };
    let the_folders = place.lock();
    let the_clones = broker::lock_of(&place.clone.join(".git"));
    let verbs: [(&str, &Arc<Mutex<()>>, Verb<'_>); 4] = [
        ("push", &the_folders, &|say| {
            push(&piece, &reach, say);
        }),
        ("update", &the_folders, &|say| {
            update(&piece, &UpdateStep::FetchOnly, &reach, say);
        }),
        ("update of a clone", &the_clones, &|say| {
            update_clone(&clone, &UpdateStep::FetchOnly, &reach, say);
        }),
        ("push from a runner", &the_clones, &|say| {
            push_from_a_runner(&runners, &reach, say);
        }),
    ];
    for (verb, lock, run) in verbs {
        let (say, said) = mpsc::channel();
        let first = std::thread::scope(|scope| {
            let held = lock.lock().unwrap();
            scope.spawn(move || {
                run(&mut |line| {
                    let _ = say.send(line);
                });
            });
            let first = said.recv_timeout(IN_TIME);
            drop(held);
            first
        });
        let first = first.unwrap_or_else(|_| panic!("{verb} waited and said nothing"));
        assert!(matches!(&first, Say::Info(_)), "{verb}: {first:?}");
        let first = first.to_string();
        assert!(first.contains("waiting"), "{verb}: {first}");
        assert!(first.contains(REPO), "{verb}: {first}");
    }
}
