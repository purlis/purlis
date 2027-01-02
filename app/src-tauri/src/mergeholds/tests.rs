// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The app's half of a held merge (R-114, Q239): what it answers the hook, what it holds, and
//! what it records, through a project that stands in for the app's and a forge read that stands
//! in for the forge.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

use purlis_core::askoutcome::{About, Answer as Told, Outcome};
use purlis_core::eventlog::stops::Stop;
use purlis_core::forge::checks::{Checks, Ci};
use purlis_core::forge::mergestance::Unlisted;
use purlis_core::forge::pr::{Changes, HeadAt, Landing, Repo as OnForge};
use purlis_core::forge::proxy::{HeadWaits, MergeWaits};
use purlis_core::forge::transport::{Call, NoAnswer, Reply, Transport};
use purlis_core::hookwire::{Answer, MergeAsk};
use purlis_core::mergehold::{self, HeadSha, MergeKey, Request, Reread, Seen, TheLock};

use super::{MergeHolds, MovingHeads, Project, answer_within};

const HEAD: &str = "0123456789abcdef0123456789abcdef01234567";
const MOVED: &str = "89abcdef0123456789abcdef0123456789abcdef";

/// What a slow forge gives late (#10801).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Late {
    /// Where the request stands: without it nothing is read.
    Head,
    /// The checks at its head, which are then unknown.
    Checks,
    /// The repo's lock, and with it the required checks where they are not asked for apart
    /// (#11078).
    Lock,
}

/// A project with one clone of `o/r` on github.com, which its inventory lists.
struct Fake {
    _dir: tempfile::TempDir,
    root: PathBuf,
    clone: PathBuf,
    open: bool,
    /// Chats open beside chat 4, where `open` (#9989).
    also_open: Vec<u32>,
    rate: Result<(), String>,
    holds: MergeHolds,
    read: Mutex<Result<mergehold::Read, String>>,
    recorded: Mutex<Vec<(u32, Stop)>>,
    /// What the forge gives of the request's changes (Q277): View changes reads them here.
    changes: Mutex<Result<Changes, String>>,
    /// How often the window was told the asks may have moved.
    redrawn: Arc<Mutex<usize>>,
    /// Where set, the forge's read of whether the request landed says it has started, then waits
    /// to be told to answer: what happens meanwhile is the test's.
    landed_waits: Mutex<Option<(Sender<()>, Receiver<()>)>>,
    /// Every count of commits asked of the forge: from, to.
    counted: Mutex<Vec<(String, String)>>,
    /// Whether the forge has the request queued or merged at the head asked about (#9038).
    landing: Mutex<Option<Landing>>,
    /// Where set, how long the forge takes to give this: a read given less has it late, and no
    /// test waits on the clock (#10801).
    slow: Mutex<Option<(Late, std::time::Duration)>>,
    /// How long each read of the forge was given, in turn.
    waited: Mutex<Vec<std::time::Duration>>,
    /// Whether each read of the forge read the repo's lock, in turn (#9480).
    locks: Mutex<Vec<TheLock>>,
    /// Every Inbox update kept: the chat, its key and what it says (#9463).
    updates: Mutex<Vec<(u32, String, String)>>,
    /// What the window was told of the queued requests the forge does not say of, in turn.
    unread: Mutex<Vec<Vec<super::QueuedUnread>>>,
    /// Every outcome a chat was told (#9463).
    told: Mutex<Vec<(u32, Outcome)>>,
    /// The commit the forge says the request merged as (#9920).
    merge_commit: Mutex<Option<String>>,
    /// The merges to tell their chats of once the person is answered (#11020).
    after_the_press: Mutex<Vec<(u32, MergeKey, OnForge)>>,
    /// Which request each telling of the window named as refused, in turn (#9592).
    refused_told: Mutex<Vec<Option<super::QueuedUnread>>>,
    /// How many reads of where a request landed a retarget started (#9592).
    landing_reads: Mutex<usize>,
    /// Where a test set it, the next such read answers only what is sent here (#9592).
    landing_gate: Mutex<Option<Receiver<Option<Landing>>>>,
    /// How long each retarget waited on a read of where a request landed, in turn (#9625).
    landing_waited: Mutex<Vec<std::time::Duration>>,
    /// Where set, each such wait runs out at once, as if the forge had not answered within it:
    /// no test waits on the clock (#9625).
    landing_late: Mutex<bool>,
    /// Where set, the next such wait says here that it has begun, then waits (#9625).
    landing_waiting: Mutex<Option<Sender<()>>>,
    /// The last read of where a request landed a retarget started (#9625).
    landing_read: Mutex<Option<mergehold::LandedRead>>,
    /// What a retarget of request 12 was answered as each time the forge was read of where a
    /// request landed (#9592).
    waits_at_landed: Mutex<Vec<Option<MergeWaits>>>,
    /// What a retarget of request 12 was answered as each time a stop was recorded (#9592).
    waits_at_record: Mutex<Vec<Option<MergeWaits>>>,
    /// Whether chat 4's merges are held only because this machine has not accepted the
    /// project's policy (#9845, #7779).
    unaccepted: bool,
    /// Whether the project's `[merge_lineage]` waits for its Accept (R-241).
    key_unaccepted: bool,
    /// What purlis's records say of request 12, and `None` where they were not read (#10656).
    says: Mutex<Option<mergehold::Recorded>>,
    /// How each read of the records was to judge a ready vouch.
    judged: Mutex<Vec<super::Judging>>,
    /// The time, where a test pins it (#10508).
    clock: Mutex<Option<u64>>,
}

/// What the forge says of request 12 at `sha`: a title, an author, passed checks and a ruleset
/// on `main`, none of which the chat said.
fn at(sha: &str) -> mergehold::Read {
    mergehold::Read {
        at: HeadAt {
            sha: sha.to_owned(),
            base: "main".to_owned(),
            title: "Add the parser".to_owned(),
            author: "octo".to_owned(),
            squash: false,
            conflicts: false,
            from: None,
        },
        facts: facts(),
    }
}

pub(crate) fn facts() -> mergehold::Facts {
    mergehold::Facts {
        title: "Add the parser".to_owned(),
        author: "octo".to_owned(),
        checks: Checks {
            total: Some(1),
            ci: Ci::Passed,
            why: None,
            failed: Vec::new(),
            each: Vec::new(),
        },
        ruleset: mergehold::Ruleset::Protects,
        gaps: "the gaps of the lock".to_owned(),
        approved_by: None,
        squash: false,
        read_at: 40,
        required: purlis_core::forge::checks::Required::Unnamed,
        reviews_read: true,
        skips_checks: None,
    }
}

impl Fake {
    fn new() -> Self {
        let dir = tempfile::tempdir().expect("a directory");
        let root = dir.path().canonicalize().expect("a real path");
        let clone = root.join("repos").join("r");
        std::fs::create_dir_all(&clone).expect("the clone");
        let git = |args: &[&str]| {
            let mut command = std::process::Command::new("git");
            command.args(args).current_dir(&clone);
            let ran = purlis_core::forklock::output(&mut command).expect("git runs");
            assert!(ran.status.success(), "{args:?}");
        };
        git(&["init", "-q"]);
        git(&["remote", "add", "origin", "https://github.com/o/r.git"]);
        let fake = Self {
            _dir: dir,
            root,
            clone,
            open: true,
            also_open: Vec::new(),
            rate: Ok(()),
            holds: MergeHolds::default(),
            read: Mutex::new(Ok(at(HEAD))),
            recorded: Mutex::new(Vec::new()),
            changes: Mutex::new(Ok(Changes {
                text: format!("diff of main...{}", &HEAD[..7]),
                whole: true,
            })),
            redrawn: Arc::default(),
            landed_waits: Mutex::new(None),
            counted: Mutex::new(Vec::new()),
            landing: Mutex::new(Some(Landing::Open)),
            slow: Mutex::new(None),
            waited: Mutex::new(Vec::new()),
            locks: Mutex::new(Vec::new()),
            updates: Mutex::new(Vec::new()),
            unread: Mutex::new(Vec::new()),
            told: Mutex::new(Vec::new()),
            merge_commit: Mutex::new(None),
            after_the_press: Mutex::new(Vec::new()),
            refused_told: Mutex::new(Vec::new()),
            landing_reads: Mutex::new(0),
            landing_gate: Mutex::new(None),
            landing_waited: Mutex::new(Vec::new()),
            landing_late: Mutex::new(false),
            landing_waiting: Mutex::new(None),
            landing_read: Mutex::new(None),
            waits_at_landed: Mutex::new(Vec::new()),
            waits_at_record: Mutex::new(Vec::new()),
            unaccepted: false,
            key_unaccepted: false,
            says: Mutex::new(Some(mergehold::Recorded::default())),
            judged: Mutex::new(Vec::new()),
            clock: Mutex::new(None),
        };
        fake.lists("o/r", "https://github.com/o/r");
        fake
    }

    /// The inventory lists `path` on github with this web address.
    fn lists(&self, path: &str, web: &str) {
        let at = purlis_core::inventory::path(&self.root);
        std::fs::create_dir_all(at.parent().expect("its folder")).expect("the inventory");
        let row = serde_json::json!({"path_with_namespace": path, "forge": "github",
                                     "web_url": web});
        std::fs::write(at, serde_json::json!({"repos": [row]}).to_string()).expect("written");
    }

    fn ask(&self, number: u64) -> MergeAsk {
        MergeAsk {
            chat: 4,
            request: Request {
                repo: None,
                number,
                act: Default::default(),
                pin: None,
            },
            cwd: self.clone.display().to_string(),
        }
    }

    /// Waits until the last read of where a request landed has answered, so the next retarget
    /// reads the forge anew rather than joining it (#9625).
    fn answered(&self) {
        let read = self.landing_read.lock().unwrap().clone();
        let said = read
            .expect("a read was started")
            .within(std::time::Duration::from_secs(60));
        assert!(said.is_some(), "the read answered");
    }

    fn holds_recorded(&self) -> usize {
        self.recorded
            .lock()
            .unwrap()
            .iter()
            .filter(|(chat, stop)| *chat == 4 && matches!(stop, Stop::Hold(_)))
            .count()
    }
}

impl Project for Fake {
    fn root(&self) -> &Path {
        &self.root
    }
    fn merges_unaccepted(&self, chat: u32) -> bool {
        self.unaccepted && chat == 4
    }
    fn key_unaccepted(&self, chat: u32) -> bool {
        self.key_unaccepted && chat == 4
    }
    fn is_open(&self, chat: u32) -> bool {
        self.open && (chat == 4 || self.also_open.contains(&chat))
    }
    fn allow(&self, _chat: u32) -> Result<(), String> {
        self.rate.clone()
    }
    fn holds(&self) -> &MergeHolds {
        &self.holds
    }
    fn now(&self) -> u64 {
        self.clock
            .lock()
            .unwrap()
            .unwrap_or_else(crate::sandboxing::now_secs)
    }
    fn read(
        &self,
        on: &OnForge,
        number: u64,
        within: std::time::Duration,
        lock: TheLock,
    ) -> Result<mergehold::Read, String> {
        self.waited.lock().unwrap().push(within);
        self.locks.lock().unwrap().push(lock);
        // GitHub's, or GitLab's where a test puts the ask there (#9920).
        assert_eq!(on.path, "o/r");
        assert!(
            ["github.com", "gitlab.com"].contains(&on.forge.host.as_str()),
            "{on:?}"
        );
        assert!(number > 0);
        let late = (*self.slow.lock().unwrap())
            .filter(|(_, takes)| *takes > within)
            .map(|(what, _)| what);
        if late == Some(Late::Head) {
            return Err(format!("the forge did not answer within {within:?}"));
        }
        // As the core's read does: a read that skips the lock says it was not read.
        self.read.lock().unwrap().clone().map(|mut read| {
            if lock == TheLock::Skipped {
                read.facts.ruleset =
                    mergehold::Ruleset::Unknown(mergehold::LOCK_NOT_READ.to_owned());
                read.facts.gaps = String::new();
            }
            if late == Some(Late::Checks) {
                read.facts.checks = Checks {
                    total: None,
                    ci: Ci::Unknown,
                    why: Some(mergehold::LATE.to_owned()),
                    failed: Vec::new(),
                    each: Vec::new(),
                };
            }
            // As the core's read does: what the lock's late read was to give is not read.
            if late == Some(Late::Lock) && lock != TheLock::Skipped {
                read.facts.ruleset = mergehold::Ruleset::Unknown(mergehold::LATE.to_owned());
                read.facts.gaps = String::new();
                let apart =
                    lock == TheLock::ReadApart || within <= mergehold::THE_FORGE_IS_READ_WITHIN;
                if !apart {
                    read.facts.required = purlis_core::forge::checks::Required::Unread;
                }
            }
            read
        })
    }
    fn recorded(
        &self,
        on: &OnForge,
        _number: u64,
        at: &HeadAt,
        judging: super::Judging,
    ) -> Option<mergehold::Recorded> {
        self.judged.lock().unwrap().push(judging);
        assert_eq!(on.path, "o/r");
        assert!(!at.sha.is_empty());
        self.says.lock().unwrap().clone()
    }
    fn chat_name(&self, id: &str) -> Option<String> {
        (id == "chat-one").then(|| "Fix `login`".to_owned())
    }
    fn record(&self, chat: u32, stop: Stop) {
        let waits = self.holds.waits_on("github.com", 443, "o/r", 12);
        self.waits_at_record.lock().unwrap().push(waits);
        self.recorded.lock().unwrap().push((chat, stop));
    }
    fn keep_update(&self, chat: Option<u32>, key: String, says: String) {
        // No chat is number 0.
        let chat = chat.unwrap_or_default();
        self.updates.lock().unwrap().push((chat, key, says));
    }
    fn tell_chat(&self, chat: u32, outcome: Outcome) {
        self.told.lock().unwrap().push((chat, outcome));
    }
    fn moved(&self) {
        *self.redrawn.lock().unwrap() += 1;
    }
    fn queue_unread_moved(&self, refused: Option<super::QueuedUnread>) {
        let unread = super::unread_shown(&self.holds);
        self.unread.lock().unwrap().push(unread);
        self.refused_told.lock().unwrap().push(refused);
    }
    fn changes(&self, on: &OnForge, base: &str, head: &str) -> Result<Changes, String> {
        assert_eq!(
            (on.path.as_str(), on.forge.host.as_str(), base),
            ("o/r", "github.com", "main"),
            "the changes are read from the forge the ask was raised on, never a clone"
        );
        assert_eq!(head, HEAD);
        self.changes.lock().unwrap().clone()
    }
    fn commits(&self, on: &OnForge, from: &HeadSha, to: &HeadSha) -> Option<u32> {
        assert_eq!(on.path, "o/r");
        self.counted
            .lock()
            .unwrap()
            .push((from.as_str().to_owned(), to.as_str().to_owned()));
        Some(2)
    }
    fn landed(&self, on: &OnForge, key: &MergeKey) -> Option<Landing> {
        let waits = self.holds.waits_on("github.com", 443, "o/r", 12);
        self.waits_at_landed.lock().unwrap().push(waits);
        assert_eq!(on.path, "o/r");
        assert_eq!(key.head.as_str(), HEAD, "read at the ask's own head");
        // Taken out first, so a read meanwhile on another thread does not wait on the lock.
        let waits = self.landed_waits.lock().unwrap().take();
        if let Some((started, answer)) = waits {
            started.send(()).unwrap();
            answer.recv().unwrap();
        }
        *self.landing.lock().unwrap()
    }
    fn merge_commit(&self, on: &OnForge, key: &MergeKey) -> Option<String> {
        assert_eq!(on.path, "o/r");
        assert_eq!(key.number, 12);
        self.merge_commit.lock().unwrap().clone()
    }
    fn tell_merged_after(&self, session: u32, key: &MergeKey, on: &OnForge) {
        self.after_the_press
            .lock()
            .unwrap()
            .push((session, key.clone(), on.clone()));
    }
    fn read_landing(&self, on: &OnForge, key: &MergeKey) -> mergehold::LandedRead {
        assert_eq!(on.path, "o/r");
        assert_eq!(key.head.as_str(), HEAD, "read at the ask's own head");
        *self.landing_reads.lock().unwrap() += 1;
        let landing = *self.landing.lock().unwrap();
        let gate = self.landing_gate.lock().unwrap().take();
        let read = mergehold::LandedRead::alongside(move || match gate {
            Some(gate) => gate.recv().unwrap_or(landing),
            None => landing,
        });
        *self.landing_read.lock().unwrap() = Some(read.clone());
        read
    }
    fn landed_within(
        &self,
        read: &mergehold::LandedRead,
        within: std::time::Duration,
    ) -> Option<Option<Landing>> {
        self.landing_waited.lock().unwrap().push(within);
        if *self.landing_late.lock().unwrap() {
            return read.within(std::time::Duration::ZERO);
        }
        if let Some(waiting) = self.landing_waiting.lock().unwrap().take() {
            waiting.send(()).unwrap();
        }
        read.within(within)
    }
}

/// The person pressed Merge once on chat 4's ask at [`HEAD`]: the window read it again and
/// asked once more (Q269).
fn asked_once_more(project: &Fake) {
    super::reread(project, 4, "o/r", 12, HEAD, Reread::AsksOnceMore).expect("asked once more");
}

/// How a case sets its project up.
type Setup = Box<dyn Fn(&mut Fake)>;

/// What a press that merged request 12 into main as asked returns, where the forge did not give
/// its merge commit (#9920).
fn merged_as_asked() -> Result<super::Pressed, super::Refused> {
    Ok(super::Pressed {
        told: Told::Merged {
            base: "main".to_owned(),
            commit: None,
            by_queue: false,
        },
        surprise: None,
    })
}

/// What a press that put request 12 in main's merge queue returns (#9920): at the place the
/// forge contract's recording of GitHub's enqueue names, first (#9949).
fn queued_as_asked() -> Result<super::Pressed, super::Refused> {
    Ok(super::Pressed {
        told: Told::Queued {
            base: "main".to_owned(),
            position: Some(1),
        },
        surprise: None,
    })
}

/// What the chat is told, where the app raised no ask.
fn refused(answer: Answer) -> String {
    match answer {
        Answer::No { why } => why,
        other => panic!("no ask was raised, so no MergeHeld: {other:?}"),
    }
}

/// [`answer_within`] as a hook asks it: the forge read within the hook's wait.
fn answer(project: &dyn Project, ask: &MergeAsk) -> Answer {
    answer_within(project, ask, mergehold::THE_FORGE_IS_READ_WITHIN, None)
}

/// #9317: a hook waits on its merge's read for [`mergehold::THE_FORGE_IS_READ_WITHIN`], but a
/// merge the forge route hands over has no hook waiting, so its read is given the time a cold
/// read of the forge takes, as the window's re-reads are. The route answers through
/// `handed`, which reads within the second.
#[test]
fn only_a_hooks_merge_is_read_within_the_hooks_wait() {
    let project = Fake::new();
    assert!(matches!(
        answer(&project, &project.ask(12)),
        Answer::MergeHeld { .. }
    ));
    assert!(matches!(
        answer_within(
            &project,
            &project.ask(12),
            mergehold::THE_FORGE_IS_READ_OFF_THE_HOOK_WITHIN,
            None
        ),
        Answer::MergeHeld { .. }
    ));
    super::reread(&project, 4, "o/r", 12, HEAD, Reread::Watches).expect("re-read");

    assert_eq!(
        *project.waited.lock().unwrap(),
        [
            mergehold::THE_FORGE_IS_READ_WITHIN,
            mergehold::THE_FORGE_IS_READ_OFF_THE_HOOK_WITHIN,
            mergehold::THE_FORGE_IS_READ_OFF_THE_HOOK_WITHIN,
        ]
    );
    assert!(
        mergehold::THE_FORGE_IS_READ_OFF_THE_HOOK_WITHIN >= mergehold::THE_FORGE_IS_READ_WITHIN * 5
    );
}

/// #9845, #7779: a merge held only because this machine has not accepted the project's policy
/// says so on its row in Asks, at the head it was raised at and at a head a try again moved it
/// to; one held by the policy itself says nothing of it.
#[test]
fn a_merge_held_only_by_an_unaccepted_policy_says_so_on_its_row() {
    let project = Fake::new();
    assert!(matches!(
        answer(&project, &project.ask(12)),
        Answer::MergeHeld { .. }
    ));
    let row = |project: &Fake| match crate::asking::merge_hold(&project.holds.every()[0]).answer {
        crate::asking::AnswerPath::MergeHold { facts, .. } => facts.unaccepted,
        other => panic!("{other:?}"),
    };
    assert!(!row(&project), "held by the policy itself: nothing said");

    let mut project = Fake::new();
    project.unaccepted = true;
    assert!(matches!(
        answer(&project, &project.ask(12)),
        Answer::MergeHeld { .. }
    ));
    assert!(
        row(&project),
        "held only by the acceptance: said on its row"
    );

    *project.read.lock().unwrap() = Ok(at(MOVED));
    assert!(matches!(
        answer(&project, &project.ask(12)),
        Answer::MergeHeld { .. }
    ));
    assert_eq!(project.holds.every()[0].key.head.as_str(), MOVED);
    assert!(row(&project), "the ask at the moved head says it too");
}

