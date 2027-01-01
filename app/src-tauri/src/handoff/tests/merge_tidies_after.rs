// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A task's Merge answers as soon as the merge is done, and its folder's tidy runs after it,
//! off the person's press (#8021): the forges it asks are set up on a thread of its own, the
//! chats open are read when it runs, and the window is told once, when it ends, that the task's
//! row changed.
//!
//! The forges the tidy is handed are a spy's: set up once per tidy, it holds the tidy there
//! until the test lets it go, so what the merge answered is read while the tidy has not yet
//! asked anything. A setup on the merge's own thread is the press waiting for the forge.
//!
//! **What keeps the forge off the press is the whole tidy running on the thread the merge
//! starts**: the setup, every ask and the removal are made there, so the spy, held at the
//! setup, stands for every forge ask the tidy makes. A tidy that cannot get a thread is not
//! run at all: the merge still answers, and the folder stays (fail closed).

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::thread::ThreadId;

use purlis_core::planechange::Kind;

use super::*;

/// The forges a merge's tidy is handed, held until the test lets them go.
struct HeldForges {
    /// The thread the merge was asked on.
    merging_on: Mutex<Option<ThreadId>>,
    /// How many times the forges were set up.
    set_up: AtomicUsize,
    /// Whether they were set up on the merge's own thread: the press waited for the forge.
    on_the_press: AtomicBool,
    /// How many times a forge was asked of a branch.
    asked: Arc<AtomicUsize>,
    /// Told when a tidy has come to its forges, off the press.
    reached: Mutex<mpsc::Sender<()>>,
    /// What lets a tidy held at its forges go on.
    release: Mutex<mpsc::Receiver<()>>,
}

impl HeldForges {
    fn new() -> (Arc<Self>, mpsc::Receiver<()>, mpsc::Sender<()>) {
        let (reached, reaching) = mpsc::channel();
        let (releasing, release) = mpsc::channel();
        let forges = Arc::new(Self {
            merging_on: Mutex::new(None),
            set_up: AtomicUsize::new(0),
            on_the_press: AtomicBool::new(false),
            asked: Arc::default(),
            reached: Mutex::new(reached),
            release: Mutex::new(release),
        });
        (forges, reaching, releasing)
    }

    fn setting_up(self: &Arc<Self>) -> crate::dispatches::SetsUpForges {
        let held = Arc::clone(self);
        Arc::new(move |_root: &Path| {
            held.set_up.fetch_add(1, Ordering::SeqCst);
            let here = std::thread::current().id();
            if *held.merging_on.lock().expect("the merge's thread") == Some(here) {
                held.on_the_press.store(true, Ordering::SeqCst);
            } else {
                let _ = held.reached.lock().expect("told").send(());
                let _ = held.release.lock().expect("held").recv();
            }
            let asked = Arc::clone(&held.asked);
            Arc::new(move |_: &str, _: &str, _: &str| {
                asked.fetch_add(1, Ordering::SeqCst);
                purlis_core::finished::merged::Request::None
            })
        })
    }
}

/// What the window is told the rows changed: one `()` per change of the chats' own kind.
fn rows_told() -> (crate::planewatch::Changed, mpsc::Receiver<()>) {
    let (tell, told) = mpsc::channel();
    let tell = Mutex::new(tell);
    let changed: crate::planewatch::Changed = Arc::new(move |_, what: crate::planewatch::What| {
        for change in what.unwrap_or_default() {
            if change.kind == Kind::Chats {
                let _ = tell.lock().expect("the rows told").send(());
            }
        }
    });
    (changed, told)
}

/// How many times the rows were told changed since the last look.
fn told_since(told: &mpsc::Receiver<()>) -> usize {
    told.try_iter().count()
}

/// A project whose task, ended, made a commit on the branch purlis cut for it, and whose
/// folder no chat stands in: what Merge… lands is that commit.
struct Merging {
    plane: Plane,
    held: Arc<Held>,
    dispatch: String,
    folder: PathBuf,
}