/// #9845: once the person presses Accept, a merge held only by the unaccepted policy no longer
/// says on its row that the policy is not accepted, though the ask still waits for its press.
#[test]
fn a_merges_row_stops_saying_the_policy_is_unaccepted_once_it_is_accepted() {
    let mut project = Fake::new();
    project.unaccepted = true;
    assert!(matches!(
        answer(&project, &project.ask(12)),
        Answer::MergeHeld { .. }
    ));
    let row =
        |project: &Fake| match crate::asking::merge_hold(&super::waiting_now(project)[0]).answer {
            crate::asking::AnswerPath::MergeHold { facts, .. } => facts.unaccepted,
            other => panic!("{other:?}"),
        };
    assert!(row(&project), "not accepted yet: said on its row");

    project.unaccepted = false;
    assert_eq!(project.holds.every().len(), 1, "the ask still waits");
    assert!(!row(&project), "accepted: its row no longer says so");
}

/// R-241: a merge that wants only the key says on its row that its Accept waits, and stops saying it
/// once the person accepts it. One that wants something else too, or that another rule held, says
/// nothing of it.
#[test]
fn a_merge_held_only_for_the_accept_of_merge_lineage_says_so_on_its_row() {
    use purlis_core::forge::createdbranches::NotOwned;
    use purlis_core::forge::proxy::MergeHeldBy;
    let beyond = |the_key_alone| MergeHeldBy::NotOwned {
        why: Some(NotOwned::MoreThanOneStep {
            owner: Some("the builder".to_owned()),
            the_key_alone,
        }),
        request: 12,
    };
    let row =
        |project: &Fake| match crate::asking::merge_hold(&super::waiting_now(project)[0]).answer {
            crate::asking::AnswerPath::MergeHold { facts, .. } => (facts.key_only, facts.reason),
            other => panic!("{other:?}"),
        };
    for (why, waits, says) in [
        (beyond(true), true, true),
        (beyond(false), true, false),
        (MergeHeldBy::HeadUnread, true, false),
        (beyond(true), false, false),
    ] {
        let mut project = Fake::new();
        project.key_unaccepted = waits;
        let within = mergehold::THE_FORGE_IS_READ_OFF_THE_HOOK_WITHIN;
        let asked = super::answer_within(&project, &project.ask(12), within, Some(&why));
        assert!(matches!(asked, Answer::MergeHeld { .. }), "{asked:?}");
        let (key_only, reason) = row(&project);
        assert_eq!(key_only, says, "{why:?}, waits: {waits}");
        assert_eq!(reason, Some(why.said()), "the rule is said first");
        project.key_unaccepted = false;
        assert!(!row(&project).0, "accepted");
    }
}

#[test]
fn a_held_merge_is_asked_once_and_a_try_again_at_a_moved_head_is_a_new_ask() {
    let project = Fake::new();
    let said = match answer(&project, &project.ask(12)) {
        Answer::MergeHeld { said } => said,
        other => panic!("{other:?}"),
    };
    assert!(
        said.contains("The person is asked in Asks to merge request 12 of o/r"),
        "{said}"
    );
    let waiting = project.holds.every();
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0].key.head.as_str(), HEAD);
    assert_eq!(waiting[0].key.base.as_str(), "main");
    assert_eq!(project.holds_recorded(), 1);

    // Q242: the branch moved and the chat tried again: a new ask at the head the forge says
    // now, held and recorded as one, and the ask at the old head is gone.
    *project.read.lock().unwrap() = Ok(at(MOVED));
    assert!(matches!(
        answer(&project, &project.ask(12)),
        Answer::MergeHeld { .. }
    ));
    let waiting = project.holds.every();
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0].key.head.as_str(), MOVED);
    assert_eq!(project.holds_recorded(), 2);

    // A try again at the same head is still that one ask, and records nothing more.
    assert!(matches!(
        answer(&project, &project.ask(12)),
        Answer::MergeHeld { .. }
    ));
    assert_eq!(project.holds.every().len(), 1);
    assert_eq!(project.holds_recorded(), 2);
}

/// R-229, Q261: **a held merge's ask is written raised beside its hold, and the person's press
/// as its answer**: Merge allowed, Don't merge refused, each by the window that pressed it.
#[test]
fn a_held_merges_ask_is_written_raised_and_the_press_as_its_answer() {
    use purlis_core::eventlog::stops::{
        Answer as Said, AnsweredBy, AskAnswered, AskGroup, AskRaised,
    };
    let project = Fake::new();
    assert!(matches!(
        answer(&project, &project.ask(12)),
        Answer::MergeHeld { .. }
    ));
    super::answered(&project, 4, true);
    super::answered(&project, 4, false);

    let asks: Vec<Stop> = project
        .recorded
        .lock()
        .unwrap()
        .iter()
        .filter(|(chat, stop)| *chat == 4 && !matches!(stop, Stop::Hold(_)))
        .map(|(_, stop)| stop.clone())
        .collect();
    let by = |answer| {
        Stop::AskAnswered(AskAnswered {
            ask: AskGroup::Hold,
            answer,
            by: AnsweredBy::Window,
        })
    };
    assert_eq!(
        asks,
        [
            Stop::AskRaised(AskRaised {
                ask: AskGroup::Hold
            }),
            by(Said::Allowed),
            by(Said::Refused),
        ]
    );
}

/// Q239 (S3): every way the app raises no ask answers the hook No, in words that say why, and
/// holds and records nothing: the hook's refusal is then a block, which the event log writes.
#[test]
fn a_merge_the_app_raises_no_ask_for_is_answered_no_and_held_nowhere() {
    let cases: Vec<(&str, Setup, &str)> = vec![
        (
            "a chat not open",
            Box::new(|p| p.open = false),
            "not one this app has open",
        ),
        (
            "a chat over its rate",
            Box::new(|p| p.rate = Err("this chat has asked too often.".to_owned())),
            "asked too often",
        ),
        (
            "a repo the inventory does not list",
            Box::new(|p| p.lists("o/other", "https://github.com/o/other")),
            "not one of this project's repos",
        ),
        (
            "a repo listed on another host",
            Box::new(|p| p.lists("o/r", "https://ghe.example.com/o/r")),
            "not one of this project's repos",
        ),
        (
            "a forge read that fails",
            Box::new(|p| *p.read.lock().unwrap() = Err("HTTP 502".to_owned())),
            "could not read it from the forge (HTTP 502)",
        ),
        (
            "a forge read past its time",
            Box::new(|p| {
                *p.read.lock().unwrap() = Err("the forge did not answer in time".to_owned());
            }),
            "did not answer in time",
        ),
    ];
    for (case, setup, says) in cases {
        let mut project = Fake::new();
        setup(&mut project);
        let why = refused(answer(&project, &project.ask(12)));
        assert!(why.contains(says), "{case}: {why}");
        assert!(project.holds.every().is_empty(), "{case}");
        assert_eq!(project.holds_recorded(), 0, "{case}");
    }

    // A repo the command names that is not the clone's.
    let project = Fake::new();
    let mut ask = project.ask(12);
    ask.request.repo = Some("o/elsewhere".try_into().unwrap());
    assert!(refused(answer(&project, &ask)).contains("names o/elsewhere"));
    assert!(project.holds.every().is_empty());

    // One more than a chat may have waiting.
    let project = Fake::new();
    for number in 1..=mergehold::AT_MOST_PER_CHAT as u64 {
        assert!(matches!(
            answer(&project, &project.ask(number)),
            Answer::MergeHeld { .. }
        ));
    }
    let why = refused(answer(&project, &project.ask(99)));
    assert_eq!(
        why,
        "Three of this chat's merges already wait for the person."
    );
    assert_eq!(project.holds.every().len(), mergehold::AT_MOST_PER_CHAT);
    assert_eq!(project.holds_recorded(), mergehold::AT_MOST_PER_CHAT);
}

#[test]
fn a_project_closed_before_the_merge_is_asked_about_answers_no() {
    let gone = std::sync::Weak::new();
    let ask = MergeAsk {
        chat: 4,
        request: Request {
            repo: None,
            number: 12,
            act: Default::default(),
            pin: None,
        },
        cwd: "/".to_owned(),
    };
    assert!(refused(super::asked(&gone, &ask)).contains("closed"));
}

/// The forge contract's recorded exchanges for a press of request 12 of `o/r` at [`HEAD`] on
/// GitHub, a repo with no merge queue: where it stands, how it lands, and its merge at the head.
fn a_github_merge_at_head() -> Vec<serde_json::Value> {
    use serde_json::json;
    let rest = |method: Option<&str>,
                path: &str,
                fields: serde_json::Value,
                out: serde_json::Value| {
        json!({"call": {"endpoint": {"rest": {"method": method, "path": path}}, "fields": fields},
               "reply": {"code": 0, "out": out.to_string(), "err": ""}})
    };
    let contract = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../crates/purlis-core/tests/forge_contract/github/lands_through_queue.json");
    let text = std::fs::read_to_string(contract).expect("the contract's recording");
    let mut probe = serde_json::from_str::<serde_json::Value>(&text).expect("json")["exchanges"]
        .as_array()
        .expect("its exchanges")
        .clone();
    // The recording is of acme/api; this project's repo is o/r.
    probe[0]["call"]["fields"] = json!(
        probe[0]["call"]["fields"]
            .as_array()
            .expect("its fields")
            .iter()
            .map(|field| match field["text"][0].as_str() {
                Some("owner") => json!({"text": ["owner", "o"]}),
                Some("name") => json!({"text": ["name", "r"]}),
                _ => field.clone(),
            })
            .collect::<Vec<_>>()
    );
    probe[0]["reply"]["out"] = json!(
        json!({"data": {"repository": {"pullRequest": {"id": "PR_kwDOAbc",
               "isMergeQueueEnabled": false}}}})
        .to_string()
    );
    // The press reads the request, asks how it lands, reads its base again just before the
    // merge, merges, and reads what it merged into (#9444).
    let pull = github_pull_into("main");
    let mut exchanges = vec![pull.clone()];
    exchanges.extend(probe);
    exchanges.push(pull.clone());
    exchanges.push(rest(
        Some("PUT"),
        "repos/o/r/pulls/12/merge",
        json!([{"text": ["merge_method", "merge"]},
               {"text": ["sha", HEAD]}]),
        json!({"merged": true, "message": "Pull Request successfully merged"}),
    ));
    exchanges.push(pull);
    exchanges
}

/// GitHub's answer for pull request 12 of `o/r` at [`HEAD`], into `base`.
fn github_pull_into(base: &str) -> serde_json::Value {
    let out = serde_json::json!({"number": 12, "title": "Add the parser",
        "user": {"login": "octo"}, "head": {"sha": HEAD},
        "base": {"ref": base, "repo": {"allow_merge_commit": true}}});
    serde_json::json!({"call": {"endpoint": {"rest": {"method": null, "path": "repos/o/r/pulls/12"}},
                                "fields": []},
                       "reply": {"code": 0, "out": out.to_string(), "err": ""}})
}

/// A transport that answers only `exchanges`, in order, and says what was left unasked.
fn recorded(
    exchanges: Vec<serde_json::Value>,
) -> std::sync::Arc<purlis_core::forge::recorded::Recorded> {
    let text = serde_json::json!({"source": "the forge contract's recordings",
                                  "exchanges": exchanges});
    std::sync::Arc::new(
        purlis_core::forge::recorded::Recorded::parse(&text.to_string()).expect("a recording"),
    )
}

/// Q242: the app's press, through purlis's own GitHub client over the forge contract's
/// recordings, merges exactly the ask's request at its head; a press that names the head the
/// ask was at before the branch moved merges nothing, and asks the forge nothing.
#[test]
fn a_press_merges_through_the_forge_only_at_the_head_its_ask_is_at() {
    purlis_core::unsteered!();
    let project = Fake::new();
    assert!(matches!(
        answer(&project, &project.ask(12)),
        Answer::MergeHeld { .. }
    ));
    *project.read.lock().unwrap() = Ok(at(MOVED));
    assert!(matches!(
        answer(&project, &project.ask(12)),
        Answer::MergeHeld { .. }
    ));

    let untouched = recorded(Vec::new());
    let backend_of = |on: &OnForge| on.forge.backend_over(untouched.clone());
    assert_eq!(
        super::press(
            &project.holds,
            4,
            "o/r",
            12,
            HEAD,
            Seen::Protects,
            &backend_of,
            &|| {},
            &|_, _| {},
        ),
        Err(super::Refused {
            said: mergehold::NotMerged::NotHeld.to_string(),
            told: None
        }),
        "the ask at the old head is gone"
    );
    assert_eq!(project.holds.every().len(), 1);

    *project.read.lock().unwrap() = Ok(at(HEAD));
    assert!(matches!(
        answer(&project, &project.ask(12)),
        Answer::MergeHeld { .. }
    ));
    asked_once_more(&project);
    let transport = recorded(a_github_merge_at_head());
    let backend_of = |on: &OnForge| on.forge.backend_over(transport.clone());
    assert_eq!(
        super::press(
            &project.holds,
            4,
            "o/r",
            12,
            HEAD,
            Seen::Protects,
            &backend_of,
            &|| {},
            &|_, _| {},
        ),
        merged_as_asked()
    );
    assert!(project.holds.every().is_empty());
    assert_eq!(transport.unspent().len(), 0, "every recorded call was made");
}

/// Q242: the forge a press reaches is the one its ask was raised on, by host and path: two
/// forges' `o/r` in one project are two repos, and a press on one never reaches the other.
#[test]
fn a_press_reaches_the_forge_its_ask_was_raised_on_by_host_and_path() {
    use purlis_core::forge::{Forge, Kind};
    let holds = MergeHolds::default();
    let on = |host: &str| OnForge {
        forge: Forge {
            kind: Kind::GitHub,
            host: host.to_owned(),
        },
        path: "o/r".to_owned(),
    };
    let key = |head: &str| mergehold::MergeKey {
        repo: "o/r".try_into().expect("a repo"),
        number: 12,
        head: head.try_into().expect("a head"),
        base: "main".try_into().expect("a base"),
    };
    // Chat 4's ask is of github.com's o/r; chat 5's, raised after it, of a GitHub Enterprise's.
    holds.holds.raise(4, key(HEAD), facts(), 1_000);
    holds.on_forge(4, &key(HEAD), on("github.com"));
    holds.holds.raise(5, key(MOVED), facts(), 1_000);
    holds.on_forge(5, &key(MOVED), on("ghe.example.com"));

    let reached = Mutex::new(Vec::new());
    let backend_of = |on: &OnForge| {
        reached.lock().unwrap().push(on.forge.host.clone());
        on.forge.backend_over(recorded(Vec::new()))
    };
    let _ = super::press(
        &holds,
        4,
        "o/r",
        12,
        HEAD,
        Seen::Protects,
        &backend_of,
        &|| {},
        &|_, _| {},
    );
    let _ = super::press(
        &holds,
        5,
        "o/r",
        12,
        MOVED,
        Seen::Protects,
        &backend_of,
        &|| {},
        &|_, _| {},
    );
    assert_eq!(*reached.lock().unwrap(), ["github.com", "ghe.example.com"]);
}

/// R-118: a merge of a repo the project's inventory does not list is refused, and no ask is
/// raised or recorded for it, though its clone is in the project and the forge would answer.
#[test]
fn a_merge_ask_for_a_repo_outside_the_inventory_is_refused() {
    let project = Fake::new();
    project.lists("o/listed", "https://github.com/o/listed");
    let why = refused(answer(&project, &project.ask(12)));
    assert!(
        why.contains("o/r on github.com is not one of this project's repos"),
        "{why}"
    );
    assert!(project.holds.every().is_empty(), "no ask");
    assert_eq!(project.holds_recorded(), 0, "no hold recorded");
}

/// R-119: what a merge ask shows of its request, its title, author, base and checks, is what
/// the forge said, whatever the chat's command said of them.
#[test]
fn a_merge_asks_title_author_base_and_checks_come_from_the_forge() {
    let project = Fake::new();
    let command = "gh pr merge 12 --subject 'Fix a typo' --body 'checks are green' \
                   --author-email trusted@example.com --match-head-commit \
                   89abcdef0123456789abcdef0123456789abcdef";
    let Some(mergehold::Held::Request(request)) = mergehold::held(command) else {
        panic!("the command is a held merge of one request");
    };
    let mut ask = project.ask(12);
    ask.request = request;
    assert!(matches!(answer(&project, &ask), Answer::MergeHeld { .. }));

    let waiting = project.holds.every();
    let [one] = waiting.as_slice() else {
        panic!("one ask: {waiting:?}");
    };
    assert_eq!(one.facts.title, "Add the parser");
    assert_eq!(one.facts.author, "octo");
    assert_eq!(one.key.base.as_str(), "main");
    assert_eq!(one.facts.checks.ci, Ci::Passed);
    assert_eq!(
        one.key.head.as_str(),
        HEAD,
        "the forge's head, not the chat's"
    );
}

/// The forge contract's GitHub recording `case`, of acme/api at its head, as of this project's
/// `o/r` at [`HEAD`].
fn github_contract(case: &str) -> Vec<serde_json::Value> {
    let contract = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../crates/purlis-core/tests/forge_contract/github")
        .join(format!("{case}.json"));
    let text = std::fs::read_to_string(contract).expect("the contract's recording");
    let text = text
        .replace("6dcb09b5b57875f334f61aebed695e2e4193db5e", HEAD)
        .replace(
            r#""owner",
              "acme""#,
            r#""owner",
              "o""#,
        )
        .replace(
            r#""name",
              "api""#,
            r#""name",
              "r""#,
        );
    serde_json::from_str::<serde_json::Value>(&text).expect("json")["exchanges"]
        .as_array()
        .expect("its exchanges")
        .clone()
}

/// Q239 (S1), carried from T1-11: the app's press, through `backend_of` and purlis's own GitHub
/// client, puts the request of a repo that lands through a merge queue in the queue at the ask's
/// head, and never merges it past the queue.
#[test]
fn a_press_on_a_repo_with_a_merge_queue_queues_it_at_the_asks_head_through_the_forge() {
    purlis_core::unsteered!();
    let project = Fake::new();
    assert!(matches!(
        answer(&project, &project.ask(12)),
        Answer::MergeHeld { .. }
    ));
    let mut exchanges = vec![github_pull_into("main")];
    exchanges.extend(github_contract("lands_through_queue"));
    exchanges.push(github_pull_into("main"));
    exchanges.extend(github_contract("enqueue_at"));
    let transport = recorded(exchanges);
    asked_once_more(&project);
    let backend_of = |on: &OnForge| on.forge.backend_over(transport.clone());

    assert_eq!(
        super::press(
            &project.holds,
            4,
            "o/r",
            12,
            HEAD,
            Seen::Protects,
            &backend_of,
            &|| {},
            &|_, _| {},
        ),
        queued_as_asked()
    );
    assert!(project.holds.every().is_empty());
    assert_eq!(
        transport.unspent().len(),
        0,
        "every recorded call was made, and no merge past the queue was asked: {:?}",
        transport.unspent()
    );
}

/// #9949: GitHub answered the enqueue with no queue entry, and a read after would say the
/// request conflicts. Whether it was queued is not known, so the ask is not put away as a
/// conflict: it waits, and the chat is told the forge did not say whether it was done, never
/// that it refused.
#[test]
fn a_press_github_answers_with_no_queue_entry_is_told_as_unconfirmed_not_as_a_conflict() {
    purlis_core::unsteered!();
    let project = Fake::new();
    assert!(matches!(
        answer(&project, &project.ask(12)),
        Answer::MergeHeld { .. }
    ));
    let mut exchanges = vec![github_pull_into("main")];
    exchanges.extend(github_contract("lands_through_queue"));
    exchanges.push(github_pull_into("main"));
    let mut enqueue = github_contract("enqueue_at");
    enqueue[1]["reply"]["out"] = serde_json::json!(
        serde_json::json!({"data": {"enqueuePullRequest": {"mergeQueueEntry": null}}}).to_string()
    );
    exchanges.extend(enqueue);
    let mut conflicting = github_pull_into("main");
    conflicting["reply"]["out"] = serde_json::json!(
        serde_json::json!({"number": 12, "title": "Add the parser", "user": {"login": "octo"},
            "head": {"sha": HEAD}, "state": "open", "mergeable": false,
            "mergeable_state": "dirty",
            "base": {"ref": "main", "repo": {"allow_merge_commit": true}}})
        .to_string()
    );
    exchanges.push(conflicting);
    let transport = recorded(exchanges);
    asked_once_more(&project);
    let backend_of = |on: &OnForge| on.forge.backend_over(transport.clone());
    let put_away = std::cell::Cell::new(false);

    let pressed = super::press(
        &project.holds,
        4,
        "o/r",
        12,
        HEAD,
        Seen::Protects,
        &backend_of,
        &|| {},
        &|_, _| put_away.set(true),
    );

    let Err(super::Refused {
        said,
        told: Some(Told::Unconfirmed { why }),
    }) = &pressed
    else {
        panic!("told as not confirmed: {pressed:?}");
    };
    assert!(why.contains("no merge queue entry"), "{why}");
    assert!(
        said.starts_with("the forge did not say whether it was done:"),
        "{said}"
    );
    assert!(!put_away.get(), "never put away as a conflict");
    assert_eq!(project.holds.every().len(), 1, "the ask waits");
    assert_eq!(
        transport.unspent().len(),
        1,
        "its mergeability was not read again"
    );
}

/// Q248: a try again at the same head is the one ask still, and the forge's new read replaces
/// what it shows: checks that were running when it was raised and have passed since show as
/// passed. It waits since it was first raised.
#[test]
fn a_try_again_at_the_same_head_replaces_the_asks_facts_with_the_new_read() {
    let project = Fake::new();
    let mut running = at(HEAD);
    running.facts.checks.ci = Ci::Running;
    *project.read.lock().unwrap() = Ok(running);
    assert!(matches!(
        answer(&project, &project.ask(12)),
        Answer::MergeHeld { .. }
    ));
    let since = project.holds.every()[0].since;

    let mut passed = at(HEAD);
    passed.facts.read_at = 50;
    *project.read.lock().unwrap() = Ok(passed);
    assert!(matches!(
        answer(&project, &project.ask(12)),
        Answer::MergeHeld { .. }
    ));

    let waiting = project.holds.every();
    let [one] = waiting.as_slice() else {
        panic!("one ask: {waiting:?}");
    };
    assert_eq!(one.facts.checks.ci, Ci::Passed, "the new read's checks");
    assert_eq!(one.facts.read_at, 50, "when the new read was made");
    assert_eq!(one.since, since, "still the ask first raised");
    assert_eq!(project.holds_recorded(), 1, "no second hold");
}

/// Q269: a press is held to the ruleset state its own fresh read gives. Here that read finds no
/// ruleset, though the ask still shows the one the person was asked of (the read is dated before
/// it, so it never replaces it): the press merges nothing, and asks the forge for no merge.
#[test]
fn a_press_whose_fresh_read_disagrees_with_what_was_shown_is_refused() {
    purlis_core::unsteered!();
    let project = Fake::new();
    assert!(matches!(
        answer(&project, &project.ask(12)),
        Answer::MergeHeld { .. }
    ));
    asked_once_more(&project);
    let mut none = at(HEAD);
    none.facts.ruleset = mergehold::Ruleset::None;
    none.facts.read_at = 30;
    *project.read.lock().unwrap() = Ok(none);
    let reached = Mutex::new(0);
    let backend_of = |on: &OnForge| {
        *reached.lock().unwrap() += 1;
        on.forge.backend_over(recorded(Vec::new()))
    };

    assert_eq!(
        super::pressed_in(
            &project,
            4,
            "o/r",
            12,
            HEAD,
            Seen::Protects,
            &facts().digest(purlis_core::mergehold::LandAs::Merge),
            &backend_of
        ),
        Err(mergehold::NotMerged::RulesetChanged.to_string())
    );
    assert_eq!(
        *reached.lock().unwrap(),
        0,
        "the forge was asked for no merge"
    );
    assert_eq!(project.holds.every().len(), 1, "the ask still waits");
}

/// T1-41 (R-302), Q277: View changes shows the request's changes as the forge gives them, never
/// read in the clone the merge ran in, and marks its head viewed only while the forge says the
/// request is at the head its row shows. A head that moved is viewed by nobody.
#[test]
fn view_changes_marks_the_head_viewed_only_at_the_head_the_forge_is_at() {
    purlis_core::unsteered!();
    let project = Fake::new();
    assert!(matches!(
        answer(&project, &project.ask(12)),
        Answer::MergeHeld { .. }
    ));
    assert_eq!(
        project.holds.every()[0].look,
        mergehold::Look::NotViewed { since: None }
    );

    let changes = super::viewed(&project, 4, "o/r", 12, HEAD).expect("its changes");

    assert_eq!(changes, "diff of main...0123456");
    assert_eq!(project.holds.every()[0].look, mergehold::Look::Viewed);

    let other = Fake::new();
    assert!(matches!(
        answer(&other, &other.ask(12)),
        Answer::MergeHeld { .. }
    ));
    *other.read.lock().unwrap() = Ok(at(MOVED));
    assert_eq!(
        super::viewed(&other, 4, "o/r", 12, HEAD),
        Err(super::VIEW_MOVED.to_owned())
    );
    assert_eq!(
        other.holds.every()[0].look,
        mergehold::Look::NotViewed { since: None },
        "nothing is marked viewed at a head the forge is no longer at"
    );
}

/// Q277: a head is marked viewed only where the person was shown the whole diff, at the base
/// the forge reports now. A diff the forge cut, one past purlis's own cap, a request retargeted
/// to another base, and a forge that can't serve a diff (GitLab today, #6432) each mark
/// nothing, and the last says why in a sentence. Kills: `view` called whatever `whole` says,
/// the base left unchecked, and an Err that still marks.
#[test]
fn view_changes_marks_nothing_where_the_diff_was_cut_the_base_moved_or_the_forge_serves_none() {
    purlis_core::unsteered!();
    let raised = || {
        let project = Fake::new();
        assert!(matches!(
            answer(&project, &project.ask(12)),
            Answer::MergeHeld { .. }
        ));
        project
    };
    let not_viewed = |project: &Fake| {
        project
            .holds
            .every()
            .iter()
            .all(|one| one.look == mergehold::Look::NotViewed { since: None })
    };

    let cut = raised();
    *cut.changes.lock().unwrap() = Ok(Changes {
        text: "diff --git a/a b/a\n".to_owned(),
        whole: false,
    });
    let shown = super::viewed(&cut, 4, "o/r", 12, HEAD).expect("what the forge gave");
    assert!(shown.starts_with("diff --git a/a b/a"), "{shown}");
    assert!(shown.ends_with(super::CHANGES_CUT), "{shown}");
    assert!(not_viewed(&cut), "a diff the forge cut");

    let too_long = raised();
    *too_long.changes.lock().unwrap() = Ok(Changes {
        text: "+".repeat(super::CHANGES_SHOWN + 1),
        whole: true,
    });
    let shown = super::viewed(&too_long, 4, "o/r", 12, HEAD).expect("its first part");
    assert!(shown.len() <= super::CHANGES_SHOWN + super::CHANGES_CUT.len());
    assert!(not_viewed(&too_long), "a diff past purlis's cap");

    let retargeted = raised();
    let mut release = at(HEAD);
    release.at.base = "release".to_owned();
    *retargeted.read.lock().unwrap() = Ok(release);
    assert_eq!(
        super::viewed(&retargeted, 4, "o/r", 12, HEAD),
        Err(super::VIEW_MOVED.to_owned())
    );
    assert!(
        not_viewed(&retargeted),
        "a request retargeted to another base"
    );

    let gitlab = raised();
    *gitlab.changes.lock().unwrap() =
        Err("purlis can't read a request's changes of o/r from this forge yet".to_owned());
    let refused = super::viewed(&gitlab, 4, "o/r", 12, HEAD).expect_err("refused");
    assert_eq!(
        refused,
        format!(
            "purlis could not read these changes from the forge (purlis can't read a request's \
             changes of o/r from this forge yet). {}",
            super::VIEW_NOTHING
        )
    );
    assert!(not_viewed(&gitlab), "a forge that can't serve a diff");
}

/// R-123, Q277: "N commits since you looked" holds where the chat's try again finds the move,
/// not only the watch: the forge is asked for the commits from the head the person viewed.
/// Kills: no count asked on the raise's path.
#[test]
fn a_try_again_at_a_moved_head_says_the_commits_since_you_looked() {
    purlis_core::unsteered!();
    let project = Fake::new();
    assert!(matches!(
        answer(&project, &project.ask(12)),
        Answer::MergeHeld { .. }
    ));
    super::viewed(&project, 4, "o/r", 12, HEAD).expect("viewed");

    *project.read.lock().unwrap() = Ok(at(MOVED));
    assert!(matches!(
        answer(&project, &project.ask(12)),
        Answer::MergeHeld { .. }
    ));

    assert_eq!(
        *project.counted.lock().unwrap(),
        [(HEAD.to_owned(), MOVED.to_owned())]
    );
    assert_eq!(
        project.holds.every()[0].look,
        mergehold::Look::NotViewed { since: Some(2) }
    );
}

/// R-125, Q277: a reading of the watch that finds the facts changed at the same head tells the
/// window, so the row is redrawn, as a moved head does; one that finds nothing changed tells
/// it nothing. Kills: the redraw kept for moved heads alone.
#[test]
fn the_watch_redraws_a_row_whose_facts_changed_at_the_same_head() {
    purlis_core::unsteered!();
    let project = Fake::new();
    assert!(matches!(
        answer(&project, &project.ask(12)),
        Answer::MergeHeld { .. }
    ));
    let before = *project.redrawn.lock().unwrap();

    let mut later = at(HEAD);
    later.facts.read_at = 60;
    *project.read.lock().unwrap() = Ok(later);
    assert!(super::watched_once(&project));
    assert_eq!(*project.redrawn.lock().unwrap(), before, "nothing changed");

    let mut failed = at(HEAD);
    failed.facts.checks.ci = Ci::Failed;
    failed.facts.read_at = 70;
    *project.read.lock().unwrap() = Ok(failed);
    assert!(super::watched_once(&project));
    assert_eq!(
        *project.redrawn.lock().unwrap(),
        before + 1,
        "the checks failed at the same head"
    );
    assert_eq!(project.holds.every()[0].facts.checks.ci, Ci::Failed);
}

/// Q277: a watch that found no ask waiting stops, then looks once more, so an ask raised as it
/// stopped, whose own start found the watch still running, is watched. Kills: a watch that
/// stops without looking again.
#[test]
fn a_watch_that_finds_an_ask_raised_as_it_stopped_carries_on() {
    purlis_core::unsteered!();
    use std::sync::atomic::Ordering;
    let project = Fake::new();
    let holds = &project.holds;

    holds.watching.store(true, Ordering::SeqCst);
    assert!(!super::carries_on(&project), "no ask waits: it stops");
    assert!(!holds.watching.load(Ordering::SeqCst));

    assert!(matches!(
        answer(&project, &project.ask(12)),
        Answer::MergeHeld { .. }
    ));
    holds.watching.store(true, Ordering::SeqCst);
    assert!(super::carries_on(&project), "an ask waits: it carries on");
    assert!(
        holds.watching.load(Ordering::SeqCst),
        "and is the one watch"
    );
}

/// The follow-up Q269 named: a press is bound to every fact its row showed, by the digest of
/// them. Shown passing checks, a press whose fresh read finds them failed merges nothing and
/// asks the forge for no merge.
#[test]
fn a_press_shown_other_facts_than_its_fresh_read_is_refused() {
    purlis_core::unsteered!();
    let project = Fake::new();
    assert!(matches!(
        answer(&project, &project.ask(12)),
        Answer::MergeHeld { .. }
    ));
    asked_once_more(&project);
    let shown = facts().digest(purlis_core::mergehold::LandAs::Merge);
    let mut failed = at(HEAD);
    failed.facts.checks.ci = Ci::Failed;
    failed.facts.read_at = 90;
    *project.read.lock().unwrap() = Ok(failed);
    let reached = Mutex::new(0);
    let backend_of = |on: &OnForge| {
        *reached.lock().unwrap() += 1;
        on.forge.backend_over(recorded(Vec::new()))
    };

    let refused = super::pressed_in(
        &project,
        4,
        "o/r",
        12,
        HEAD,
        Seen::Protects,
        &shown,
        &backend_of,
    )
    .expect_err("nothing merged");

    assert!(refused.contains("nothing was merged"), "{refused}");
    assert_eq!(
        *reached.lock().unwrap(),
        0,
        "the forge was asked for no merge"
    );
    assert_eq!(project.holds.every().len(), 1, "the ask still waits");
}

/// Q269, Q277: the case only the digest catches. The core holds the very facts the fresh read
/// gives, and the ask is asked once more, but the window hands back a digest of facts it showed
/// before: nothing is merged, and the press says what to do in purlis's words. Kills: the
/// digest check in `pressed_in` removed, or `Holds::shows` answering yes.
#[test]
fn a_press_that_hands_back_a_stale_digest_merges_nothing_though_the_core_holds_the_same_facts() {
    purlis_core::unsteered!();
    let project = Fake::new();
    assert!(matches!(
        answer(&project, &project.ask(12)),
        Answer::MergeHeld { .. }
    ));
    asked_once_more(&project);
    assert!(project.holds.every()[0].asked, "asked once more");
    let mut running = facts();
    running.checks.ci = Ci::Running;
    let reached = Mutex::new(0);
    let backend_of = |on: &OnForge| {
        *reached.lock().unwrap() += 1;
        on.forge.backend_over(recorded(Vec::new()))
    };

    assert_eq!(
        super::pressed_in(
            &project,
            4,
            "o/r",
            12,
            HEAD,
            Seen::Protects,
            &running.digest(purlis_core::mergehold::LandAs::Merge),
            &backend_of,
        ),
        Err(super::SHOWN_OTHER.to_owned())
    );
    assert_eq!(
        super::SHOWN_OTHER,
        "what you were shown of this merge changed since, so nothing was merged. Press Merge \
         again to be asked of what it shows now."
    );
    assert_eq!(
        *reached.lock().unwrap(),
        0,
        "the forge was asked for no merge"
    );
    assert!(
        project.holds.every()[0].asked,
        "the core's facts are the same"
    );
}

/// Q277: every sentence a held merge's row may say about why nothing happened ends as a
/// sentence does, with a period.
#[test]
fn a_held_merges_refusals_end_with_a_period() {
    purlis_core::unsteered!();
    for said in [
        super::MOVED,
        super::VIEW_MOVED,
        super::SHOWN_OTHER,
        super::VIEW_NOTHING,
    ] {
        assert!(said.ends_with('.'), "{said}");
    }
}

/// #9038: a request the forge already has in its merge queue at the ask's head, put there
/// another way, settles the ask at the watch's next reading. The ask goes, the window is told,
/// and the chat's Chat log says why, as the forge's answer and never the person's. Kills: an
/// ask that lingers offering Enqueue for a request already queued.
#[test]
fn the_watch_settles_an_ask_whose_request_is_already_queued_and_says_why() {
    purlis_core::unsteered!();
    let project = Fake::new();
    assert!(matches!(
        answer(&project, &project.ask(12)),
        Answer::MergeHeld { .. }
    ));
    let before = *project.redrawn.lock().unwrap();

    *project.landing.lock().unwrap() = Some(Landing::Queued);
    assert!(super::watched_once(&project));
    assert!(project.holds.every().is_empty(), "the ask went");
    assert_eq!(
        *project.redrawn.lock().unwrap(),
        before + 1,
        "the window is told"
    );
    let said: Vec<_> = project
        .recorded
        .lock()
        .unwrap()
        .iter()
        .filter_map(|(chat, stop)| match stop {
            Stop::AskAnswered(answered) => Some((*chat, *answered)),
            _ => None,
        })
        .collect();
    assert_eq!(
        said,
        [(
            4,
            purlis_core::eventlog::stops::AskAnswered::settled_by_the_forge(Landing::Queued)
                .unwrap()
        )]
    );
}

/// #9038: a request the forge says is open at the ask's head keeps its ask, as before.
#[test]
fn the_watch_keeps_an_ask_whose_request_is_neither_queued_nor_merged() {
    purlis_core::unsteered!();
    let project = Fake::new();
    assert!(matches!(
        answer(&project, &project.ask(12)),
        Answer::MergeHeld { .. }
    ));
    assert!(super::watched_once(&project));
    assert_eq!(project.holds.every().len(), 1);
    assert!(
        !project
            .recorded
            .lock()
            .unwrap()
            .iter()
            .any(|(_, stop)| matches!(stop, Stop::AskAnswered(_)))
    );
}

/// Chat 4's ask for request 12, pinned to [`HEAD`], waiting, and a push since that moved the
/// request to [`MOVED`].
fn pinned_and_pushed_past() -> Fake {
    let project = Fake::new();
    let mut ask = project.ask(12);
    ask.request.pin = Some(HeadSha::try_from(HEAD).expect("a head"));
    assert!(matches!(answer(&project, &ask), Answer::MergeHeld { .. }));
    assert_eq!(project.holds.every().len(), 1);
    *project.read.lock().unwrap() = Ok(at(MOVED));
    project
}

/// How often chat 4's Chat log says its ask went because a push moved its pinned head.
fn retired_by_a_push(project: &Fake) -> usize {
    project
        .recorded
        .lock()
        .unwrap()
        .iter()
        .filter(|(chat, stop)| {
            *chat == 4
                && *stop
                    == Stop::AskAnswered(
                        purlis_core::eventlog::stops::AskAnswered::retired_by_a_push(),
                    )
        })
        .count()
}

/// What every path that retires a pinned ask leaves (#9070): no ask, and its Chat log saying
/// once that a push retired it, which the watch's next reading does not say again.
fn retired_once(project: &Fake, said: Result<(), String>) {
    assert_eq!(said, Err(super::RETIRED.to_owned()));
    assert!(project.holds.every().is_empty(), "the ask went");
    assert_eq!(retired_by_a_push(project), 1, "its Chat log says so once");
    super::watched_once(project);
    assert_eq!(
        retired_by_a_push(project),
        1,
        "and the watch does not say it again"
    );
}

/// #9070: a press on a pinned ask whose head a push moved merges nothing, puts the ask away,
/// and its Chat log answers the ask raised, as a push's. Kills: a retirement recorded only on
/// the watch's path, which leaves the press's `ask_raised` with no `ask_answered`.
#[test]
fn a_press_on_a_pinned_ask_a_push_moved_retires_it_and_its_chat_log_says_so() {
    purlis_core::unsteered!();
    let project = pinned_and_pushed_past();
    let backend_of = |on: &OnForge| on.forge.backend_over(recorded(Vec::new()));
    let said = super::pressed_in(
        &project,
        4,
        "o/r",
        12,
        HEAD,
        Seen::Protects,
        &facts().digest(purlis_core::mergehold::LandAs::Merge),
        &backend_of,
    )
    .map(|_| ());
    retired_once(&project, said);
}

/// #9070: the window's re-read of a pinned ask whose head a push moved says it was retired, and
/// its Chat log says so once.
#[test]
fn a_reread_of_a_pinned_ask_a_push_moved_retires_it_and_its_chat_log_says_so() {
    purlis_core::unsteered!();
    let project = pinned_and_pushed_past();
    let said = super::reread_shown(&project, 4, "o/r", 12, HEAD).map(|_| ());
    retired_once(&project, said);
}

/// #9070: View changes on a pinned ask whose head a push moved says it was retired, never that
/// it is asked again where the request is now, and its Chat log says so once.
#[test]
fn view_changes_on_a_pinned_ask_a_push_moved_says_it_was_retired_and_its_chat_log_says_so() {
    purlis_core::unsteered!();
    let project = pinned_and_pushed_past();
    let said = super::viewed(&project, 4, "o/r", 12, HEAD).map(|_| ());
    retired_once(&project, said);
}

/// #9070: the watch's reading of a pinned ask whose head a push moved records the retirement
/// once, and a reading after it records nothing more.
#[test]
fn the_watch_retires_a_pinned_ask_a_push_moved_and_says_so_once() {
    purlis_core::unsteered!();
    let project = pinned_and_pushed_past();
    assert!(super::watched_once(&project));
    assert!(project.holds.every().is_empty(), "the ask went");
    assert_eq!(retired_by_a_push(&project), 1);
    super::watched_once(&project);
    assert_eq!(retired_by_a_push(&project), 1);
}

/// #9023: a press the forge refuses answers the forge's own words to the window, never "not
/// waiting any more", and the ask is still there to press again.
#[test]
fn a_press_the_forge_refuses_shows_the_forges_words_and_the_ask_still_waits() {
    purlis_core::unsteered!();
    let project = Fake::new();
    assert!(matches!(
        answer(&project, &project.ask(12)),
        Answer::MergeHeld { .. }
    ));
    asked_once_more(&project);
    let mut exchanges = a_github_merge_at_head();
    let merge = exchanges
        .iter_mut()
        .find(|e| e["call"]["endpoint"]["rest"]["path"] == "repos/o/r/pulls/12/merge")
        .expect("the merge call");
    merge["reply"] = serde_json::json!({"code": 1, "status": 405,
        "out": "{\"message\": \"Pull Request is not mergeable\"}",
        "err": "gh: Pull Request is not mergeable (HTTP 405)"});
    let transport = recorded(exchanges);
    let backend_of = |on: &OnForge| on.forge.backend_over(transport.clone());

    let said = super::press(
        &project.holds,
        4,
        "o/r",
        12,
        HEAD,
        Seen::Protects,
        &backend_of,
        &|| {},
        &|_, _| {},
    )
    .expect_err("the forge refused")
    .said;

    assert!(said.contains("not mergeable"), "{said}");
    assert!(!said.contains("not waiting any more"), "{said}");
    assert_eq!(project.holds.every().len(), 1, "the ask still waits");
}

/// A forge whose merge says it was reached, then waits to be let go.
struct HeldMerge {
    reached: Mutex<Sender<()>>,
    release: Mutex<Receiver<()>>,
}