fn a_task_to_merge(planes: &Planes) -> Merging {
    let plane = a_plane_with_personas();
    let id = planes.open(&plane.root);
    let held = planes.held(&id).expect("held");
    let clone = a_clone(held.root());
    let asking = a_chat_as(&held, &plane.root, Some("steward"), &clone);
    let (said, _) = dispatch_in(
        &held,
        &id,
        &Tickets::default(),
        asking,
        (None, "check the queue"),
        "worktree",
    );
    let Answer::Dispatched { chat, .. } = said else {
        panic!("dispatched, not {said:?}")
    };
    let tree = the_worktree(&held, chat);
    let dispatch = dispatch_records(&held).remove(0).id;
    let folder = held
        .root()
        .join("workspaces/alpha/.worktrees/api")
        .join(&tree.piece);
    std::fs::write(folder.join("fix.txt"), "fixed\n").expect("its work");
    git(&folder, &["add", "-A"]);
    git(&folder, &["commit", "-q", "-m", "fix"]);
    // Its chat closes while another stands in the folder, so the close takes nothing away, and
    // then that one closes too: only the merge's tidy looks at the folder.
    let squatter = a_chat_as(&held, &plane.root, Some("steward"), &folder);
    let _ = held.close_chat(chat);
    let _ = held.close_chat(squatter);
    Merging {
        plane,
        held,
        dispatch,
        folder,
    }
}

/// [`a_task_to_merge`] with no chat ever started: its folder cut and its record written and
/// ended as a dispatch's are, so no chat's program is run.
fn an_ended_task_with_no_chat(planes: &Planes) -> Merging {
    use purlis_core::dispatchrecord::{self, Asker, ChatRef, Mode, Opening, Place, Worker};
    let plane = a_plane_with_personas();
    let id = planes.open(&plane.root);
    let held = planes.held(&id).expect("held");
    a_clone(held.root());
    let dispatch = dispatchrecord::mint();
    let repo = purlis_core::dispatchplace::Repo {
        workspace: "alpha".to_owned(),
        repo: "api".to_owned(),
        piece: None,
        from_default: false,
        on: None,
        branch: None,
    };
    let cut = purlis_core::dispatchplace::cut(
        held.root(),
        &repo,
        "check the queue",
        &dispatch,
        &crate::gitbroker::isolation(),
    )
    .expect("cut");
    let chat = |number: u32, name: &str| ChatRef {
        chat: number,
        id: None,
        name: name.to_owned(),
        persona: None,
    };
    let now = jiff::Timestamp::now();
    dispatchrecord::open_as(
        held.root(),
        dispatch.clone(),
        Opening {
            mode: Mode::Task,
            asker: Asker {
                chat: chat(1, "steward 1"),
                workspace: Some(cut.workspace.clone()),
                by_person: false,
                session_record: None,
                rest: Default::default(),
            },
            persona: None,
            worker: Worker {
                chat: chat(7, "check the queue"),
                harness: None,
                profile: None,
                session_record: None,
                rest: Default::default(),
            },
            task: Some("check the queue".to_owned()),
            place: Place {
                workspace: Some(cut.workspace.clone()),
                folder: None,
                worktree: Some(dispatchrecord::Worktree {
                    repo: cut.repo.clone(),
                    piece: cut.piece.clone(),
                    branch: Some(cut.branch.clone()),
                    there_before: false,
                    removed: None,
                    kept: Vec::new(),
                    rest: Default::default(),
                }),
                rest: Default::default(),
            },
            brief: "b".to_owned(),
            report_owed: true,
        },
        now,
    )
    .expect("a record");
    dispatchrecord::close(
        held.root(),
        &dispatch,
        dispatchrecord::Ending::default(),
        now,
    )
    .expect("ended");
    std::fs::write(cut.path.join("fix.txt"), "fixed\n").expect("its work");
    git(&cut.path, &["add", "-A"]);
    git(&cut.path, &["commit", "-q", "-m", "fix"]);
    Merging {
        plane,
        held,
        dispatch,
        folder: cut.path,
    }
}

/// How the task's row says its folder stands, as its dispatch record says it.
fn standing_of(held: &Held, dispatch: &str) -> String {
    let record = purlis_core::dispatchrecord::read(held.root(), dispatch).expect("the record");
    crate::dispatches::worktree_row(held.root(), &record)
        .expect("its row lists the folder")
        .standing
}

/// Merges as the window's answer does, on this thread, and answers once the merge has; the
/// spy is told this is the press's thread.
fn merged(forges: &HeldForges, m: &Merging) -> crate::taskchanges::TaskMerged {
    let seen = crate::taskchanges::merge_asked(&m.held, &m.dispatch).expect("what it would land");
    *forges.merging_on.lock().expect("the merge's thread") = Some(std::thread::current().id());
    crate::taskchanges::merge(&m.held, &m.dispatch, &seen).expect("merged")
}

#[test]
fn a_merge_returns_before_its_tidy_asks_the_forge() {
    let (forges, reaching, release) = HeldForges::new();
    let (changed, told) = rows_told();
    let planes = planes()
        .telling_changes(changed)
        .setting_up_forges_with(forges.setting_up());
    let m = a_task_to_merge(&planes);
    let _ = told_since(&told);

    let answer = merged(&forges, &m);

    assert!(
        !forges.on_the_press.load(Ordering::SeqCst),
        "the merge waited for its tidy's forges before it answered"
    );
    assert_eq!(forges.asked.load(Ordering::SeqCst), 0, "nothing asked yet");
    assert!(answer.branch.starts_with("check-the-queue"), "{answer:?}");
    reaching
        .recv()
        .expect("the tidy comes to its forges, off the press");
    // Held there: the folder is as the merge left it, and the window is told nothing yet.
    assert!(m.folder.is_dir());
    assert_eq!(standing_of(&m.held, &m.dispatch), "kept");
    assert_eq!(told_since(&told), 0, "nothing told while the tidy is held");

    release.send(()).expect("let go");
    told.recv().expect("the tidy's end is told");

    // Its branch is on its base: the folder went with it, and the record says so.
    assert!(m.folder.symlink_metadata().is_err(), "its folder is gone");
    assert_eq!(standing_of(&m.held, &m.dispatch), "merged");
    assert_eq!(told_since(&told), 0, "told once");
    assert_eq!(forges.set_up.load(Ordering::SeqCst), 1, "set up once");
    // A branch on its base is finished without a word from the forge (`finished::own`).
    assert_eq!(forges.asked.load(Ordering::SeqCst), 0);
    drop(m.plane);
}

#[test]
fn the_merge_s_tidy_keeps_a_folder_a_chat_opened_after_the_press_stands_in() {
    let (forges, reaching, release) = HeldForges::new();
    let (changed, told) = rows_told();
    let planes = planes()
        .telling_changes(changed)
        .setting_up_forges_with(forges.setting_up());
    let m = a_task_to_merge(&planes);

    merged(&forges, &m);
    assert!(!forges.on_the_press.load(Ordering::SeqCst));
    reaching
        .recv()
        .expect("the tidy comes to its forges, off the press");
    // A chat opened in the folder after the press, while the tidy is held.
    let _late = a_chat_as(&m.held, &m.plane.root, Some("steward"), &m.folder);
    let _ = told_since(&told);

    release.send(()).expect("let go");
    told.recv().expect("the tidy's end is told");

    // The chats open were read as the tidy ran: the one standing in the folder keeps it.
    assert!(m.folder.is_dir(), "its folder stays");
    assert_eq!(standing_of(&m.held, &m.dispatch), "kept");
    assert_eq!(told_since(&told), 0, "told once");
    assert_eq!(forges.set_up.load(Ordering::SeqCst), 1);
}

#[test]
fn a_merge_whose_tidy_cannot_start_answers_and_keeps_the_folder() {
    let (forges, _reaching, _release) = HeldForges::new();
    let planes = planes()
        .setting_up_forges_with(forges.setting_up())
        .starting_tidies_with(Arc::new(|_| {
            Err(std::io::Error::other(
                "no thread for a tidy, as the test wants",
            ))
        }));
    let m = an_ended_task_with_no_chat(&planes);

    let answer = merged(&forges, &m);

    assert!(answer.branch.starts_with("check-the-queue"), "{answer:?}");
    assert!(m.folder.is_dir(), "its folder stays");
    assert_eq!(standing_of(&m.held, &m.dispatch), "kept");
    assert_eq!(forges.set_up.load(Ordering::SeqCst), 0, "no tidy ran");
}