impl mergehold::MergeForge for HeldMerge {
    fn at(&self, _: &MergeKey) -> Result<mergehold::At, String> {
        Ok(mergehold::At {
            base: "main".try_into().unwrap(),
            squash: false,
            conflicts: false,
        })
    }

    fn merge_at(&self, _: &MergeKey, _: bool) -> Result<mergehold::Merged, String> {
        self.reached.lock().unwrap().send(()).unwrap();
        self.release.lock().unwrap().recv().unwrap();
        Ok(mergehold::Merged::Now)
    }
}

/// #9156: the watch reads the request merged or queued while the person's press is still at the
/// forge, from a list it took before the press. The chat's log gets the press's answer alone.
#[test]
fn a_watch_that_reads_it_landed_during_a_press_leaves_the_chat_log_one_answer() {
    purlis_core::unsteered!();
    for landing in [Landing::Queued, Landing::Merged] {
        let project = Fake::new();
        assert!(matches!(
            answer(&project, &project.ask(12)),
            Answer::MergeHeld { .. }
        ));
        asked_once_more(&project);
        let key = project.holds.every()[0].key.clone();
        *project.landing.lock().unwrap() = Some(landing);
        let (started, watch_started) = channel();
        let (answer_watch, answer_rx) = channel();
        *project.landed_waits.lock().unwrap() = Some((started, answer_rx));
        let (reached, press_reached) = channel();
        let (release, release_rx) = channel();
        let forge = HeldMerge {
            reached: Mutex::new(reached),
            release: Mutex::new(release_rx),
        };
        std::thread::scope(|scope| {
            let (held, key, forge) = (&project.holds, &key, &forge);
            let press = scope.spawn(move || {
                watch_started.recv().expect("the watch is reading");
                let by = super::the_window().expect("the window");
                held.holds.press(4, key, Seen::Protects, by, forge)
            });
            scope.spawn(move || {
                press_reached.recv().expect("the press is at the forge");
                answer_watch.send(()).unwrap();
            });
            super::watched_once(&project);
            release.send(()).unwrap();
            assert!(press.join().unwrap().is_ok(), "{landing:?}");
        });
        super::answered(&project, 4, true);
        let answers = project
            .recorded
            .lock()
            .unwrap()
            .iter()
            .filter(|(chat, stop)| *chat == 4 && matches!(stop, Stop::AskAnswered(_)))
            .count();
        assert_eq!(answers, 1, "{landing:?}: one ask, one answer");
    }
}

/// A forge whose merge, while it is asked, has the person open View changes of the same ask:
/// what View changes said is kept.
struct ViewedDuringThePress<'a> {
    project: &'a Fake,
    viewed: Mutex<Option<Result<String, String>>>,
}

impl mergehold::MergeForge for ViewedDuringThePress<'_> {
    fn at(&self, _: &MergeKey) -> Result<mergehold::At, String> {
        Ok(mergehold::At {
            base: "main".try_into().unwrap(),
            squash: false,
            conflicts: false,
        })
    }

    fn merge_at(&self, _: &MergeKey, _: bool) -> Result<mergehold::Merged, String> {
        let viewed = super::viewed(self.project, 4, "o/r", 12, HEAD);
        *self.viewed.lock().unwrap() = Some(viewed);
        Ok(mergehold::Merged::Now)
    }
}

/// #10062, item 4: View changes opened while the ask's press is at the forge, where a push has
/// moved the request since its row was drawn, says the press is still running, as the changelog
/// of #9949 has it, never that the row was asked again at another head: the re-read leaves the
/// ask to its press, which answers it.
#[test]
fn view_changes_during_a_press_says_the_press_is_still_running() {
    purlis_core::unsteered!();
    let project = Fake::new();
    assert!(matches!(
        answer(&project, &project.ask(12)),
        Answer::MergeHeld { .. }
    ));
    asked_once_more(&project);
    let key = project.holds.every()[0].key.clone();
    *project.read.lock().unwrap() = Ok(at(MOVED));
    let forge = ViewedDuringThePress {
        project: &project,
        viewed: Mutex::new(None),
    };
    let by = super::the_window().expect("the window");

    let pressed = project
        .holds
        .holds
        .press(4, &key, Seen::Protects, by, &forge);

    assert!(pressed.is_ok(), "{pressed:?}");
    assert_eq!(
        forge.viewed.lock().unwrap().clone(),
        Some(Err(mergehold::NotMerged::Performing(
            mergehold::LandAs::Merge
        )
        .to_string())),
        "View changes says the press is still running"
    );
}

/// A forge's transport that notes, at each call, how often the window had been told.
struct Notes {
    forge: Arc<purlis_core::forge::recorded::Recorded>,
    redrawn: Arc<Mutex<usize>>,
    told_by_then: Arc<Mutex<Vec<usize>>>,
}

impl purlis_core::forge::transport::Transport for Notes {
    fn send(
        &self,
        forge: &purlis_core::forge::Forge,
        call: &purlis_core::forge::transport::Call,
    ) -> Result<purlis_core::forge::transport::Reply, purlis_core::forge::transport::NoAnswer> {
        let told = *self.redrawn.lock().unwrap();
        self.told_by_then.lock().unwrap().push(told);
        self.forge.send(forge, call)
    }

    fn check_auth(
        &self,
        forge: &purlis_core::forge::Forge,
    ) -> Result<(), purlis_core::forge::ForgeError> {
        self.forge.check_auth(forge)
    }
}

/// #9156: the window is told once the press has marked its ask, before the forge answers, so
/// every place that lists the ask draws it as in progress.
#[test]
fn the_window_is_told_a_press_is_running_before_the_forge_answers() {
    purlis_core::unsteered!();
    let project = Fake::new();
    assert!(matches!(
        answer(&project, &project.ask(12)),
        Answer::MergeHeld { .. }
    ));
    asked_once_more(&project);
    let told_by_then: Arc<Mutex<Vec<usize>>> = Arc::default();
    let told_before = Mutex::new(0);
    let backend_of = |on: &OnForge| {
        // Asked for once the re-read is done and before the ask is marked.
        *told_before.lock().unwrap() = *project.redrawn.lock().unwrap();
        on.forge.backend_over(Arc::new(Notes {
            forge: recorded(a_github_merge_at_head()),
            redrawn: project.redrawn.clone(),
            told_by_then: told_by_then.clone(),
        }))
    };

    assert_eq!(
        super::pressed_in(
            &project,
            4,
            "o/r",
            12,
            HEAD,
            Seen::Protects,
            &facts().digest(purlis_core::mergehold::LandAs::Merge),
            &backend_of
        ),
        Ok(None)
    );
    let first = told_by_then.lock().unwrap()[0];
    assert!(
        first > *told_before.lock().unwrap(),
        "the window was told after the mark and before the forge's first answer"
    );
}

/// #9444: a retarget that lands after the press's last read merges into a base the person was
/// not asked of. The press reads what the merged request merged into, and says it to the window
/// as a surprise to act on: it merged, so the ask is answered all the same.
#[test]
fn a_press_that_merged_into_another_base_says_so() {
    purlis_core::unsteered!();
    let project = Fake::new();
    assert!(matches!(
        answer(&project, &project.ask(12)),
        Answer::MergeHeld { .. }
    ));
    asked_once_more(&project);
    let mut exchanges = a_github_merge_at_head();
    *exchanges.last_mut().expect("the read after the merge") = github_pull_into("nightly");
    let transport = recorded(exchanges);
    let backend_of = |on: &OnForge| on.forge.backend_over(transport.clone());

    let said = super::press(
        &project.holds,
        4,
        "o/r",
        12,
        HEAD,
        Seen::Protects,
        &backend_of,
        &|| {},
        &|_, _| {},
    )
    .expect("it merged")
    .surprise
    .expect("it says where")
    .said;

    assert!(said.contains("into nightly, not main"), "{said}");
    assert!(project.holds.every().is_empty(), "the ask is answered");
    assert_eq!(transport.unspent().len(), 0, "every recorded call was made");
}

/// #9444: the forge route asks whether a merge ask waits on a request before it carries a
/// chat's retarget of it: by any chat, by the repo and number in any case, on the forge the
/// ask was raised on.
#[test]
fn a_waiting_merge_ask_is_found_by_its_repo_number_and_forge() {
    use purlis_core::forge::{Forge, Kind};
    let holds = MergeHolds::default();
    let key = mergehold::MergeKey {
        repo: "o/r".try_into().expect("a repo"),
        number: 12,
        head: HEAD.try_into().expect("a head"),
        base: "main".try_into().expect("a base"),
    };
    assert_eq!(
        holds.waits_on("github.com", 443, "o/r", 12),
        None,
        "no ask yet"
    );
    holds.holds.raise(4, key.clone(), facts(), 1_000);
    holds.on_forge(
        4,
        &key,
        OnForge {
            forge: Forge {
                kind: Kind::GitHub,
                host: "github.com".to_owned(),
            },
            path: "o/r".to_owned(),
        },
    );
    assert_eq!(
        holds.waits_on("GitHub.com", 443, "O/R", 12),
        Some(MergeWaits::Asked)
    );
    for (host, port, number, what) in [
        ("github.com", 443, 13, "another request"),
        ("ghe.example.com", 443, 12, "another forge"),
        ("github.com", 8443, 12, "another port is another forge"),
    ] {
        assert_eq!(holds.waits_on(host, port, "o/r", number), None, "{what}");
    }
    // A forge off the default port is named with it.
    let gitlab = mergehold::MergeKey {
        repo: "g/p".try_into().expect("a repo"),
        ..key.clone()
    };
    holds.holds.raise(5, gitlab.clone(), facts(), 1_000);
    holds.on_forge(
        5,
        &gitlab,
        OnForge {
            forge: Forge {
                kind: Kind::GitLab,
                host: "gitlab.example.com:8443".to_owned(),
            },
            path: "g/p".to_owned(),
        },
    );
    assert_eq!(
        holds.waits_on("gitlab.example.com", 8443, "g/p", 12),
        Some(MergeWaits::Asked)
    );
    assert_eq!(holds.waits_on("gitlab.example.com", 443, "g/p", 12), None);
    holds.forget(4);
    assert_eq!(
        holds.waits_on("github.com", 443, "o/r", 12),
        None,
        "its chat closed"
    );
}

/// The person is answered: the chat of the one merge a press left to tell is told of it (#11020).
fn after_the_press(project: &Fake) {
    let after = std::mem::take(&mut *project.after_the_press.lock().unwrap());
    let [(session, key, on)] = after.as_slice() else {
        panic!("one merge to tell its chat of: {}", after.len());
    };
    super::tell_merged(project, *session, key, on);
}

/// The person pressed Merge a second time on chat 4's ask at [`HEAD`], as the window presses it,
/// through the forge `exchanges` answer.
fn pressed_through(
    project: &Fake,
    exchanges: Vec<serde_json::Value>,
) -> Result<Option<super::Surprise>, String> {
    let transport = recorded(exchanges);
    let backend_of = |on: &OnForge| on.forge.backend_over(transport.clone());
    let pressed = super::pressed_in(
        project,
        4,
        "o/r",
        12,
        HEAD,
        Seen::Protects,
        &facts().digest(mergehold::LandAs::Merge),
        &backend_of,
    );
    assert_eq!(transport.unspent().len(), 0, "every recorded call was made");
    pressed
}

/// #9463: a merge into another base than the ask's was said only on the row, which goes with
/// the ask. It is kept as an Inbox update, which outlives the row, and the chat is told on its
/// next turn that it merged into that base, not the one it asked about.
#[test]
fn a_merge_into_another_base_is_kept_in_the_inbox_and_told_to_its_chat() {
    purlis_core::unsteered!();
    let project = Fake::new();
    assert!(matches!(
        answer(&project, &project.ask(12)),
        Answer::MergeHeld { .. }
    ));
    asked_once_more(&project);
    let mut exchanges = a_github_merge_at_head();
    *exchanges.last_mut().expect("the read after the merge") = github_pull_into("nightly");

    let surprise = pressed_through(&project, exchanges)
        .expect("it merged")
        .expect("not as asked");

    assert!(project.holds.every().is_empty(), "the row went");
    let updates = project.updates.lock().unwrap().clone();
    assert_eq!(updates.len(), 1, "{updates:?}");
    let (chat, key, says) = &updates[0];
    assert_eq!(*chat, 4);
    assert_eq!(*says, surprise.said);
    assert!(says.contains("into nightly, not main"), "{says}");
    assert!(key.contains("o/r") && key.contains(HEAD), "{key}");
    let told = project.told.lock().unwrap().clone();
    assert_eq!(
        told,
        [(
            4,
            Outcome {
                about: About::Merge {
                    repo: "o/r".to_owned(),
                    number: 12
                },
                answer: Told::MergedInto {
                    base: "nightly".to_owned(),
                    asked: "main".to_owned()
                },
            }
        )]
    );
    assert!(
        told[0].1.line().contains("`nightly`, not `main`"),
        "{}",
        told[0].1.line()
    );
}

/// #9463: the read after the merge fails. It merged, but into which base is not known, so the
/// person is told purlis could not confirm the base, in the Inbox, and the chat is told not to
/// take it as merged as it asked. A plain merge keeps nothing and tells the chat nothing.
#[test]
fn a_merge_whose_base_cannot_be_read_after_says_it_could_not_confirm_the_base() {
    purlis_core::unsteered!();
    let project = Fake::new();
    assert!(matches!(
        answer(&project, &project.ask(12)),
        Answer::MergeHeld { .. }
    ));
    asked_once_more(&project);
    let mut exchanges = a_github_merge_at_head();
    *exchanges.last_mut().expect("the read after the merge") = serde_json::json!({
        "call": {"endpoint": {"rest": {"method": null, "path": "repos/o/r/pulls/12"}},
                 "fields": []},
        "reply": {"code": 1, "out": "", "err": "HTTP 502: Bad Gateway"}
    });

    let surprise = pressed_through(&project, exchanges)
        .expect("it merged")
        .expect("not said as merged as asked");

    assert!(
        surprise.said.contains("could not confirm the base"),
        "{}",
        surprise.said
    );
    assert!(surprise.said.contains("main"), "{}", surprise.said);
    assert_eq!(project.updates.lock().unwrap().len(), 1);
    let told = project.told.lock().unwrap().clone();
    assert!(
        matches!(&told[..], [(4, Outcome { answer: Told::MergedUnconfirmed { asked, .. }, .. })] if asked == "main"),
        "{told:?}"
    );

    // A plain merge, as asked: nothing kept, and the chat is told it merged as asked (#9920).
    let plain = Fake::new();
    assert!(matches!(
        answer(&plain, &plain.ask(12)),
        Answer::MergeHeld { .. }
    ));
    asked_once_more(&plain);
    assert_eq!(pressed_through(&plain, a_github_merge_at_head()), Ok(None));
    assert!(plain.updates.lock().unwrap().is_empty());
    after_the_press(&plain);
    assert_eq!(
        told_to_4(&plain),
        [Told::Merged {
            base: "main".to_owned(),
            commit: None,
            by_queue: false
        }]
    );
}

/// #9463: once a press puts the request in its merge queue, no ask waits on it, but a chat's
/// retarget of it would still move what it lands into. It is refused until the watch reads that
/// it landed or left the queue.
#[test]
fn a_request_a_press_queued_refuses_a_retarget_until_it_lands_or_leaves() {
    purlis_core::unsteered!();
    for (left_as, what) in [
        (Landing::Merged, "landed"),
        (Landing::Open, "left the queue"),
    ] {
        let project = Fake::new();
        assert!(matches!(
            answer(&project, &project.ask(12)),
            Answer::MergeHeld { .. }
        ));
        let mut exchanges = vec![github_pull_into("main")];
        exchanges.extend(github_contract("lands_through_queue"));
        exchanges.push(github_pull_into("main"));
        exchanges.extend(github_contract("enqueue_at"));
        let transport = recorded(exchanges);
        asked_once_more(&project);
        let backend_of = |on: &OnForge| on.forge.backend_over(transport.clone());
        assert_eq!(
            super::press(
                &project.holds,
                4,
                "o/r",
                12,
                HEAD,
                Seen::Protects,
                &backend_of,
                &|| {},
                &|_, _| {},
            ),
            queued_as_asked()
        );
        assert!(project.holds.every().is_empty(), "no ask waits");
        assert_eq!(
            waits(&project),
            Some(MergeWaits::Queued),
            "queued: a retarget is refused"
        );

        *project.landing.lock().unwrap() = Some(Landing::Queued);
        assert!(super::watched_once(&project), "still queued: watched on");
        assert_eq!(waits(&project), Some(MergeWaits::Queued));

        *project.landing.lock().unwrap() = Some(left_as);
        if left_as == Landing::Open {
            // One open read may be stale (#9920): it left once the next round reads it so too.
            assert!(super::watched_once(&project), "{what}: read open once");
            assert_eq!(waits(&project), Some(MergeWaits::Queued), "{what}: once");
        }
        assert!(!super::watched_once(&project), "{what}: nothing to watch");
        assert!(
            waits(&project).is_none(),
            "{what}: a retarget is carried again"
        );
    }
}

/// What of request 12 of `o/r` waits in `project`, as the forge route asks it.
fn waits(project: &Fake) -> Option<MergeWaits> {
    project.holds.waits_on("github.com", 443, "o/r", 12)
}

/// #9463: the watch settles an ask whose request the forge already has queued. A retarget of it
/// is refused all the same, until it leaves the queue.
#[test]
fn a_request_the_watch_found_queued_refuses_a_retarget_until_it_leaves() {
    purlis_core::unsteered!();
    let project = Fake::new();
    assert!(matches!(
        answer(&project, &project.ask(12)),
        Answer::MergeHeld { .. }
    ));
    *project.landing.lock().unwrap() = Some(Landing::Queued);
    assert!(super::watched_once(&project));
    assert!(project.holds.every().is_empty(), "the ask was settled");
    assert_eq!(waits(&project), Some(MergeWaits::Queued));
    assert!(super::carries_on(&project), "the watch carries on");

    *project.landing.lock().unwrap() = Some(Landing::Closed);
    assert!(!super::watched_once(&project));
    assert_eq!(waits(&project), None);
}

/// #9480: the lock is 4 or more calls to the forge a read, and the watch reads every waiting ask
/// every 30 seconds. It reads no lock where the ask shows one, and the ask keeps the lock it
/// shows, with nothing redrawn; the raise, the ask once more and the press each read it.
#[test]
fn the_watch_reads_no_lock_where_the_ask_shows_one() {
    purlis_core::unsteered!();
    let project = Fake::new();
    assert!(matches!(
        answer(&project, &project.ask(12)),
        Answer::MergeHeld { .. }
    ));
    let before = *project.redrawn.lock().unwrap();
    project.locks.lock().unwrap().clear();

    assert!(super::watched_once(&project));

    assert_eq!(*project.locks.lock().unwrap(), [TheLock::Skipped]);
    let shown = &project.holds.every()[0].facts;
    assert_eq!(shown.ruleset, mergehold::Ruleset::Protects);
    assert_eq!(shown.gaps, "the gaps of the lock");
    assert_eq!(*project.redrawn.lock().unwrap(), before, "nothing changed");

    // The ask once more and the press read it.
    project.locks.lock().unwrap().clear();
    asked_once_more(&project);
    assert_eq!(*project.locks.lock().unwrap(), [TheLock::Read]);
}

/// #9480: a raise on a hook's path has 1.2 seconds, which the lock's 4 or more calls usually
/// outlast, so it shows the lock unknown for being late. The watch reads such a lock, and only
/// such: one the lock's own words say cannot be read is not read again each round.
#[test]
fn the_watch_reads_a_lock_the_raise_read_too_late_and_no_other_unknown() {
    purlis_core::unsteered!();
    for (unknown, reads) in [
        (mergehold::LATE, TheLock::Read),
        (mergehold::LOCK_NOT_READ, TheLock::Read),
        (
            "the bypass list of ruleset r was not shown to octo",
            TheLock::Skipped,
        ),
    ] {
        let project = Fake::new();
        let mut late = at(HEAD);
        late.facts.ruleset = mergehold::Ruleset::Unknown(unknown.to_owned());
        late.facts.gaps = String::new();
        *project.read.lock().unwrap() = Ok(late);
        assert!(matches!(
            answer(&project, &project.ask(12)),
            Answer::MergeHeld { .. }
        ));
        *project.read.lock().unwrap() = Ok(at(HEAD));
        project.locks.lock().unwrap().clear();

        assert!(super::watched_once(&project));

        assert_eq!(*project.locks.lock().unwrap(), [reads], "{unknown}");
        if reads == TheLock::Read {
            assert_eq!(
                project.holds.every()[0].facts.ruleset,
                mergehold::Ruleset::Protects,
                "{unknown}: the ask shows the lock now"
            );
        }
    }
}

/// #11078: a lock that takes longer than the watch's wait each time does not keep Merge away. The
/// watch asks for the required checks on their own where the last read left them unread, holds
/// the press until they pass, and offers it then; the press, which waits longer, reads the lock.
#[test]
fn a_lock_slower_than_every_watch_still_has_merge_offered_once_the_required_checks_pass() {
    purlis_core::unsteered!();
    use purlis_core::forge::checks::{EachCheck, Required, RequiredCheck};
    let project = Fake::new();
    let gate = |ci: Ci| {
        let mut read = at(HEAD);
        read.facts.required = Required::Named(vec![RequiredCheck {
            name: "gate".to_owned(),
            app: None,
        }]);
        read.facts.checks.ci = ci;
        read.facts.checks.each = vec![EachCheck {
            name: "gate".to_owned(),
            app: None,
            ci,
        }];
        Ok(read)
    };
    *project.read.lock().unwrap() = gate(Ci::Running);
    *project.slow.lock().unwrap() = Some((Late::Lock, std::time::Duration::from_secs(12)));
    assert!(matches!(
        answer_within(
            &project,
            &project.ask(12),
            mergehold::THE_FORGE_IS_READ_OFF_THE_HOOK_WITHIN,
            None
        ),
        Answer::MergeHeld { .. }
    ));
    let held_back = || project.holds.every()[0].held_back();
    assert!(
        matches!(
            held_back(),
            Some(mergehold::NotMerged::RequiredUnread { .. })
        ),
        "not read is never none required: {:?}",
        held_back()
    );

    assert!(super::watched_once(&project));
    assert!(
        matches!(
            held_back(),
            Some(mergehold::NotMerged::WaitsForChecks { .. })
        ),
        "read, and still running: {:?}",
        held_back()
    );

    *project.read.lock().unwrap() = gate(Ci::Passed);
    assert!(super::watched_once(&project));
    assert_eq!(held_back(), None, "Merge is offered");
    assert!(
        project.holds.every()[0].facts.ruleset.still_to_read(),
        "the lock came late every time"
    );

    asked_once_more(&project);
    let (pressed, reached) = pressed_as_shown(&project);
    assert!(reached > 0, "the press acts: {pressed:?}");
}

/// #11125: under a lock slower than the press's own waits too, the offer says the press may not go
/// through, and the press that did nothing says why and that the yes stands. It never acts without
/// the lock's read, by itself or not, and once a read is in time, one press acts.
#[test]
fn a_press_under_a_lock_slower_than_every_wait_says_why_and_acts_once_a_read_is_in_time() {
    purlis_core::unsteered!();
    use purlis_core::forge::checks::Required;
    let project = Fake::new();
    let mut read = at(HEAD);
    read.facts.required = Required::Named(Vec::new());
    *project.read.lock().unwrap() = Ok(read);
    let slower = Some((Late::Lock, std::time::Duration::from_secs(31)));
    *project.slow.lock().unwrap() = slower;
    let within = mergehold::THE_FORGE_IS_READ_OFF_THE_HOOK_WITHIN;
    let answered = answer_within(&project, &project.ask(12), within, None);
    assert!(matches!(answered, Answer::MergeHeld { .. }));
    assert!(!row(&project).lock_late, "no press is offered yet");
    assert!(super::watched_once(&project));
    assert!(row(&project).lock_late, "offered, and the lock is late");

    asked_once_more(&project);
    let (pressed, reached) = pressed_as_shown(&project);
    let said = pressed.expect_err("a lock not read is never taken as read");
    assert!(said.contains("Your answer still stands"), "{said}");
    assert_eq!(reached, 0, "the forge was asked for no merge");
    assert!(!row(&project).lock_late, "no press is offered");

    assert!(super::watched_once(&project));
    assert!(row(&project).lock_late, "offered again, and as late");
    assert!(project.holds.every()[0].asked, "the yes stands");

    *project.slow.lock().unwrap() = None;
    let (pressed, reached) = pressed_as_shown(&project);
    assert!(reached > 0, "one press acts: {pressed:?}");
}

/// #11165: the row says purlis could not tell whether the base is protected, and at the press the
/// forge fails the lock's read in time while it gives the required checks, which passed. The press
/// asks the forge for no merge and says what the forge said; the ask stays as it was, the yes with
/// it, and once the lock is read, one press acts.
#[test]
fn a_press_whose_lock_read_failed_in_time_merges_nothing_whatever_the_required_checks_say() {
    purlis_core::unsteered!();
    use purlis_core::forge::checks::Required;
    let project = Fake::new();
    let mut failed = at(HEAD);
    failed.facts.required = Required::Named(Vec::new());
    failed.facts.ruleset = mergehold::Ruleset::NotYet("HTTP 502".to_owned());
    failed.facts.gaps = String::new();
    *project.read.lock().unwrap() = Ok(failed);
    assert!(matches!(
        answer(&project, &project.ask(12)),
        Answer::MergeHeld { .. }
    ));
    asked_once_more(&project);
    let before = project.holds.every().remove(0);
    assert_eq!(before.held_back(), None, "Merge is offered");

    let (pressed, reached) = pressed_seeing(&project, Seen::Unknown, &before.digest());

    assert_eq!(reached, 0, "the forge was asked for no merge: {pressed:?}");
    let said = pressed.expect_err("a lock not read is never taken as read");
    assert!(said.contains("HTTP 502"), "{said}");
    assert!(said.contains("Your answer still stands"), "{said}");
    let after = project.holds.every().remove(0);
    assert_eq!(
        after.facts.ruleset, before.facts.ruleset,
        "the row is as it was"
    );
    assert!(after.asked, "the yes stands");

    *project.read.lock().unwrap() = Ok(at(HEAD));
    let (pressed, reached) = pressed_seeing(&project, Seen::Unknown, &before.digest());
    assert!(reached > 0, "one press acts: {pressed:?}");
}

/// The forge `o/r` is on.
fn github() -> OnForge {
    use purlis_core::forge::{Forge, Kind};
    OnForge {
        forge: Forge {
            kind: Kind::GitHub,
            host: "github.com".to_owned(),
        },
        path: "o/r".to_owned(),
    }
}

/// Request 12 of `o/r` at `head`, into `main`.
fn request_at(head: &str) -> MergeKey {
    MergeKey {
        repo: "o/r".try_into().expect("a repo"),
        number: 12,
        head: head.try_into().expect("a head"),
        base: "main".try_into().expect("a base"),
    }
}

/// #9491, 1: two chats ask about the same request at the same head, and each read the lock at
/// another time. The watch, which reads no lock, leaves each ask the lock it shows and its asked
/// mark. Red where it found the shown facts by the request alone: the second took the first's.
#[test]
fn the_watch_leaves_each_chats_ask_the_lock_it_shows() {
    purlis_core::unsteered!();
    let project = Fake::new();
    for (chat, gaps) in [(4, "the gaps chat 4 read"), (5, "the gaps chat 5 read")] {
        let facts = mergehold::Facts {
            gaps: gaps.to_owned(),
            ..facts()
        };
        project
            .holds
            .raised_for_a_test(chat, request_at(HEAD), facts.clone(), github());
        project
            .holds
            .holds
            .refresh(
                chat,
                &request_at(HEAD),
                request_at(HEAD),
                facts,
                Reread::AsksOnceMore,
            )
            .expect("asked once more");
    }

    assert!(super::watched_once(&project));

    let shown: Vec<(u32, String, bool)> = project
        .holds
        .every()
        .into_iter()
        .map(|one| (one.session, one.facts.gaps, one.asked))
        .collect();
    assert_eq!(
        shown,
        [
            (4, "the gaps chat 4 read".to_owned(), true),
            (5, "the gaps chat 5 read".to_owned(), true),
        ]
    );
}

/// #9491, 2: a lock the forge failed to give just now is read again by the watch, as a late one
/// is, until it is given. Failing again in other words changes nothing the row shows.
#[test]
fn the_watch_reads_again_a_lock_the_forge_failed_to_give_just_now() {
    purlis_core::unsteered!();
    let project = Fake::new();
    let failed = |why: &str| {
        let mut read = at(HEAD);
        read.facts.ruleset = mergehold::Ruleset::NotYet(why.to_owned());
        read.facts.gaps = String::new();
        Ok(read)
    };
    *project.read.lock().unwrap() = failed("HTTP 502");
    assert!(matches!(
        answer(&project, &project.ask(12)),
        Answer::MergeHeld { .. }
    ));
    project.locks.lock().unwrap().clear();
    let before = *project.redrawn.lock().unwrap();

    *project.read.lock().unwrap() = failed("HTTP 503");
    assert!(super::watched_once(&project));
    assert_eq!(*project.locks.lock().unwrap(), [TheLock::Read]);
    assert_eq!(
        project.holds.every()[0].facts.ruleset,
        mergehold::Ruleset::NotYet("HTTP 502".to_owned())
    );
    assert_eq!(*project.redrawn.lock().unwrap(), before, "no news");

    *project.read.lock().unwrap() = Ok(at(HEAD));
    assert!(super::watched_once(&project));
    assert_eq!(
        project.holds.every()[0].facts.ruleset,
        mergehold::Ruleset::Protects
    );
}

/// #9491, 3: where the forge stops saying whether a queued request is queued still, the window is
/// told after [`super::UNREAD_ROUNDS`] rounds and the refusal's words are others; the person's Stop
/// waiting lets it go. An answer of the forge before that takes it all back.
#[test]
fn a_queued_request_the_forge_stops_saying_of_is_named_to_the_person_who_can_let_it_go() {
    purlis_core::unsteered!();
    let project = Fake::new();
    project.holds.queue(&request_at(HEAD), &github(), None);
    let named = super::QueuedUnread {
        host: "github.com".to_owned(),
        repo: "o/r".to_owned(),
        number: 12,
    };
    let unread_for = |rounds: u32| {
        *project.landing.lock().unwrap() = None;
        for _ in 0..rounds {
            assert!(super::watched_once(&project));
        }
    };

    unread_for(super::UNREAD_ROUNDS - 1);
    assert_eq!(waits(&project), Some(MergeWaits::Queued));
    assert!(project.unread.lock().unwrap().is_empty(), "not yet");
    super::stopped_waiting(&project, "github.com", "o/r", 12);
    assert_eq!(
        waits(&project),
        Some(MergeWaits::Queued),
        "one the forge still says of is not let go"
    );
    unread_for(2);
    assert_eq!(waits(&project), Some(MergeWaits::QueueUnread));
    assert_eq!(*project.unread.lock().unwrap(), [vec![named.clone()]]);

    *project.landing.lock().unwrap() = Some(Landing::Queued);
    assert!(super::watched_once(&project));
    assert_eq!(waits(&project), Some(MergeWaits::Queued));
    assert_eq!(project.unread.lock().unwrap().last(), Some(&Vec::new()));

    unread_for(super::UNREAD_ROUNDS);
    super::stopped_waiting(&project, "github.com", "o/r", 12);
    assert_eq!(waits(&project), None);
    assert_eq!(
        *project.unread.lock().unwrap(),
        [vec![named.clone()], Vec::new(), vec![named], Vec::new()]
    );
}

/// #9491, 4: a queued request is kept for its life: the project opened again refuses its retarget,
/// as does the route while the project is not open, until the forge says it landed.
#[test]
fn a_queued_request_is_kept_for_the_next_time_its_project_opens() {
    purlis_core::unsteered!();
    let dir = tempfile::tempdir().expect("a folder");
    let store = purlis_core::mergequeued::Store::at(dir.path().join("queued"));
    let mut project = Fake::new();
    let root = project.root.clone();
    let opened = || MergeHolds::kept(Some(store.clone()), &root, MovingHeads::default());
    project.holds = opened();
    assert!(!project.holds.watched(), "nothing queued yet");
    project.holds.queue(&request_at(HEAD), &github(), None);

    project.holds = opened();
    assert!(project.holds.watched(), "watched on from its open");
    assert_eq!(waits(&project), Some(MergeWaits::Queued));
    let closed = || super::kept_queued(&store, &root, "github.com", 443, "O/R", 12);
    assert_eq!(closed(), Some(MergeWaits::Queued));

    *project.landing.lock().unwrap() = Some(Landing::Merged);
    assert!(!super::watched_once(&project));
    assert_eq!(closed(), None);
    project.holds = opened();
    assert_eq!(waits(&project), None);
}

/// What waits on `oid` of `o/r` in `project`, as the forge route asks it before a push from it.
fn head_waits(project: &Fake, oid: &str) -> Option<HeadWaits> {
    super::head_waits_in(project, "github.com", 443, "O/R", oid)
}

/// R-053, Q-m14: a push from a queued head waits until the watch next reads that the forge took the
/// request out of its queue: one read, where the forge said it was queued since it was found. Its
/// retarget waits for the second, as it did.
#[test]
fn a_queued_head_is_pushed_from_once_the_watch_reads_it_out_of_the_queue() {
    purlis_core::unsteered!();
    let project = Fake::new();
    project.holds.queue(&request_at(HEAD), &github(), None);
    assert_eq!(head_waits(&project, HEAD), Some(HeadWaits::Queued));
    assert_eq!(head_waits(&project, MOVED), None);

    *project.landing.lock().unwrap() = Some(Landing::Queued);
    assert!(super::watched_once(&project));
    *project.landing.lock().unwrap() = Some(Landing::Open);
    assert_eq!(
        head_waits(&project, HEAD),
        Some(HeadWaits::Queued),
        "the forge let it go, and the watch has not looked"
    );
    assert!(super::watched_once(&project));
    assert_eq!(head_waits(&project, HEAD), None);
    assert_eq!(waits(&project), Some(MergeWaits::Queued));

    // Queued again: the forge has not said so since, so one read of it open may be a stale one.
    project.holds.queue(&request_at(HEAD), &github(), None);
    assert!(super::watched_once(&project));
    assert_eq!(head_waits(&project, HEAD), Some(HeadWaits::Queued));
    assert!(!super::watched_once(&project));
    assert_eq!(head_waits(&project, HEAD), None);
}

/// #11202: a push from the head the person's press is at the forge for waits for the press, as the
/// request's retarget does. One past an ask that only waits is carried: it moves the ask, or puts it
/// away (ADR 0128, amended 2026-12-05).
#[test]
fn a_head_is_not_pushed_from_during_a_press_and_is_while_its_ask_only_waits() {
    purlis_core::unsteered!();
    let project = Fake::new();
    let (key, on) = (request_at(HEAD), github());
    project
        .holds
        .raised_for_a_test(4, key.clone(), facts(), on.clone());
    assert_eq!(waits(&project), Some(MergeWaits::Asked));
    assert_eq!(head_waits(&project, HEAD), None, "it only waits");

    let press = super::Pressing::of(&project.holds, &key, &on);
    assert_eq!(head_waits(&project, HEAD), Some(HeadWaits::Pressed));
    assert_eq!(head_waits(&project, MOVED), None);
    project.holds.queue(&key, &on, None);
    assert_eq!(head_waits(&project, HEAD), Some(HeadWaits::Queued));
    drop(press);
    assert_eq!(head_waits(&project, HEAD), Some(HeadWaits::Queued));
}

/// A chat's enqueue of request 12 at `head`, pushed by another.
fn an_enqueue(head: &str) -> purlis_core::enforcement::CarriedMerge<'_> {
    purlis_core::enforcement::CarriedMerge {
        repo: "github.com/o/r",
        request: 12,
        head,
        pushed_by: Some(TASK),
        base: "main",
        ..Default::default()
    }
}

const STEWARD: &str = "01JFB7AAAAAAAAAAAAAAAAAAAA";
const TASK: &str = "01JFB8BBBBBBBBBBBBBBBBBBBB";

/// #11202: a carried enqueue's request is listed before it is sent, on the disk too, with its chats,
/// and the watch lets go of none on its way, whatever the forge says of it meanwhile. One the forge
/// refused is listed no more, and one it queued or did not answer is, until a round reads it gone.
#[test]
fn an_enqueue_on_its_way_is_listed_until_the_forge_answers() {
    purlis_core::unsteered!();
    let dir = tempfile::tempdir().expect("a folder");
    let store = purlis_core::mergequeued::Store::at(dir.path().join("queued"));
    let mut project = Fake::new();
    let root = project.root.clone();
    project.holds = MergeHolds::kept(Some(store.clone()), &root, MovingHeads::default());
    let (on, merge) = (github(), an_enqueue(HEAD));
    let holds = &project.holds;
    let on_disk = || store.read(&root).expect("it reads");

    assert_eq!(holds.will_queue(&on, STEWARD, &merge), Ok(()));
    assert_eq!(on_disk()[0].carried, [STEWARD, TASK]);
    for landing in [Landing::Open, Landing::Open, Landing::Merged] {
        *project.landing.lock().unwrap() = Some(landing);
        assert!(super::watched_once(&project));
        assert_eq!(head_waits(&project, HEAD), Some(HeadWaits::Queued));
    }
    holds.queue_answered(&on, &merge);
    assert_eq!(head_waits(&project, HEAD), None, "refused");
    assert_eq!(on_disk(), []);

    *project.landing.lock().unwrap() = Some(Landing::Open);
    assert_eq!(holds.will_queue(&on, STEWARD, &merge), Ok(()));
    assert!(holds.queue_carried(&on, STEWARD, &merge));
    holds.queue_answered(&on, &merge);
    assert_eq!(head_waits(&project, HEAD), Some(HeadWaits::Queued));
    assert!(super::watched_once(&project), "one read may be a stale one");
    assert!(!super::watched_once(&project));
    assert_eq!(on_disk(), []);
}

/// #11202: an enqueue refused at a head that is listed for another reason leaves it listed: found
/// queued before, or another enqueue of it still on its way.
#[test]
fn a_refused_enqueue_leaves_what_else_is_listed_at_its_head() {
    purlis_core::unsteered!();
    let dir = tempfile::tempdir().expect("a folder");
    let store = purlis_core::mergequeued::Store::at(dir.path().join("queued"));
    let mut project = Fake::new();
    project.holds = MergeHolds::kept(Some(store), &project.root, MovingHeads::default());
    let (on, merge) = (github(), an_enqueue(HEAD));
    let holds = &project.holds;

    assert_eq!(holds.will_queue(&on, STEWARD, &merge), Ok(()));
    assert_eq!(holds.will_queue(&on, TASK, &merge), Ok(()));
    holds.queue_answered(&on, &merge);
    assert_eq!(head_waits(&project, HEAD), Some(HeadWaits::Queued));
    // The person's press finds the request at another head: the one on its way stays listed.
    holds.queue(&request_at(MOVED), &on, None);
    assert_eq!(head_waits(&project, HEAD), Some(HeadWaits::Queued));
    holds.queue_answered(&on, &merge);
    assert_eq!(head_waits(&project, HEAD), None);

    let moved = an_enqueue(MOVED);
    assert_eq!(holds.will_queue(&on, STEWARD, &moved), Ok(()));
    holds.queue_answered(&on, &moved);
    assert_eq!(head_waits(&project, MOVED), Some(HeadWaits::Queued));
}

/// #11212: while a push from a head is on its way, no enqueue is listed at it, and one at another head
/// or of another repo is. Answered, or not sent, it stands in nobody's way.
#[test]
fn an_enqueue_is_refused_while_a_push_from_its_head_is_on_its_way() {
    purlis_core::unsteered!();
    let dir = tempfile::tempdir().expect("a folder");
    let store = purlis_core::mergequeued::Store::at(dir.path().join("queued"));
    let mut project = Fake::new();
    project.holds = MergeHolds::kept(Some(store), &project.root, MovingHeads::default());
    let (on, merge, moved) = (github(), an_enqueue(HEAD), an_enqueue(MOVED));
    let holds = &project.holds;

    let push = holds
        .moving
        .on_its_way("GitHub.com", 443, "O/R", &HEAD.to_uppercase());
    let again = holds
        .moving
        .on_its_way("GitHub.com", 443, "O/R", &HEAD.to_uppercase());
    let elsewhere = holds.moving.on_its_way("github.com", 443, "o/other", MOVED);
    assert_eq!(
        holds.will_queue(&on, STEWARD, &merge),
        Err(Unlisted::HeadMoving)
    );
    assert_eq!(head_waits(&project, HEAD), None, "not listed");
    assert_eq!(holds.will_queue(&on, STEWARD, &moved), Ok(()));
    drop((push, elsewhere));
    assert_eq!(
        holds.will_queue(&on, STEWARD, &merge),
        Err(Unlisted::HeadMoving),
        "one of the two is still on its way"
    );
    drop(again);
    assert_eq!(holds.will_queue(&on, STEWARD, &merge), Ok(()));
    assert_eq!(head_waits(&project, HEAD), Some(HeadWaits::Queued));
}

/// #11212: of a push and an enqueue at the same head that race, at most one goes on, whichever is
/// first.
#[test]
fn a_push_racing_an_enqueue_of_its_head_never_goes_on_with_it() {
    purlis_core::unsteered!();
    let dir = tempfile::tempdir().expect("a folder");
    let store = purlis_core::mergequeued::Store::at(dir.path().join("queued"));
    let root = Fake::new().root;
    let holds = MergeHolds::kept(Some(store), &root, MovingHeads::default());
    let (on, merge) = (github(), an_enqueue(HEAD));
    for round in 0..300 {
        let start = std::sync::Barrier::new(2);
        // Each keeps what it holds until both are decided, as a request does until it is answered.
        let (push, enqueue) = std::thread::scope(|scope| {
            let push = scope.spawn(|| {
                start.wait();
                let way = holds.moving.on_its_way("github.com", 443, "o/r", HEAD);
                (holds.waits_on_head("github.com", 443, "o/r", HEAD), way)
            });
            let enqueue = scope.spawn(|| {
                start.wait();
                holds.will_queue(&on, STEWARD, &merge)
            });
            (push.join().unwrap(), enqueue.join().unwrap())
        });
        assert!(
            push.0.is_some() || enqueue.is_err(),
            "round {round}: both went on"
        );
        if enqueue.is_ok() {
            holds.queue_answered(&on, &merge);
        }
    }
}

/// #11202: a request is not listed where the list can't be written, does not read, or is kept nowhere,
/// and what was listed stays as it was.
#[test]
fn an_enqueue_is_not_listed_where_the_list_cannot_be_kept() {
    purlis_core::unsteered!();
    let dir = tempfile::tempdir().expect("a folder");
    let mut project = Fake::new();
    let root = project.root.clone();
    let (on, merge) = (github(), an_enqueue(HEAD));
    assert!(
        project.holds.will_queue(&on, STEWARD, &merge).is_err(),
        "nowhere"
    );

    let blocked = dir.path().join("blocked");
    std::fs::write(&blocked, "").expect("a file where the folder would be");
    let unread = purlis_core::mergequeued::Store::at(dir.path().join("unread"));
    let file = unread.file(&root);
    std::fs::create_dir_all(file.parent().expect("its folder")).expect("its folder");
    std::fs::write(&file, "not a list").expect("written");
    for store in [purlis_core::mergequeued::Store::at(&blocked), unread] {
        project.holds = MergeHolds::kept(Some(store), &root, MovingHeads::default());
        assert!(project.holds.will_queue(&on, STEWARD, &merge).is_err());
        assert!(!project.holds.watched());
    }
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "not a list");
}

/// R-053: where the forge has not said for a while, the person can let it go, and the window is told
/// again.
#[test]
fn a_head_the_forge_does_not_say_of_waits_for_the_person_to_let_it_go() {
    purlis_core::unsteered!();
    let project = Fake::new();
    project.holds.queue(&request_at(HEAD), &github(), None);
    *project.landing.lock().unwrap() = None;
    for _ in 0..super::UNREAD_ROUNDS {
        assert_eq!(head_waits(&project, HEAD), Some(HeadWaits::Queued));
        assert!(super::watched_once(&project));
    }
    let told = project.unread.lock().unwrap().len();
    assert_eq!(head_waits(&project, HEAD), Some(HeadWaits::QueueUnread));
    assert_eq!(project.unread.lock().unwrap().len(), told + 1);

    super::stopped_waiting(&project, "github.com", "o/r", 12);
    assert_eq!(head_waits(&project, HEAD), None);
}

/// R-055: a list that does not read is said so, open or closed, and is never written over. Repaired
/// or taken away, it counts at once, with what was found meanwhile.
#[test]
fn a_list_that_does_not_read_is_left_for_the_person_and_read_again() {
    purlis_core::unsteered!();
    let dir = tempfile::tempdir().expect("a folder");
    let store = purlis_core::mergequeued::Store::at(dir.path().join("queued"));
    let mut project = Fake::new();
    let root = project.root.clone();
    project.holds = MergeHolds::kept(Some(store.clone()), &root, MovingHeads::default());
    project.holds.queue(&request_at(HEAD), &github(), None);
    let file = store.file(&root);
    assert_eq!(project.holds.list(), Some(file.clone()));
    let good = std::fs::read_to_string(&file).expect("the list");
    let closed = |oid| super::kept_head(&store, &root, "github.com", 443, "o/r", oid);
    assert_eq!(closed(HEAD), Some(HeadWaits::Queued));
    assert_eq!(closed(MOVED), None);

    for repaired in [true, false] {
        std::fs::write(&file, "not a list").expect("written");
        assert_eq!(closed(HEAD), Some(HeadWaits::ListUnread));
        project.holds = MergeHolds::kept(Some(store.clone()), &root, MovingHeads::default());
        assert_eq!(head_waits(&project, HEAD), Some(HeadWaits::ListUnread));

        project.holds.queue(&request_at(MOVED), &github(), None);
        assert_eq!(head_waits(&project, MOVED), Some(HeadWaits::Queued));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "not a list");

        if repaired {
            std::fs::write(&file, &good).expect("repaired");
        } else {
            std::fs::remove_file(&file).expect("taken away");
        }
        let was = repaired.then_some(HeadWaits::Queued);
        assert_eq!(head_waits(&project, HEAD), was);
        assert_eq!(head_waits(&project, &"e".repeat(40)), None);
        assert_eq!(closed(HEAD), was);
        assert_eq!(closed(MOVED), Some(HeadWaits::Queued));
    }
}

/// #11212: a request a press queued, or one found queued, that is said not ready at its head is told
/// to the person, about the chat that asked where it is open. One a chat's merge queued is told from
/// that merge's line, and one at another head, of another request or not queued is told of nobody.
#[test]
fn a_request_no_chats_merge_queued_is_told_to_the_person_as_it_is_said_not_ready() {
    purlis_core::unsteered!();
    let project = Fake::new();
    let says = |host: &str, number, head: &str| {
        super::queued_said_not_ready(&project, host, "O/R", number, head);
        std::mem::take(&mut *project.updates.lock().unwrap())
    };
    assert_eq!(says("github.com", 12, HEAD), []);

    let asked = super::Asker {
        session: Some(4),
        id: None,
    };
    project
        .holds
        .queue(&request_at(HEAD), &github(), Some(asked));
    let said = format!(
        "Request 12 of `o/r`, queued at `{}`, was said not ready after it was queued. It can still \
         merge.",
        &HEAD[..12]
    );
    let key = format!("merge-to-check:o/r:12:{HEAD}:ended");
    assert_eq!(
        says("github.com", 12, HEAD),
        [(4, key.clone(), said.clone())]
    );
    assert_eq!(says("github.com", 13, HEAD), []);
    assert_eq!(says("github.com", 12, &"d".repeat(40)), []);
    assert_eq!(says("gitlab.com", 12, HEAD), []);

    let found = Fake::new();
    found.holds.queue(&request_at(HEAD), &github(), None);
    super::queued_said_not_ready(&found, "github.com", "o/r", 12, HEAD);
    assert_eq!(*found.updates.lock().unwrap(), [(0, key, said)]);

    let carried = Fake::new();
    let merge = purlis_core::enforcement::CarriedMerge {
        repo: "github.com/o/r",
        request: 12,
        head: HEAD,
        base: "main",
        ..Default::default()
    };
    assert!(carried.holds.queue_carried(&github(), "01CHAT", &merge));
    super::queued_said_not_ready(&carried, "github.com", "o/r", 12, HEAD);
    assert_eq!(*carried.updates.lock().unwrap(), []);
}

/// #11212: while the list does not read, no request is known not to be in it, so a retarget waits,
/// open or closed; one that did read is said as queued. Repaired, only the queued one's waits.
#[test]
fn a_retarget_waits_while_the_list_of_queued_requests_does_not_read() {
    purlis_core::unsteered!();
    let dir = tempfile::tempdir().expect("a folder");
    let store = purlis_core::mergequeued::Store::at(dir.path().join("queued"));
    let mut project = Fake::new();
    let root = project.root.clone();
    project.holds = MergeHolds::kept(Some(store.clone()), &root, MovingHeads::default());
    project.holds.queue(&request_at(HEAD), &github(), None);
    let file = store.file(&root);
    let good = std::fs::read_to_string(&file).expect("the list");
    let closed = |number| super::kept_queued(&store, &root, "github.com", 443, "o/r", number);
    let open = |project: &Fake, number| super::waits_in(project, "github.com", 443, "o/r", number);
    assert_eq!(closed(13), None);
    assert_eq!(open(&project, 13), None);

    // One of its two requests reads.
    let line = good
        .split_once("\"queued\":[")
        .and_then(|(_, rest)| rest.strip_suffix("]}"))
        .expect("its one request");
    let half = good.replace(line, &format!("{line},{}", line.replace(HEAD, "x")));
    std::fs::write(&file, half).expect("written");
    project.holds = MergeHolds::kept(Some(store.clone()), &root, MovingHeads::default());
    assert_eq!(closed(12), Some(MergeWaits::Queued));
    assert_eq!(open(&project, 12), Some(MergeWaits::Queued));
    assert_eq!(closed(13), Some(MergeWaits::ListUnread));
    assert_eq!(open(&project, 13), Some(MergeWaits::ListUnread));

    std::fs::write(&file, &good).expect("repaired");
    assert_eq!(closed(13), None);
    assert_eq!(open(&project, 13), None);
    assert_eq!(open(&project, 12), Some(MergeWaits::Queued));
}

/// #9491, 4: the request is kept as queued before its ask goes, on a press and on the watch, so
/// at no moment between is a retarget carried: what waits is asked as the ask goes.
#[test]
fn a_request_is_kept_as_queued_before_its_ask_goes() {
    purlis_core::unsteered!();
    use purlis_core::mergehold::MergeForge as _;
    let project = Fake::new();
    let mut exchanges = github_contract("lands_through_queue");
    exchanges.push(github_pull_into("main"));
    exchanges.extend(github_contract("enqueue_at"));
    let backend = github().forge.backend_over(recorded(exchanges));
    let queued = || project.holds.queue(&request_at(HEAD), &github(), None);
    let forge = super::Marked {
        forge: mergehold::ByForge {
            backend: backend.as_ref(),
            caller: purlis_core::forge::backend::Caller::window(),
            path: "o/r".to_owned(),
        },
        marked: &|| {},
        queued: &queued,
    };
    // The core takes the ask away only once this has answered.
    assert_eq!(
        forge.land(&request_at(HEAD), false, mergehold::LandAs::Merge),
        Ok(mergehold::Merged::Queued { position: Some(1) })
    );
    assert_eq!(waits(&project), Some(MergeWaits::Queued));
}

/// #9491, 4: the person queued the request on the forge, and the ask went (its chat closed, or
/// Don't merge) before the watch saw it. The watch looks once more, and keeps it as queued; one
/// that is not queued is let go.
#[test]
fn a_request_queued_on_the_forge_is_kept_though_its_ask_went_before_the_watch_saw_it() {
    purlis_core::unsteered!();
    type Goes = fn(&Fake);
    let ways: [(&str, Goes); 2] = [
        ("its chat closed", |project| project.holds.forget(4)),
        ("Don't merge", |project| {
            super::put_away(&project.holds, 4, &request_at(HEAD)).expect("put away");
        }),
    ];
    for (how, goes) in ways {
        for (landing, kept) in [
            (Landing::Queued, Some(MergeWaits::Queued)),
            (Landing::Open, None),
        ] {
            let project = Fake::new();
            assert!(matches!(
                answer(&project, &project.ask(12)),
                Answer::MergeHeld { .. }
            ));
            goes(&project);
            assert!(project.holds.every().is_empty(), "{how}");
            assert!(project.holds.watched(), "{how}: the watch looks once more");

            // A round the forge does not answer is tried again.
            *project.landing.lock().unwrap() = None;
            assert!(super::watched_once(&project), "{how}");
            *project.landing.lock().unwrap() = Some(landing);
            super::watched_once(&project);
            assert_eq!(waits(&project), kept, "{how}: {landing:?}");
            assert_eq!(project.holds.watched(), kept.is_some(), "{how}");
        }
    }
}

/// #9491, 5: while a press is at the forge, its chat asks again at a new head, which takes the
/// pressed ask's place, and then closes. The request waits for the whole press all the same, and
/// no longer.
#[test]
fn a_pressed_request_waits_until_its_press_returns_though_its_ask_was_raised_again() {
    purlis_core::unsteered!();
    let project = Fake::new();
    assert!(matches!(
        answer(&project, &project.ask(12)),
        Answer::MergeHeld { .. }
    ));
    asked_once_more(&project);
    let transport = recorded(a_github_merge_at_head());
    let backend_of = |on: &OnForge| on.forge.backend_over(transport.clone());
    let during = Mutex::new(None);

    let pressed = super::press(
        &project.holds,
        4,
        "o/r",
        12,
        HEAD,
        Seen::Protects,
        &backend_of,
        &|| {
            let mut during = during.lock().unwrap();
            if during.is_none() {
                project
                    .holds
                    .raised_for_a_test(4, request_at(MOVED), facts(), github());
                project.holds.forget(4);
                *during = Some((project.holds.every().len(), waits(&project)));
            }
        },
        &|_, _| {},
    );

    assert_eq!(
        during.into_inner().unwrap(),
        Some((0, Some(MergeWaits::Asked))),
        "no ask is left, and the request waits"
    );
    assert_eq!(pressed, merged_as_asked());
    assert_eq!(waits(&project), None, "the press returned");
}

/// #9491, 7: the lock's gaps change while the ask waits, and the base stays covered, so the row's
/// sentence is the same. What the window is told says the lock changed, until it is as first shown.
#[test]
fn a_lock_whose_gaps_changed_while_the_ask_waited_says_so() {
    purlis_core::unsteered!();
    let project = Fake::new();
    assert!(matches!(
        answer(&project, &project.ask(12)),
        Answer::MergeHeld { .. }
    ));
    let shown = || {
        super::reread_shown(&project, 4, "o/r", 12, HEAD)
            .expect("read again")
            .facts
    };
    let first = shown();
    assert!(!first.lock_changed);

    let mut changed = at(HEAD);
    changed.facts.gaps = "one more bypass".to_owned();
    *project.read.lock().unwrap() = Ok(changed);
    let now = shown();
    assert!(now.lock_changed);
    assert_eq!(now.ruleset, first.ruleset, "the same sentence");

    *project.read.lock().unwrap() = Ok(at(HEAD));
    assert!(!shown().lock_changed, "as first shown again");
}

/// #9548, 1: the watch reads a queued request open, and before it lets it go the person's press
/// queues the same request again. The press's finding stays queued, and the watch's next round
/// asks of it. Red where the watch let go whatever equalled what it had read: a retarget of the
/// request queued again was carried.
#[test]
fn a_request_queued_again_while_the_watch_read_it_open_stays_queued() {
    purlis_core::unsteered!();
    let project = Fake::new();
    project.holds.queue(&request_at(HEAD), &github(), None);
    *project.landing.lock().unwrap() = Some(Landing::Open);
    let (started, watch_started) = channel();
    let (answer_watch, answer_rx) = channel();
    *project.landed_waits.lock().unwrap() = Some((started, answer_rx));

    std::thread::scope(|scope| {
        let holds = &project.holds;
        scope.spawn(move || {
            watch_started.recv().expect("the watch is reading");
            holds.queue(&request_at(HEAD), &github(), None);
            answer_watch.send(()).unwrap();
        });
        super::watched_once(&project);
    });

    assert_eq!(waits(&project), Some(MergeWaits::Queued));
    *project.landing.lock().unwrap() = Some(Landing::Merged);
    assert!(!super::watched_once(&project));
    assert_eq!(waits(&project), None, "read of the new finding, it goes");
}

/// #9548, 5: the watch keeps a request the forge has queued before it answers where it landed,
/// and so before the core takes its ask away: at no moment between is a retarget carried. Driven
/// through the watch's own round (#9592, 3): right after the core lets the ask go, as it reads
/// the next ask's request, and as the ask's going is recorded, a retarget is already refused.
/// Red where it was kept only once the watch had settled the ask, or just before it did.
#[test]
fn the_watch_keeps_a_request_as_queued_before_its_ask_goes() {
    purlis_core::unsteered!();
    let project = Fake::new();
    for number in [12, 13] {
        assert!(matches!(
            answer(&project, &project.ask(number)),
            Answer::MergeHeld { .. }
        ));
    }
    *project.landing.lock().unwrap() = Some(Landing::Queued);
    project.waits_at_landed.lock().unwrap().clear();

    super::watched_once(&project);

    assert!(project.holds.every().is_empty(), "both asks went");
    assert_eq!(
        *project.waits_at_landed.lock().unwrap(),
        [Some(MergeWaits::Asked), Some(MergeWaits::Queued)],
        "12 asked as its request was read, kept already as the core let its ask go and read 13's"
    );
    assert!(matches!(
        project.recorded.lock().unwrap().last(),
        Some((4, Stop::AskAnswered(_)))
    ));
    assert_eq!(
        project.waits_at_record.lock().unwrap().last(),
        Some(&Some(MergeWaits::Queued)),
        "kept already as its going was recorded"
    );
    assert_eq!(waits(&project), Some(MergeWaits::Queued));
}

/// #9592, 1: a chat retargets a request whose ask went while the watch is asking the forge where
/// it stands. The route still asks the forge itself, and refuses the retarget of one the forge
/// has queued. Red where the watch held the gone asks to itself while it asked.
#[test]
fn a_retarget_while_the_watch_reads_a_gone_ask_is_asked_of_the_forge_at_once() {
    purlis_core::unsteered!();
    let project = Fake::new();
    assert!(matches!(
        answer(&project, &project.ask(12)),
        Answer::MergeHeld { .. }
    ));
    super::put_away(&project.holds, 4, &request_at(HEAD)).expect("put away");
    *project.landing.lock().unwrap() = Some(Landing::Queued);
    let (started, watch_started) = channel();
    let (answer_watch, answer_rx) = channel();
    *project.landed_waits.lock().unwrap() = Some((started, answer_rx));

    let retargeted = std::thread::scope(|scope| {
        let project = &project;
        let route = scope.spawn(move || {
            watch_started.recv().expect("the watch is reading");
            let waits = super::waits_in(project, "github.com", 443, "o/r", 12);
            answer_watch.send(()).unwrap();
            waits
        });
        super::watched_once(project);
        route.join().expect("the route answered")
    });

    assert_eq!(retargeted, Some(MergeWaits::Queued));
    assert_eq!(waits(&project), Some(MergeWaits::Queued));
}

/// #9592, 1 and 2: a retarget of a request whose ask went, where the forge has not answered
/// within the short wait whether it was queued since, is refused as still being read, and after
/// that wait, not the forge's own timeout: it runs on the forge route's own thread. Once the
/// forge has answered that it is not queued, a retarget is carried. Red where a read past the
/// wait was carried as not said (fail open).
#[test]
fn a_retarget_the_forge_has_not_answered_of_in_the_short_wait_is_refused() {
    purlis_core::unsteered!();
    let project = Fake::new();
    assert!(matches!(
        answer(&project, &project.ask(12)),
        Answer::MergeHeld { .. }
    ));
    super::put_away(&project.holds, 4, &request_at(HEAD)).expect("put away");
    let (answer_read, read_answers) = channel();
    *project.landing_gate.lock().unwrap() = Some(read_answers);
    *project.landing_late.lock().unwrap() = true;

    let waits = super::waits_in(&project, "github.com", 443, "o/r", 12);

    assert_eq!(waits, Some(MergeWaits::QueueBeingRead));
    assert_eq!(
        *project.landing_waited.lock().unwrap(),
        [super::A_GONE_ASK_IS_READ_WITHIN],
        "waited the short wait once, on the forge route's own thread (#9625: no real clock)"
    );
    assert!(super::A_GONE_ASK_IS_READ_WITHIN <= std::time::Duration::from_secs(5));
    *project.landing_late.lock().unwrap() = false;
    answer_read.send(Some(Landing::Open)).unwrap();
    project.answered();
    assert_eq!(
        super::waits_in(&project, "github.com", 443, "o/r", 12),
        None,
        "the forge said it is not queued"
    );
}

/// #9592, 4: retargets of one gone ask, while the forge has not answered of it, wait on one read
/// of the forge, not a thread each; one the forge then answers queued is refused as queued.
#[test]
fn retargets_of_a_gone_ask_wait_on_one_read_of_the_forge() {
    purlis_core::unsteered!();
    let project = Fake::new();
    assert!(matches!(
        answer(&project, &project.ask(12)),
        Answer::MergeHeld { .. }
    ));
    super::put_away(&project.holds, 4, &request_at(HEAD)).expect("put away");
    let (answer_read, read_answers) = channel();
    *project.landing_gate.lock().unwrap() = Some(read_answers);
    *project.landing_late.lock().unwrap() = true;

    let said = std::thread::scope(|scope| {
        let project = &project;
        let routes: Vec<_> = (0..3)
            .map(|_| scope.spawn(move || super::waits_in(project, "github.com", 443, "o/r", 12)))
            .collect();
        routes
            .into_iter()
            .map(|route| route.join().expect("the route answered"))
            .collect::<Vec<_>>()
    });

    assert_eq!(said, [Some(MergeWaits::QueueBeingRead); 3]);
    assert_eq!(
        *project.landing_reads.lock().unwrap(),
        1,
        "one read of the forge"
    );
    assert_eq!(
        *project.landing_waited.lock().unwrap(),
        [super::A_GONE_ASK_IS_READ_WITHIN; 3],
        "each waited the short wait (#9625: no real clock)"
    );
    *project.landing_late.lock().unwrap() = false;
    *project.landing.lock().unwrap() = Some(Landing::Queued);
    answer_read.send(Some(Landing::Queued)).unwrap();
    assert_eq!(
        super::waits_in(&project, "github.com", 443, "o/r", 12),
        Some(MergeWaits::Queued)
    );
}

/// #9625, 1: a retarget that joins a read of a gone ask already at the forge takes only its
/// "queued": the read began before the retarget arrived, so any other answer may be of a time
/// before the person queued the request, and the retarget is refused as still being read (fail
/// closed). The next retarget reads the forge anew and is carried where it is not queued. Red
/// where a joined read's "open" or "not said" carried the retarget.
#[test]
fn a_retarget_that_joins_a_read_begun_before_it_takes_only_its_queued() {
    purlis_core::unsteered!();
    for (joined, refused) in [
        (Some(Landing::Open), Some(MergeWaits::QueueBeingRead)),
        (None, Some(MergeWaits::QueueBeingRead)),
        (Some(Landing::Queued), Some(MergeWaits::Queued)),
    ] {
        let project = Fake::new();
        assert!(matches!(
            answer(&project, &project.ask(12)),
            Answer::MergeHeld { .. }
        ));
        super::put_away(&project.holds, 4, &request_at(HEAD)).expect("put away");
        let (answer_read, read_answers) = channel();
        *project.landing_gate.lock().unwrap() = Some(read_answers);
        *project.landing_late.lock().unwrap() = true;
        assert_eq!(
            super::waits_in(&project, "github.com", 443, "o/r", 12),
            Some(MergeWaits::QueueBeingRead),
            "{joined:?}: the first retarget's read is still at the forge"
        );
        *project.landing_late.lock().unwrap() = false;
        let (waiting, waits_begun) = channel();
        *project.landing_waiting.lock().unwrap() = Some(waiting);

        let said = std::thread::scope(|scope| {
            let project = &project;
            let route = scope.spawn(move || {
                let waits = super::waits_in(project, "github.com", 443, "o/r", 12);
                // A retarget that never waited lets the test go on, to fail, not hang.
                project.landing_waiting.lock().unwrap().take();
                waits
            });
            waits_begun
                .recv()
                .expect("the second retarget waits on the read");
            answer_read.send(joined).unwrap();
            route.join().expect("the route answered")
        });

        assert_eq!(said, refused, "{joined:?}");
        assert_eq!(
            *project.landing_reads.lock().unwrap(),
            1,
            "{joined:?}: it joined the read"
        );
        *project.landing.lock().unwrap() = Some(Landing::Open);
        let again = super::waits_in(&project, "github.com", 443, "o/r", 12);
        if joined != Some(Landing::Queued) {
            assert_eq!(again, None, "{joined:?}: a fresh read says it is open");
            assert_eq!(*project.landing_reads.lock().unwrap(), 2, "{joined:?}");
        }
    }
}

/// #9625, 2: two chats' asks for the same request at the same head went, so it is listed gone
/// twice. A retarget waits on its read once, not once for each, so the route is held at most the
/// short wait. Red where it waited twice.
#[test]
fn a_request_two_chats_asks_went_for_is_waited_on_once() {
    purlis_core::unsteered!();
    let project = Fake::new();
    project
        .holds
        .raised_for_a_test(4, request_at(HEAD), facts(), github());
    project
        .holds
        .raised_for_a_test(5, request_at(HEAD), facts(), github());
    project.holds.forget(4);
    project.holds.forget(5);
    let (_answer_read, read_answers) = channel();
    *project.landing_gate.lock().unwrap() = Some(read_answers);
    *project.landing_late.lock().unwrap() = true;

    assert_eq!(
        super::waits_in(&project, "github.com", 443, "o/r", 12),
        Some(MergeWaits::QueueBeingRead)
    );

    assert_eq!(
        *project.landing_waited.lock().unwrap(),
        [super::A_GONE_ASK_IS_READ_WITHIN],
        "waited once"
    );
}

/// #9548, 4: the person queues the request on the forge after its ask went (Don't merge), and a
/// chat retargets it before the watch's next round. The route asks the forge at once and refuses
/// it; one the forge says is not queued, or does not answer of, is carried as before. Red where
/// the request was unprotected until the watch's next round.
#[test]
fn a_request_queued_on_the_forge_after_its_ask_went_is_refused_a_retarget_at_once() {
    purlis_core::unsteered!();
    for (landing, refused) in [
        (Some(Landing::Queued), Some(MergeWaits::Queued)),
        (Some(Landing::Open), None),
        (None, None),
    ] {
        let project = Fake::new();
        assert!(matches!(
            answer(&project, &project.ask(12)),
            Answer::MergeHeld { .. }
        ));
        super::put_away(&project.holds, 4, &request_at(HEAD)).expect("put away");
        *project.landing.lock().unwrap() = landing;

        assert_eq!(
            super::waits_in(&project, "github.com", 443, "o/r", 12),
            refused,
            "{landing:?}"
        );
        assert_eq!(waits(&project), refused, "{landing:?}: kept as it was read");
    }
}

/// #9548, 2: the person put the Notice of a request the forge does not say of away, and a chat is
/// refused its retarget, told to ask the person for Stop waiting. The window is told the request
/// again, so the Notice with Stop waiting comes back. Red where it was told only when the list
/// changed.
#[test]
fn a_refusal_for_a_request_the_forge_does_not_say_of_names_it_to_the_window_again() {
    purlis_core::unsteered!();
    let project = Fake::new();
    project.holds.queue(&request_at(HEAD), &github(), None);
    *project.landing.lock().unwrap() = None;
    for _ in 0..super::UNREAD_ROUNDS {
        assert!(super::watched_once(&project));
    }
    let named = vec![super::QueuedUnread {
        host: "github.com".to_owned(),
        repo: "o/r".to_owned(),
        number: 12,
    }];
    assert_eq!(
        project.unread.lock().unwrap().as_slice(),
        std::slice::from_ref(&named)
    );

    assert_eq!(
        super::waits_in(&project, "github.com", 443, "o/r", 12),
        Some(MergeWaits::QueueUnread)
    );

    assert_eq!(
        *project.unread.lock().unwrap(),
        [named.clone(), named.clone()]
    );
    assert_eq!(
        *project.refused_told.lock().unwrap(),
        [None, Some(named[0].clone())],
        "the refused request is named, so only its Notice comes back (#9592, 4)"
    );
}

/// What is logged while `f` runs.
fn logged(f: impl FnOnce()) -> String {
    #[derive(Clone, Default)]
    struct Kept(Arc<Mutex<Vec<u8>>>);
    impl std::io::Write for Kept {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let kept = Kept::default();
    let writer = kept.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    tracing::subscriber::with_default(subscriber, || {
        // Another test's thread may have met these log lines first, with no subscriber, and
        // cached them as never wanted (tokio-rs/tracing#2874): ask again, now this one is in.
        tracing::callsite::rebuild_interest_cache();
        f();
    });
    String::from_utf8(kept.0.lock().unwrap().clone()).unwrap()
}

/// #9548, 4: the ask went, and the forge does not say for [`super::UNREAD_ROUNDS`] rounds whether
/// its request is queued. The watch stops looking, and says so in the log, once. Red where it was
/// dropped in silence.
#[test]
fn an_ask_that_went_whose_request_the_forge_does_not_say_of_is_let_go_in_the_log() {
    purlis_core::unsteered!();
    let project = Fake::new();
    assert!(matches!(
        answer(&project, &project.ask(12)),
        Answer::MergeHeld { .. }
    ));
    super::put_away(&project.holds, 4, &request_at(HEAD)).expect("put away");
    *project.landing.lock().unwrap() = None;

    let said = logged(|| {
        for _ in 0..=super::UNREAD_ROUNDS {
            super::watched_once(&project);
        }
    });

    assert!(!project.holds.watched(), "no longer looked for");
    assert_eq!(said.matches("no longer looks").count(), 1, "{said}");
    assert!(said.contains("#12 of o/r"), "{said}");
}

/// What chat 4 was told of its held merge of request 12 of `o/r`, in turn (#9920). Anything told
/// another chat, or of another request, fails the test.
fn told_to_4(project: &Fake) -> Vec<Told> {
    project
        .told
        .lock()
        .unwrap()
        .iter()
        .map(|(chat, outcome)| {
            assert_eq!(*chat, 4, "told the chat that asked: {outcome:?}");
            assert_eq!(
                outcome.about,
                About::Merge {
                    repo: "o/r".to_owned(),
                    number: 12
                }
            );
            outcome.answer.clone()
        })
        .collect()
}

/// Chat 4's ask for request 12 at [`HEAD`], waiting, and asked once more, so a press merges.
fn asked_and_once_more() -> Fake {
    let project = Fake::new();
    assert!(matches!(
        answer(&project, &project.ask(12)),
        Answer::MergeHeld { .. }
    ));
    asked_once_more(&project);
    project
}

/// #9920: a press that merges as asked tells the asking chat, on its next turn and once, that it
/// merged into the ask's base, with the merge commit the forge's record of it names. #11020: the
/// person is answered before that commit is read.
#[test]
fn a_press_that_merges_tells_its_chat_the_merge_commit_once() {
    purlis_core::unsteered!();
    const COMMIT: &str = "fedcba9876543210fedcba9876543210fedcba98";
    let project = asked_and_once_more();
    *project.merge_commit.lock().unwrap() = Some(COMMIT.to_owned());

    assert_eq!(
        pressed_through(&project, a_github_merge_at_head()),
        Ok(None)
    );

    assert_eq!(told_to_4(&project), [], "answered, and the commit unread");
    after_the_press(&project);

    let told = told_to_4(&project);
    assert_eq!(
        told,
        [Told::Merged {
            base: "main".to_owned(),
            commit: Some(COMMIT.to_owned()),
            by_queue: false
        }]
    );
    super::watched_once(&project);
    assert_eq!(
        told_to_4(&project).len(),
        1,
        "the watch tells it nothing more"
    );
}

/// #9920: a press that puts the request in its merge queue tells the chat it is queued; the
/// watch's reading that the queue merged it tells it merged, with the merge commit, once.
#[test]
fn a_press_that_queues_tells_its_chat_queued_and_then_merged_once() {
    purlis_core::unsteered!();
    for (landing, then) in [
        (
            Landing::Merged,
            Told::Merged {
                base: "main".to_owned(),
                commit: Some("abc".to_owned()),
                by_queue: true,
            },
        ),
        (
            Landing::Open,
            Told::LeftQueue {
                base: "main".to_owned(),
                closed: false,
            },
        ),
        (
            Landing::Closed,
            Told::LeftQueue {
                base: "main".to_owned(),
                closed: true,
            },
        ),
    ] {
        let project = asked_and_once_more();
        let mut exchanges = vec![github_pull_into("main")];
        exchanges.extend(github_contract("lands_through_queue"));
        exchanges.push(github_pull_into("main"));
        exchanges.extend(github_contract("enqueue_at"));
        assert_eq!(pressed_through(&project, exchanges), Ok(None));
        let queued = Told::Queued {
            base: "main".to_owned(),
            position: Some(1),
        };
        assert_eq!(
            told_to_4(&project),
            std::slice::from_ref(&queued),
            "{landing:?}"
        );

        *project.landing.lock().unwrap() = Some(Landing::Queued);
        super::watched_once(&project);
        assert_eq!(
            told_to_4(&project),
            std::slice::from_ref(&queued),
            "still queued: nothing new"
        );

        *project.merge_commit.lock().unwrap() = Some("abc".to_owned());
        *project.landing.lock().unwrap() = Some(landing);
        super::watched_once(&project);
        super::watched_once(&project);
        assert_eq!(
            told_to_4(&project),
            [queued, then.clone()],
            "{landing:?}: told once"
        );
    }
}

/// #9920: a press the forge refuses tells the chat the forge's words, once, and that the ask
/// still waits.
#[test]
fn a_press_the_forge_refuses_tells_its_chat_the_forges_words_once() {
    purlis_core::unsteered!();
    let project = asked_and_once_more();
    let mut exchanges = a_github_merge_at_head();
    exchanges.pop();
    let merge = exchanges.last_mut().expect("the merge call");
    merge["reply"] = serde_json::json!({"code": 1, "status": 405,
        "out": "{\"message\": \"Pull Request is not mergeable\"}",
        "err": "gh: Pull Request is not mergeable (HTTP 405)"});

    let said = pressed_through(&project, exchanges).expect_err("the forge refused");

    let told = told_to_4(&project);
    assert!(
        matches!(&told[..], [Told::Refused { why }] if why.contains("not mergeable")),
        "{told:?} ({said})"
    );
    assert_eq!(project.holds.every().len(), 1, "the ask still waits");
}

/// #9920: a press whose fresh read finds the facts moved merges nothing and tells the chat it
/// is asked again, in the words the person is shown, once.
#[test]
fn a_press_whose_facts_moved_tells_its_chat_it_is_asked_again_once() {
    purlis_core::unsteered!();
    let project = asked_and_once_more();
    *project.read.lock().unwrap() = Ok(at(MOVED));

    let said = pressed_through(&project, Vec::new()).expect_err("nothing merged");

    assert_eq!(said, super::MOVED);
    assert_eq!(
        told_to_4(&project),
        [Told::AskedAgain {
            why: super::MOVED.to_owned()
        }]
    );
}

/// #9920: a press that never reached the forge's merge because an earlier one holds the ask, or
/// the ask was not asked once more, tells the chat nothing: the press that acts tells it.
#[test]
fn a_press_that_does_nothing_at_the_forge_tells_its_chat_nothing() {
    purlis_core::unsteered!();
    let project = Fake::new();
    assert!(matches!(
        answer(&project, &project.ask(12)),
        Answer::MergeHeld { .. }
    ));
    // Not asked once more (Q269).
    let said = pressed_through(&project, Vec::new()).expect_err("nothing merged");
    assert!(said.contains("not asked once more"), "{said}");
    assert!(told_to_4(&project).is_empty());
}

/// #9920: Don't merge tells the chat that the person put the ask away and nothing was merged,
/// once; the watch tells it nothing more.
#[test]
fn dont_merge_tells_its_chat_it_was_put_away_once() {
    purlis_core::unsteered!();
    let project = Fake::new();
    assert!(matches!(
        answer(&project, &project.ask(12)),
        Answer::MergeHeld { .. }
    ));

    super::not_merged(&project, 4, "o/r", 12, HEAD).expect("put away");

    let put_away = Told::PutAway {
        by: purlis_core::askoutcome::PutAwayBy::Person,
    };
    assert_eq!(told_to_4(&project), std::slice::from_ref(&put_away));
    assert!(project.holds.every().is_empty(), "the ask went");
    super::watched_once(&project);
    assert_eq!(told_to_4(&project), [put_away]);
    assert!(
        super::not_merged(&project, 4, "o/r", 12, HEAD).is_err(),
        "a second Don't merge finds no ask"
    );
    assert_eq!(told_to_4(&project).len(), 1, "and tells nothing");
}

/// #9920: a pinned ask a push retired tells the chat once, whichever path retires it: the
/// press's re-read, the window's, View changes or the watch.
#[test]
fn a_retired_ask_tells_its_chat_once_on_every_path() {
    purlis_core::unsteered!();
    let put_away = Told::PutAway {
        by: purlis_core::askoutcome::PutAwayBy::Push,
    };
    type Retires<'a> = (&'a str, &'a dyn Fn(&Fake));
    let paths: [Retires; 4] = [
        ("press", &|project| {
            let _ = pressed_through(project, Vec::new());
        }),
        ("re-read", &|project| {
            let _ = super::reread_shown(project, 4, "o/r", 12, HEAD);
        }),
        ("view", &|project| {
            let _ = super::viewed(project, 4, "o/r", 12, HEAD);
        }),
        ("watch", &|project| {
            super::watched_once(project);
        }),
    ];
    for (path, retire) in paths {
        let project = pinned_and_pushed_past();
        retire(&project);
        super::watched_once(&project);
        assert_eq!(
            told_to_4(&project),
            std::slice::from_ref(&put_away),
            "{path}"
        );
    }
}

/// #9920: an ask the watch finds the forge has queued, merged or closed already is put away, and
/// its chat told so once. One found queued is then told when it merges; one closed is never told
/// it is queued, for no queue holds it.
#[test]
fn an_ask_the_forge_settled_tells_its_chat_once_and_then_how_the_queue_ended() {
    purlis_core::unsteered!();
    use purlis_core::askoutcome::PutAwayBy;
    for (landing, by) in [
        (Landing::Queued, PutAwayBy::AlreadyQueued),
        (Landing::Merged, PutAwayBy::AlreadyMerged),
        (Landing::Closed, PutAwayBy::AlreadyClosed),
    ] {
        let project = Fake::new();
        assert!(matches!(
            answer(&project, &project.ask(12)),
            Answer::MergeHeld { .. }
        ));
        *project.landing.lock().unwrap() = Some(landing);
        super::watched_once(&project);
        let settled = Told::PutAway { by };
        assert_eq!(
            told_to_4(&project),
            std::slice::from_ref(&settled),
            "{landing:?}"
        );

        *project.landing.lock().unwrap() = Some(Landing::Merged);
        super::watched_once(&project);
        super::watched_once(&project);
        let mut then = vec![settled];
        if landing == Landing::Queued {
            then.push(Told::Merged {
                base: "main".to_owned(),
                commit: None,
                by_queue: true,
            });
        }
        assert_eq!(told_to_4(&project), then, "{landing:?}");
    }
}

/// #9920: one read of the request open, out of any queue, just after it was queued may be stale:
/// it is not told as having left, and the merge read after it is told, once.
#[test]
fn one_open_read_of_a_queued_request_tells_nothing_and_its_merge_after_is_told() {
    purlis_core::unsteered!();
    let project = asked_and_once_more();
    let mut exchanges = vec![github_pull_into("main")];
    exchanges.extend(github_contract("lands_through_queue"));
    exchanges.push(github_pull_into("main"));
    exchanges.extend(github_contract("enqueue_at"));
    assert_eq!(pressed_through(&project, exchanges), Ok(None));
    let queued = Told::Queued {
        base: "main".to_owned(),
        position: Some(1),
    };

    *project.landing.lock().unwrap() = Some(Landing::Open);
    super::watched_once(&project);
    assert_eq!(
        told_to_4(&project),
        std::slice::from_ref(&queued),
        "one open read is not taken as having left"
    );
    assert_eq!(
        waits(&project),
        Some(MergeWaits::Queued),
        "still kept queued"
    );

    *project.landing.lock().unwrap() = Some(Landing::Merged);
    super::watched_once(&project);
    super::watched_once(&project);
    assert_eq!(
        told_to_4(&project),
        [
            queued,
            Told::Merged {
                base: "main".to_owned(),
                commit: None,
                by_queue: true,
            }
        ],
        "only the merge is told"
    );
}

/// #9920: the person's Stop waiting on a queued request the forge stopped saying of tells the
/// chat it was queued for that purlis tells it nothing more, once.
#[test]
fn stop_waiting_tells_the_chat_it_hears_nothing_more_once() {
    purlis_core::unsteered!();
    let project = Fake::new();
    project.holds.queue(
        &request_at(HEAD),
        &github(),
        Some(super::Asker::of(&project, 4)),
    );
    *project.landing.lock().unwrap() = None;
    for _ in 0..=super::UNREAD_ROUNDS {
        assert!(super::watched_once(&project));
    }
    assert_eq!(waits(&project), Some(MergeWaits::QueueUnread));

    super::stopped_waiting(&project, "github.com", "o/r", 12);
    super::stopped_waiting(&project, "github.com", "o/r", 12);

    assert_eq!(waits(&project), None);
    assert_eq!(
        told_to_4(&project),
        [Told::NoLongerWatched {
            base: "main".to_owned()
        }]
    );
}

/// #9920: a press GitLab sets to merge later, which purlis could not cancel, tells the chat the
/// forge's words, which say so, once, as a refusal, and the ask still waits.
#[test]
fn a_press_the_forge_set_to_merge_later_tells_its_chat_the_forges_words_once() {
    purlis_core::unsteered!();
    use purlis_core::forge::{Forge, Kind};
    use serde_json::json;
    let project = asked_and_once_more();
    project.holds.on_forge(
        4,
        &request_at(HEAD),
        OnForge {
            forge: Forge {
                kind: Kind::GitLab,
                host: "gitlab.com".to_owned(),
            },
            path: "o/r".to_owned(),
        },
    );
    let call = |method: Option<&str>, path: &str, fields: serde_json::Value, reply| {
        json!({"call": {"endpoint": {"rest": {"method": method, "path": path}}, "fields": fields},
               "reply": reply})
    };
    let ok = |out: serde_json::Value| json!({"code": 0, "out": out.to_string(), "err": ""});
    let request = json!({"iid": 12, "state": "opened", "sha": HEAD, "target_branch": "main",
                         "squash": false, "squash_on_merge": false, "title": "Add the parser",
                         "author": {"username": "octo"}});
    let exchanges = vec![
        call(None, "projects/o%2Fr", json!([]), ok(json!({"id": 3}))),
        call(
            None,
            "metadata",
            json!([]),
            ok(json!({"version": "19.4.0", "enterprise": false})),
        ),
        // Read as the press starts, and again just before the merge (#9444).
        call(
            None,
            "projects/o%2Fr/merge_requests/12",
            json!([]),
            ok(request.clone()),
        ),
        call(
            None,
            "projects/o%2Fr/merge_requests/12",
            json!([]),
            ok(request),
        ),
        call(
            Some("PUT"),
            "projects/o%2Fr/merge_requests/12/merge",
            json!([{"typed": ["squash", "false"]}, {"text": ["sha", HEAD]}]),
            ok(json!({"iid": 12, "state": "opened", "merge_when_pipeline_succeeds": true})),
        ),
        call(
            Some("POST"),
            "projects/o%2Fr/merge_requests/12/cancel_merge_when_pipeline_succeeds",
            json!([]),
            json!({"code": 1, "status": 405, "out": "{\"message\": \"405 Method Not Allowed\"}",
                   "err": "glab: 405 Method Not Allowed (HTTP 405)"}),
        ),
    ];

    let transport = recorded(exchanges);
    let backend_of = |on: &OnForge| on.forge.backend_over(transport.clone());
    let pressed = super::pressed_in(
        &project,
        4,
        "o/r",
        12,
        HEAD,
        Seen::Protects,
        &facts().digest(mergehold::LandAs::Merge),
        &backend_of,
    );
    assert_eq!(
        transport.unspent().len(),
        0,
        "every call was made: {pressed:?}"
    );
    let said = pressed.expect_err("nothing merged now");

    let told = told_to_4(&project);
    assert!(
        matches!(&told[..], [Told::Refused { why }]
            if why.contains("set !12 to merge later") && why.contains("Cancel its auto-merge")),
        "{told:?} ({said})"
    );
    assert_eq!(project.holds.every().len(), 1, "the ask still waits");
}

/// #9920: a queued request whose chat has closed tells nobody when it merges.
#[test]
fn a_queued_request_whose_chat_closed_tells_nobody_when_it_lands() {
    purlis_core::unsteered!();
    let mut project = asked_and_once_more();
    let mut exchanges = vec![github_pull_into("main")];
    exchanges.extend(github_contract("lands_through_queue"));
    exchanges.push(github_pull_into("main"));
    exchanges.extend(github_contract("enqueue_at"));
    assert_eq!(pressed_through(&project, exchanges), Ok(None));
    assert_eq!(told_to_4(&project).len(), 1);

    project.open = false;
    *project.landing.lock().unwrap() = Some(Landing::Merged);
    super::watched_once(&project);
    assert_eq!(told_to_4(&project).len(), 1, "nothing more");
}

/// #9957, 3: the person presses Stop waiting while a round of the watch reads that the request
/// merged. Only the one that let the request go tells its chat, so the chat hears exactly one
/// end: never both that it merged and that purlis no longer watches it. Red where each told what
/// it read, whichever let it go.
#[test]
fn stop_waiting_racing_a_watch_that_reads_the_merge_tells_the_chat_once() {
    purlis_core::unsteered!();
    let project = Fake::new();
    project.holds.queue(
        &request_at(HEAD),
        &github(),
        Some(super::Asker::of(&project, 4)),
    );
    *project.landing.lock().unwrap() = None;
    for _ in 0..=super::UNREAD_ROUNDS {
        assert!(super::watched_once(&project));
    }
    assert_eq!(waits(&project), Some(MergeWaits::QueueUnread));
    *project.landing.lock().unwrap() = Some(Landing::Merged);
    let (started, watch_started) = channel();
    let (answer_watch, answer_rx) = channel();
    *project.landed_waits.lock().unwrap() = Some((started, answer_rx));

    std::thread::scope(|scope| {
        let project = &project;
        scope.spawn(move || {
            watch_started.recv().expect("the watch is reading");
            super::stopped_waiting(project, "github.com", "o/r", 12);
            answer_watch.send(()).unwrap();
        });
        super::watched_once(project);
    });

    assert_eq!(waits(&project), None);
    assert_eq!(
        told_to_4(&project),
        [Told::NoLongerWatched {
            base: "main".to_owned()
        }],
        "the person's Stop waiting let it go first, so only it tells"
    );
}

/// #9989, 1: a press queued a request purlis does not know as queued, so its chat is named on no
/// request. The log says so in one line of words, each a space apart. Red where the message
/// held a run of spaces from a wrapped string literal.
#[test]
fn a_queued_request_purlis_does_not_know_is_said_in_the_log_in_plain_words() {
    purlis_core::unsteered!();
    let project = Fake::new();

    let said = logged(|| super::told_queued(&project, 4, &request_at(HEAD), &github(), Some(1)));

    assert!(
        said.contains("does not know it as queued, so the chat is not told how it ends"),
        "{said}"
    );
    let message = said
        .split_once("purlis: #12")
        .map_or("", |(_, message)| message);
    assert!(!message.contains("  "), "no run of spaces: {said}");
    assert_eq!(
        told_to_4(&project),
        [Told::Queued {
            base: "main".to_owned(),
            position: Some(1),
        }]
    );
}

/// #9989, 2: a press answered Queued, but the forge the ask was raised on is not known, so its
/// chat is told it is queued and named on no request. The log says so. Red where it said
/// nothing.
#[test]
fn a_press_that_queued_a_request_of_no_known_forge_says_so_in_the_log() {
    purlis_core::unsteered!();
    let project = Fake::new();
    let queued = Told::Queued {
        base: "main".to_owned(),
        position: None,
    };

    let said = logged(|| super::told_pressed(&project, 4, &request_at(HEAD), queued.clone(), None));

    assert!(said.contains("#12 of o/r"), "{said}");
    assert!(said.contains("is not known"), "{said}");
    assert_eq!(told_to_4(&project), [queued]);
    assert!(project.holds.queued().is_empty(), "named on no request");
}

/// #9989, 4: the person's Stop waiting on a queued request that tells two chats tells each that
/// purlis tells it nothing more, once, though it is pressed twice.
#[test]
fn stop_waiting_on_a_request_two_chats_were_told_of_tells_each_once() {
    purlis_core::unsteered!();
    let mut project = Fake::new();
    project.also_open = vec![5];
    for chat in [4, 5] {
        project.holds.queue(
            &request_at(HEAD),
            &github(),
            Some(super::Asker::of(&project, chat)),
        );
    }
    *project.landing.lock().unwrap() = None;
    for _ in 0..=super::UNREAD_ROUNDS {
        assert!(super::watched_once(&project));
    }
    assert_eq!(waits(&project), Some(MergeWaits::QueueUnread));

    super::stopped_waiting(&project, "github.com", "o/r", 12);
    super::stopped_waiting(&project, "github.com", "o/r", 12);

    assert_eq!(waits(&project), None);
    let mut told: Vec<(u32, Told)> = project
        .told
        .lock()
        .unwrap()
        .iter()
        .map(|(chat, outcome)| (*chat, outcome.answer.clone()))
        .collect();
    told.sort_by_key(|(chat, _)| *chat);
    let no_longer = Told::NoLongerWatched {
        base: "main".to_owned(),
    };
    assert_eq!(told, [(4, no_longer.clone()), (5, no_longer)]);
}

/// Chat 4 pushes a branch it has no record of, which raises its ask as its route does.
fn asks_to_push(project: &Fake) {
    use purlis_core::forge::proxy::{BranchAsk as _, ChatId, NotYours};
    purlis_core::windowonly::PushAsks {
        root: project.root.clone(),
        chat: "chat-four".to_owned(),
        session: Box::new(|| Some(4)),
        owner_of: Box::new(|_, _, _| None),
        given_away: Box::new(|_| None),
    }
    .ask(
        &ChatId::new("chat-four"),
        &[NotYours {
            host: "github.com".to_owned(),
            repo: "o/r".to_owned(),
            repo_id: 41,
            branch: "theirs".to_owned(),
        }],
    )
    .expect("the ask is raised");
}

/// D9.3 (R-123): the chat is idle and nobody lists the asks, so the watch alone ends its push ask
/// at 4 hours, tells the chat once, and then ends itself. The forge is read for none of it.
#[test]
fn the_watch_ends_an_idle_chats_push_ask_at_four_hours_tells_it_once_and_stops() {
    purlis_core::unsteered!();
    let project = Fake::new();
    asks_to_push(&project);
    let raised_at = purlis_core::windowonly::every(&project.root)[0].since;
    let told = Arc::<Mutex<Vec<(u32, String)>>>::default();
    purlis_core::windowonly::tell_unanswered_to(&project.root, {
        let told = Arc::clone(&told);
        Arc::new(move |chat, outcome| told.lock().unwrap().push((chat, outcome.line())))
    });

    *project.clock.lock().unwrap() = Some(raised_at + 14_399);
    assert!(super::watched_once(&project), "it waits: watched on");
    assert!(super::carries_on(&project));
    assert!(told.lock().unwrap().is_empty());

    *project.clock.lock().unwrap() = Some(raised_at + 14_400);
    assert!(!super::watched_once(&project), "nothing waits any more");
    assert!(!super::carries_on(&project), "so the watch ends");
    super::watched_once(&project);
    assert!(purlis_core::windowonly::every(&project.root).is_empty());
    let told = told.lock().unwrap();
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(told[0].0, 4);
    assert!(
        told[0]
            .1
            .starts_with("⬢ purlis: pushing to branch `theirs` in `o/r` — Nobody answered in time"),
        "{told:?}"
    );
    assert!(project.waited.lock().unwrap().is_empty(), "no forge read");
    purlis_core::windowonly::project_ended(&project.root);
}

/// The one held merge's facts, as its row is given them.
fn row(project: &Fake) -> crate::asking::MergeShown {
    match crate::asking::merge_hold(&super::waiting_now(project)[0]).answer {
        crate::asking::AnswerPath::MergeHold { facts, .. } => *facts,
        other => panic!("a merge hold's path: {other:?}"),
    }
}

fn said(vouch: mergehold::Vouch) -> Option<mergehold::Recorded> {
    Some(mergehold::Recorded {
        owner: Some("chat-one".to_owned()),
        vouch: Some(vouch),
        ..Default::default()
    })
}

/// R-030, R-163, R-164: the row says the rule the route gave, the chat that pushed the head and
/// what the chats said of it, each chat by what the person calls it.
#[test]
fn a_held_merges_row_says_its_reason_its_owner_and_its_vouch() {
    use crate::asking::VouchShown;
    let project = Fake::new();
    *project.says.lock().unwrap() = said(mergehold::Vouch::Ready("chat-gone".to_owned()));
    let why = purlis_core::forge::proxy::MergeHeldBy::HeadUnread;
    assert!(matches!(
        answer_within(
            &project,
            &project.ask(12),
            mergehold::THE_FORGE_IS_READ_OFF_THE_HOOK_WITHIN,
            Some(&why)
        ),
        Answer::MergeHeld { .. }
    ));
    let shown = row(&project);
    assert_eq!(shown.reason, Some(why.said()));
    assert_eq!(shown.owner.as_deref(), Some("`Fix 'login'`"));
    assert_eq!(
        shown.vouch,
        Some(VouchShown::Ready {
            chat: "a chat that has closed".to_owned()
        })
    );
    assert_eq!(shown.digest, project.holds.every()[0].digest());
}

/// A hook's own merge gives no reason, and one whose records were read too late is still raised.
#[test]
fn a_merge_whose_records_are_late_is_raised_and_the_next_read_fills_them() {
    let project = Fake::new();
    *project.says.lock().unwrap() = None;
    assert!(matches!(
        answer(&project, &project.ask(12)),
        Answer::MergeHeld { .. }
    ));
    let bare = row(&project);
    assert_eq!((bare.reason, bare.owner, bare.vouch), (None, None, None));

    *project.says.lock().unwrap() = said(mergehold::Vouch::Nobody);
    let drawn = *project.redrawn.lock().unwrap();
    super::watched_once(&project);
    assert_eq!(
        *project.judged.lock().unwrap(),
        [super::Judging::AHookMayWait, super::Judging::OffTheHook],
        "a ready is judged only once nothing waits"
    );
    assert_eq!(row(&project).vouch, Some(crate::asking::VouchShown::Nobody));
    assert!(
        *project.redrawn.lock().unwrap() > drawn,
        "the row is drawn again"
    );
    assert_eq!(row(&project).changed, None, "it is no change of the merge");
}

/// A transport that counts the calls sent through it: a client that is made sends none.
struct Sent {
    over: Arc<dyn Transport>,
    calls: Arc<std::sync::atomic::AtomicUsize>,
}

impl Transport for Sent {
    fn send(&self, forge: &purlis_core::forge::Forge, call: &Call) -> Result<Reply, NoAnswer> {
        self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.over.send(forge, call)
    }

    fn check_auth(
        &self,
        forge: &purlis_core::forge::Forge,
    ) -> Result<(), purlis_core::forge::ForgeError> {
        self.over.check_auth(forge)
    }
}

/// The second press of the one ask, as the row shows it now, and how often it reached the forge
/// for a merge.
fn pressed_as_shown(project: &Fake) -> (Result<Option<super::Surprise>, String>, usize) {
    let digest = project.holds.every()[0].digest();
    pressed_shown(project, &digest)
}

/// [`pressed_as_shown`], of a row that showed `digest`.
fn pressed_shown(project: &Fake, digest: &str) -> (Result<Option<super::Surprise>, String>, usize) {
    pressed_seeing(project, Seen::Protects, digest)
}

/// [`pressed_shown`], of a row that said `seen` of the ruleset.
fn pressed_seeing(
    project: &Fake,
    seen: Seen,
    digest: &str,
) -> (Result<Option<super::Surprise>, String>, usize) {
    let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let backend_of = |on: &OnForge| {
        on.forge.backend_over(std::sync::Arc::new(Sent {
            over: recorded(Vec::new()),
            calls: calls.clone(),
        }))
    };
    let pressed = super::pressed_in(project, 4, "o/r", 12, HEAD, seen, digest, &backend_of);
    (pressed, calls.load(std::sync::atomic::Ordering::SeqCst))
}

/// #10656: a press is refused where purlis's records do not read again, as where the forge does
/// not: a not ready may be in what was not read. The person's yes stands for the next press.
#[test]
fn a_press_whose_records_do_not_read_again_performs_nothing() {
    purlis_core::unsteered!();
    let project = Fake::new();
    *project.says.lock().unwrap() = said(mergehold::Vouch::Nobody);
    assert!(matches!(
        answer(&project, &project.ask(12)),
        Answer::MergeHeld { .. }
    ));

    let says = project.says.lock().unwrap().take();
    let first = super::reread(&project, 4, "o/r", 12, HEAD, Reread::AsksOnceMore)
        .expect_err("the first press");
    assert_eq!(first, super::RECORDS_NOT_READ);
    assert!(!project.holds.every()[0].asked, "nothing was asked");

    *project.says.lock().unwrap() = says;
    asked_once_more(&project);
    *project.says.lock().unwrap() = None;
    let (pressed, reached) = pressed_as_shown(&project);
    assert_eq!(pressed, Err(super::RECORDS_NOT_READ.to_owned()));
    assert_eq!(reached, 0, "the forge was asked for no merge");
    assert!(project.holds.every()[0].asked, "the yes stands");
}

/// #10656: what the chats said is read before each press asks or performs. The first press asks
/// of the merge as the records say it then; a change after it performs nothing and asks again.
#[test]
fn records_that_change_between_two_presses_perform_nothing_and_ask_again() {
    purlis_core::unsteered!();
    let project = Fake::new();
    *project.says.lock().unwrap() = said(mergehold::Vouch::Ready("chat-one".to_owned()));
    assert!(matches!(
        answer(&project, &project.ask(12)),
        Answer::MergeHeld { .. }
    ));

    // The first press finds the vouch gone, and it is of that the person is asked.
    *project.says.lock().unwrap() = said(mergehold::Vouch::Nobody);
    asked_once_more(&project);
    let asked = project.holds.every().remove(0);
    assert!(asked.asked, "asked of what this press read");
    assert_eq!(asked.asking.changed, None);
    let shown = asked.digest();

    *project.says.lock().unwrap() = said(mergehold::Vouch::NotReady("chat-one".to_owned()));
    let (pressed, reached) = pressed_shown(&project, &shown);
    let refused = pressed.expect_err("nothing merged");
    assert!(refused.contains("a chat said not ready"), "{refused}");
    assert_eq!(reached, 0, "the forge was asked for no merge");
    let now = project.holds.every().remove(0);
    assert!(!now.asked, "asked again");
    assert_eq!(now.asking.changed.as_deref(), Some("a chat said not ready"));
    assert_ne!(now.digest(), shown);
}

/// #10801: on a busy machine a read of the forge that outlasts the press's first wait is asked for
/// once more inside the same press, for twice as long, so the press acts. The two waits are 30
/// seconds at most. Red where both waits were the same ten seconds, and a late head had only one.
#[test]
fn a_read_slower_than_the_first_wait_lets_the_same_press_act() {
    purlis_core::unsteered!();
    let secs = std::time::Duration::from_secs;
    for late in [Late::Head, Late::Checks] {
        let project = Fake::new();
        assert!(matches!(
            answer(&project, &project.ask(12)),
            Answer::MergeHeld { .. }
        ));
        *project.slow.lock().unwrap() = Some((late, secs(12)));
        project.waited.lock().unwrap().clear();

        let first = super::reread(&project, 4, "o/r", 12, HEAD, Reread::AsksOnceMore);
        assert!(first.is_ok(), "{late:?}: {first:?}");
        let (pressed, reached) = pressed_as_shown(&project);

        assert!(reached > 0, "{late:?}: the press acts: {pressed:?}");
        assert_eq!(
            *project.waited.lock().unwrap(),
            [secs(10), secs(20), secs(10), secs(20)],
            "{late:?}"
        );
    }
}

/// #10801: what the forge does not give within the upper limit is not read, and never taken as
/// read: the press asks twice and no more, performs nothing, and the person's yes stands.
#[test]
fn a_read_slower_than_the_upper_limit_performs_nothing_and_keeps_the_yes() {
    purlis_core::unsteered!();
    for late in [Late::Head, Late::Checks] {
        let project = Fake::new();
        assert!(matches!(
            answer(&project, &project.ask(12)),
            Answer::MergeHeld { .. }
        ));
        asked_once_more(&project);
        *project.slow.lock().unwrap() = Some((late, std::time::Duration::from_secs(31)));
        project.waited.lock().unwrap().clear();

        let (pressed, reached) = pressed_as_shown(&project);

        let said = pressed.expect_err("a fact not read is never taken as read");
        assert!(said.contains("could not read"), "{late:?}: {said}");
        assert_eq!(reached, 0, "{late:?}: the forge was asked for no merge");
        assert_eq!(project.waited.lock().unwrap().len(), 2, "{late:?}");
        assert!(project.holds.every()[0].asked, "{late:?}: the yes stands");
    }
}

/// R-125: the asks that wait as purlis stops are told their chats at the next start, each once.
#[test]
fn a_merge_that_waited_as_purlis_stopped_is_told_its_chat_as_lost() {
    let project = Fake::new();
    std::fs::create_dir_all(purlis_core::plane::state_dir(&project.root)).unwrap();
    let record = || {
        std::sync::Arc::new(crate::heldlost::Record::of_merges(
            project.root.clone(),
            std::sync::Arc::new(|session| (session == 4).then(|| "chat-four".to_owned())),
        ))
    };
    project.holds.keep_record_in(record());
    assert!(project.holds.told_lost(|_| None).is_empty());
    answer(&project, &project.ask(12));
    project.holds.keep_record();

    let next = MergeHolds::default();
    next.keep_record_in(record());
    let told = next.told_lost(|id| (id == "chat-four").then_some(9));
    assert_eq!(told.len(), 1, "{told:?}");
    let (session, lost) = &told[0];
    assert_eq!(*session, 9);
    let outcome = lost.outcome();
    assert!(
        matches!(&outcome.about, About::Merge { repo, number: 12 } if repo == "o/r"),
        "{outcome:?}"
    );
    assert!(
        outcome.line().contains("Lost when purlis restarted"),
        "{}",
        outcome.line()
    );
    let again = MergeHolds::default();
    again.keep_record_in(record());
    assert!(again.told_lost(|_| Some(9)).is_empty(), "told once");
}

/// #10977: a press of Merge asks the forge several things, one after another. Each step is timed
/// by name, so a press that takes long names the one that did.
#[test]
fn a_press_times_each_step_it_waits_for_the_forge_in() {
    purlis_core::unsteered!();
    let project = Fake::new();
    assert!(matches!(
        answer(&project, &project.ask(12)),
        Answer::MergeHeld { .. }
    ));
    asked_once_more(&project);
    let transport = recorded(a_github_merge_at_head());
    let backend_of = |on: &OnForge| on.forge.backend_over(transport.clone());

    let timed = purlis_core::opening::timed(|| {
        super::pressed_in(
            &project,
            4,
            "o/r",
            12,
            HEAD,
            Seen::Protects,
            &project.holds.every()[0].digest(),
            &backend_of,
        )
    });

    assert_eq!(timed.out, Ok(None));
    let steps: Vec<&str> = timed.phases.iter().map(|step| step.name.as_str()).collect();
    assert_eq!(
        steps,
        [
            "reading the request again",
            "reading where it stands",
            "landing it",
        ],
        "the merge commit, which only the chat needs, is read after (#11020)"
    );
}
