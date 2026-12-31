// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A held request is landed by the act it asked for, and no other** (#7543). A chat's merge
//! or enqueue each raises one ask that carries the act. The person's press performs that act,
//! pinned to the head the ask read: a merge merges, an enqueue puts the request in the merge
//! queue and never merges it. (Auto-merge is not held: it would merge any head pushed later,
//! unseen.) A head that moved retires the ask for one at the new head, which keeps the act. A
//! forge that cannot do the act refuses it with a reason, the ask waits, and nothing else is
//! done in its place. The act is part of what a press is bound to ([`Facts::digest`]).

use std::sync::{Arc, Mutex};

use purlis_core::forge::backend::Caller;
use purlis_core::forge::recorded::Recorded;
use purlis_core::forge::{Forge as ForgeOf, Kind};
use purlis_core::harness::asks::{Admitted, Answerer};
use purlis_core::mergehold::{
    At, ByForge, Facts, Holds, LandAs, MergeForge, MergeKey, Merged, NotMerged, Raised, Refreshed,
    Reread, Ruleset, Seen,
};
use serde_json::json;

const HEAD: &str = "0123456789abcdef0123456789abcdef01234567";
const MOVED: &str = "89abcdef0123456789abcdef0123456789abcdef";

fn key_at(head: &str) -> MergeKey {
    MergeKey {
        repo: "o/r".try_into().unwrap(),
        number: 7,
        head: head.try_into().unwrap(),
        base: "main".try_into().unwrap(),
    }
}

fn facts() -> Facts {
    Facts {
        title: "Add the parser".to_owned(),
        author: "octo".to_owned(),
        checks: purlis_core::forge::checks::Checks {
            total: Some(1),
            ci: purlis_core::forge::checks::Ci::Passed,
            why: None,
            failed: Vec::new(),
            each: Vec::new(),
        },
        ruleset: Ruleset::None,
        gaps: String::new(),
        approved_by: None,
        squash: false,
        read_at: 40,
        required: purlis_core::forge::checks::Required::Unnamed,
        reviews_read: true,
        skips_checks: None,
    }
}

fn the_window() -> Answerer {
    Answerer::admitted(Admitted::LocalUi).expect("the window answers")
}

/// Which backend call a press made, and at which head.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Called {
    Merge(String),
    Enqueue(String),
}

/// A forge that records the act each call performs; `refuses` makes the enqueue fail as a repo
/// with no queue would.
#[derive(Default)]
struct Forge {
    calls: Mutex<Vec<Called>>,
    refuses: Option<&'static str>,
}

impl MergeForge for Forge {
    fn at(&self, _: &MergeKey) -> Result<At, String> {
        Ok(At {
            base: "main".try_into().unwrap(),
            squash: false,
            conflicts: false,
        })
    }

    fn merge_at(&self, key: &MergeKey, _: bool) -> Result<Merged, String> {
        self.calls
            .lock()
            .unwrap()
            .push(Called::Merge(key.head.as_str().to_owned()));
        Ok(Merged::Now)
    }

    fn enqueue_at(&self, key: &MergeKey, _: bool) -> Result<Merged, String> {
        if let Some(why) = self.refuses {
            return Err(why.to_owned());
        }
        self.calls
            .lock()
            .unwrap()
            .push(Called::Enqueue(key.head.as_str().to_owned()));
        Ok(Merged::Queued { position: None })
    }
}

/// A forge that implements only a merge, as a backend with no queue would.
struct MergeOnly(Mutex<u32>);

impl MergeForge for MergeOnly {
    fn at(&self, _: &MergeKey) -> Result<At, String> {
        Ok(At {
            base: "main".try_into().unwrap(),
            squash: false,
            conflicts: false,
        })
    }

    fn merge_at(&self, _: &MergeKey, _: bool) -> Result<Merged, String> {
        *self.0.lock().unwrap() += 1;
        Ok(Merged::Now)
    }
}

fn raised_as(holds: &Holds, act: LandAs, head: &str) {
    assert_eq!(
        holds.raise_as(4, key_at(head), facts(), act, 1_000),
        Raised::New
    );
}

fn asked_once_more(holds: &Holds, key: &MergeKey) {
    holds
        .refresh(4, key, key.clone(), facts(), Reread::AsksOnceMore)
        .expect("asked once more");
}

#[test]
fn each_act_is_performed_by_its_own_call_pinned_to_the_head_the_ask_read() {
    purlis_core::unsteered!();
    for (act, called) in [
        (LandAs::Merge, Called::Merge(HEAD.to_owned())),
        (LandAs::Enqueue, Called::Enqueue(HEAD.to_owned())),
    ] {
        let holds = Holds::default();
        raised_as(&holds, act, HEAD);
        assert_eq!(holds.every()[0].act, act, "{act:?}: the ask names it");
        asked_once_more(&holds, &key_at(HEAD));
        let forge = Forge::default();
        holds
            .press(4, &key_at(HEAD), Seen::None, the_window(), &forge)
            .unwrap_or_else(|why| panic!("{act:?}: {why}"));
        assert_eq!(
            *forge.calls.lock().unwrap(),
            [called],
            "{act:?}: only its own call"
        );
        assert!(holds.every().is_empty(), "{act:?}: answered");
    }
}

#[test]
fn an_enqueue_the_forge_refuses_is_never_a_merge_and_its_ask_waits() {
    purlis_core::unsteered!();
    let holds = Holds::default();
    raised_as(&holds, LandAs::Enqueue, HEAD);
    asked_once_more(&holds, &key_at(HEAD));
    let forge = Forge {
        refuses: Some("o/r has no merge queue"),
        ..Forge::default()
    };
    assert_eq!(
        holds.press(4, &key_at(HEAD), Seen::None, the_window(), &forge),
        Err(NotMerged::Forge("o/r has no merge queue".to_owned()))
    );
    assert!(
        forge.calls.lock().unwrap().is_empty(),
        "no merge in its place"
    );
    assert_eq!(
        holds.every()[0].act,
        LandAs::Enqueue,
        "still waiting, still an enqueue"
    );
}

#[test]
fn an_enqueue_on_a_forge_that_has_no_queue_is_refused_and_merges_nothing() {
    purlis_core::unsteered!();
    let holds = Holds::default();
    raised_as(&holds, LandAs::Enqueue, HEAD);
    asked_once_more(&holds, &key_at(HEAD));
    let forge = MergeOnly(Mutex::new(0));
    let pressed = holds.press(4, &key_at(HEAD), Seen::None, the_window(), &forge);
    assert!(matches!(pressed, Err(NotMerged::Forge(_))), "{pressed:?}");
    assert_eq!(*forge.0.lock().unwrap(), 0, "never merged");
    assert_eq!(holds.every().len(), 1, "the ask waits");
}

#[test]
fn a_moved_head_retires_the_ask_and_the_one_at_the_new_head_keeps_the_act() {
    purlis_core::unsteered!();
    for act in [LandAs::Merge, LandAs::Enqueue] {
        let holds = Holds::default();
        raised_as(&holds, act, HEAD);
        asked_once_more(&holds, &key_at(HEAD));
        assert_eq!(
            holds.refresh(4, &key_at(HEAD), key_at(MOVED), facts(), Reread::Watches),
            Ok(Refreshed::Moved)
        );
        let forge = Forge::default();
        assert_eq!(
            holds.press(4, &key_at(HEAD), Seen::None, the_window(), &forge),
            Err(NotMerged::NotHeld),
            "{act:?}: the old head's ask is gone"
        );
        let now = holds.every();
        assert_eq!(
            (now.len(), now[0].act, now[0].asked),
            (1, act, false),
            "{act:?}"
        );
        assert_eq!(
            holds.press(4, &key_at(MOVED), Seen::None, the_window(), &forge),
            Err(NotMerged::NotAsked),
            "{act:?}: the person is asked again first"
        );
        assert!(
            forge.calls.lock().unwrap().is_empty(),
            "{act:?}: nothing was done"
        );
    }
}

#[test]
fn a_try_again_for_another_act_at_the_same_head_asks_the_person_once_more() {
    purlis_core::unsteered!();
    let holds = Holds::default();
    raised_as(&holds, LandAs::Merge, HEAD);
    asked_once_more(&holds, &key_at(HEAD));
    assert_eq!(
        holds.raise_as(4, key_at(HEAD), facts(), LandAs::Enqueue, 2_000),
        Raised::Already
    );
    assert_eq!(holds.every().len(), 1, "still the one ask");
    let forge = Forge::default();
    assert_eq!(
        holds.press(4, &key_at(HEAD), Seen::None, the_window(), &forge),
        Err(NotMerged::NotAsked),
        "what the person was asked is not what a press would do"
    );
    asked_once_more(&holds, &key_at(HEAD));
    holds
        .press(4, &key_at(HEAD), Seen::None, the_window(), &forge)
        .expect("pressed");
    assert_eq!(
        *forge.calls.lock().unwrap(),
        [Called::Enqueue(HEAD.to_owned())],
        "the newest act, and no merge"
    );
}

/// What a press is bound to includes the act: a press made with the digest of a row that showed
/// another act is refused as changed, even though no other fact moved.
#[test]
fn a_press_made_against_a_row_showing_another_act_is_refused_as_changed() {
    purlis_core::unsteered!();
    let holds = Holds::default();
    raised_as(&holds, LandAs::Enqueue, HEAD);
    asked_once_more(&holds, &key_at(HEAD));
    let old = facts().digest(LandAs::Enqueue);
    assert_ne!(
        old,
        facts().digest(LandAs::Merge),
        "the act is in the digest"
    );
    assert!(holds.shows(4, &key_at(HEAD), &old));
    // The chat tries again, as a merge: the one ask is now for a merge and asks once more.
    assert_eq!(
        holds.raise_as(4, key_at(HEAD), facts(), LandAs::Merge, 2_000),
        Raised::Already
    );
    asked_once_more(&holds, &key_at(HEAD));
    assert!(
        !holds.shows(4, &key_at(HEAD), &old),
        "the old digest is of an enqueue"
    );
    assert!(holds.shows(4, &key_at(HEAD), &facts().digest(LandAs::Merge)));
}

/// Through the real GitHub backend over a recorded transport: an enqueue of a repo whose branch
/// has no merge queue is refused after the one read of how it lands, and no merge call is made.
#[test]
fn an_enqueue_through_the_github_backend_on_a_repo_with_no_queue_makes_no_merge_call() {
    purlis_core::unsteered!();
    let at = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/forge_contract/github/lands_through_queue.json");
    let mut exchanges = serde_json::from_str::<serde_json::Value>(
        &std::fs::read_to_string(at).unwrap(),
    )
    .unwrap()["exchanges"]
        .as_array()
        .unwrap()
        .clone();
    exchanges[0]["reply"]["out"] = json!(
        json!({"data": {"repository": {"pullRequest": {"id": "PR_kwDOAbc",
               "isMergeQueueEnabled": false}}}})
        .to_string()
    );
    let text = json!({"source": "the forge contract's recordings", "exchanges": exchanges});
    let transport = Arc::new(Recorded::parse(&text.to_string()).unwrap());
    let backend = ForgeOf::default_of(Kind::GitHub).backend_over(transport.clone());
    let forge = ByForge {
        backend: backend.as_ref(),
        caller: Caller::window(),
        path: "acme/api".to_owned(),
    };
    let key = MergeKey {
        repo: "acme/api".try_into().unwrap(),
        number: 12,
        ..key_at(HEAD)
    };
    let refused = forge.enqueue_at(&key, false);
    let Err(why) = refused else {
        panic!("an enqueue with no queue was done: {refused:?}");
    };
    assert!(why.contains("no merge queue"), "{why}");
    assert!(why.contains("not merged"), "{why}");
    assert!(
        transport.unspent().is_empty(),
        "the one read was all it asked"
    );
}

/// The recorded enqueue, read as the press asks it: how the request lands (once, by the press)
/// and then the enqueue's own read of its node id, so the probe is recorded twice; and the read
/// of its base just before the enqueue (#9444), into `main` as the ask was.
fn recorded_enqueue() -> Arc<Recorded> {
    let at = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/forge_contract/github/enqueue_at.json");
    let mut exchanges = serde_json::from_str::<serde_json::Value>(
        &std::fs::read_to_string(at).unwrap(),
    )
    .unwrap()["exchanges"]
        .as_array()
        .unwrap()
        .clone();
    exchanges.insert(0, exchanges[0].clone());
    exchanges.push(json!({
        "call": {"endpoint": {"rest": {"method": null, "path": "repos/acme/api/pulls/12"}},
                 "fields": []},
        "reply": {"code": 0, "err": "", "out": json!({
            "number": 12, "title": "Add the parser", "user": {"login": "octo"},
            "head": {"sha": "6dcb09b5b57875f334f61aebed695e2e4193db5e"},
            "base": {"ref": "main", "repo": {"allow_merge_commit": true}}}).to_string()}
    }));
    let text =
        json!({"source": "the forge contract's recording of enqueue_at", "exchanges": exchanges});
    Arc::new(Recorded::parse(&text.to_string()).unwrap())
}

/// Through the real GitHub backend over the recorded enqueue: the press of an enqueue puts the
/// request in the queue with `expectedHeadOid` set to the head the ask read. The recording is
/// replayed only for a call that matches it field for field, so a call without that head, or at
/// another, would find no exchange and fail.
#[test]
fn an_enqueue_through_the_github_backend_sends_the_head_the_ask_read() {
    purlis_core::unsteered!();
    const ASKED_AT: &str = "6dcb09b5b57875f334f61aebed695e2e4193db5e";
    let key = MergeKey {
        repo: "acme/api".try_into().unwrap(),
        number: 12,
        ..key_at(ASKED_AT)
    };
    let enqueue = |key: &MergeKey| {
        let transport = recorded_enqueue();
        let backend = ForgeOf::default_of(Kind::GitHub).backend_over(transport.clone());
        let forge = ByForge {
            backend: backend.as_ref(),
            caller: Caller::window(),
            path: "acme/api".to_owned(),
        };
        (forge.enqueue_at(key, false), transport.unspent())
    };
    let (queued, unspent) = enqueue(&key);
    assert_eq!(queued, Ok(Merged::Queued { position: Some(1) }));
    assert!(unspent.is_empty(), "every exchange was asked: {unspent:?}");
    // At another head the same press finds no recorded exchange: the head is in the call.
    let other = MergeKey {
        head: HEAD.try_into().unwrap(),
        ..key
    };
    let (queued, _) = enqueue(&other);
    assert!(queued.is_err(), "{queued:?}");
}

/// A forge whose enqueue blocks until the test lets it go, then refuses in the forge's words.
struct Blocks {
    entered: Mutex<std::sync::mpsc::Sender<()>>,
    release: Mutex<std::sync::mpsc::Receiver<()>>,
}

impl MergeForge for Blocks {
    fn at(&self, _: &MergeKey) -> Result<At, String> {
        Ok(At {
            base: "main".try_into().unwrap(),
            squash: false,
            conflicts: false,
        })
    }

    fn merge_at(&self, _: &MergeKey, _: bool) -> Result<Merged, String> {
        Err("an enqueue never merges".to_owned())
    }

    fn enqueue_at(&self, _: &MergeKey, _: bool) -> Result<Merged, String> {
        self.entered.lock().unwrap().send(()).unwrap();
        self.release.lock().unwrap().recv().unwrap();
        Err("o/r has no merge queue".to_owned())
    }
}

/// #9023: a second press while the first is still at the forge answered "not waiting any more"
/// and the list dropped the row; the first press's refusal never reached the person.
#[test]
fn a_second_press_while_the_first_is_running_is_told_so_and_the_first_press_refusal_is_returned() {
    purlis_core::unsteered!();
    let holds = Holds::default();
    raised_as(&holds, LandAs::Enqueue, HEAD);
    asked_once_more(&holds, &key_at(HEAD));
    let (entered, entered_rx) = std::sync::mpsc::channel();
    let (release_tx, release) = std::sync::mpsc::channel();
    let forge = Blocks {
        entered: Mutex::new(entered),
        release: Mutex::new(release),
    };

    let first = std::thread::scope(|scope| {
        let first = scope.spawn(|| holds.press(4, &key_at(HEAD), Seen::None, the_window(), &forge));
        entered_rx
            .recv()
            .expect("the first press reached the forge");

        let second = holds.press(4, &key_at(HEAD), Seen::None, the_window(), &forge);
        let meanwhile = holds.every();
        // Let the first press go before asserting, so a red run fails rather than hangs.
        release_tx.send(()).unwrap();
        assert_eq!(
            second,
            Err(NotMerged::Performing(LandAs::Enqueue)),
            "the second press says the first is running, never NotHeld"
        );
        assert_eq!(meanwhile.len(), 1, "the ask stays listed meanwhile");
        assert!(
            meanwhile[0].performing.is_some(),
            "and is shown as in progress"
        );
        first.join().unwrap()
    });

    assert_eq!(
        first,
        Err(NotMerged::Forge("o/r has no merge queue".to_owned())),
        "the first press's own refusal is returned"
    );
    let now = holds.every();
    assert_eq!(now.len(), 1, "exactly one ask is held after the refusal");
    assert!(now[0].performing.is_none(), "and it is pressable again");
}

/// A forge whose enqueue panics.
struct Panics;

impl MergeForge for Panics {
    fn at(&self, _: &MergeKey) -> Result<At, String> {
        Ok(At {
            base: "main".try_into().unwrap(),
            squash: false,
            conflicts: false,
        })
    }

    fn merge_at(&self, _: &MergeKey, _: bool) -> Result<Merged, String> {
        Err("an enqueue never merges".to_owned())
    }

    fn enqueue_at(&self, _: &MergeKey, _: bool) -> Result<Merged, String> {
        panic!("the forge call panicked");
    }
}

/// A panic in the forge call must not leave the ask performing for good.
#[test]
fn a_panic_in_the_forge_call_leaves_the_ask_pressable_and_dismissable() {
    purlis_core::unsteered!();
    let holds = Holds::default();
    raised_as(&holds, LandAs::Enqueue, HEAD);
    asked_once_more(&holds, &key_at(HEAD));
    let pressed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        holds.press(4, &key_at(HEAD), Seen::None, the_window(), &Panics)
    }));
    assert!(pressed.is_err(), "the panic propagates");
    let now = holds.every();
    assert_eq!(now.len(), 1, "the ask is still listed");
    assert!(now[0].performing.is_none(), "and is not stuck performing");
    let again = holds.press(4, &key_at(HEAD), Seen::None, the_window(), &Blocked);
    assert_ne!(
        again,
        Err(NotMerged::Performing(LandAs::Enqueue)),
        "it can be pressed again"
    );
}

/// A forge that refuses at once.
struct Blocked;

impl MergeForge for Blocked {
    fn at(&self, _: &MergeKey) -> Result<At, String> {
        Ok(At {
            base: "main".try_into().unwrap(),
            squash: false,
            conflicts: false,
        })
    }

    fn merge_at(&self, _: &MergeKey, _: bool) -> Result<Merged, String> {
        Err("no".to_owned())
    }

    fn enqueue_at(&self, _: &MergeKey, _: bool) -> Result<Merged, String> {
        Err("no".to_owned())
    }
}

/// Runs `during` while a press of the enqueue ask for [`HEAD`] is at the forge, then lets the
/// press fail, and returns what the press answered and what is listed afterwards.
fn failing_press_with(
    holds: &Holds,
    during: impl FnOnce(&Holds),
) -> (Result<(), NotMerged>, usize) {
    let (entered, entered_rx) = std::sync::mpsc::channel();
    let (release_tx, release) = std::sync::mpsc::channel();
    let forge = Blocks {
        entered: Mutex::new(entered),
        release: Mutex::new(release),
    };
    let first = std::thread::scope(|scope| {
        let first = scope.spawn(|| holds.press(4, &key_at(HEAD), Seen::None, the_window(), &forge));
        entered_rx.recv().expect("the press reached the forge");
        during(holds);
        release_tx.send(()).unwrap();
        first.join().unwrap()
    });
    (first.map(|_| ()), holds.every().len())
}

/// The chat closes while its press is at the forge: the refusal does not bring the ask back.
#[test]
fn a_chat_that_closes_mid_press_gets_no_ask_back_when_the_press_fails() {
    purlis_core::unsteered!();
    let holds = Holds::default();
    raised_as(&holds, LandAs::Enqueue, HEAD);
    asked_once_more(&holds, &key_at(HEAD));
    let (first, listed) = failing_press_with(&holds, |holds| holds.forget(4));
    assert!(matches!(first, Err(NotMerged::Forge(_))), "{first:?}");
    assert_eq!(listed, 0, "no row came back");
}

/// A pinned ask whose head moves mid-press is not retired while its press is at the forge (#9949):
/// the press answers it alone, and the read after the refused press retires it.
#[test]
fn a_pinned_ask_whose_head_moves_mid_press_is_retired_after_its_refused_press_not_during_it() {
    purlis_core::unsteered!();
    let holds = Holds::default();
    assert_eq!(
        holds.raise_pinned(
            4,
            key_at(HEAD),
            facts(),
            LandAs::Enqueue,
            HEAD.try_into().ok(),
            1_000
        ),
        Raised::New
    );
    asked_once_more(&holds, &key_at(HEAD));
    let mut during = None;
    let (first, listed) = failing_press_with(&holds, |holds| {
        during = Some(holds.refresh(4, &key_at(HEAD), key_at(MOVED), facts(), Reread::Watches));
    });
    assert_eq!(
        during,
        Some(Err(NotMerged::Performing(LandAs::Enqueue))),
        "the read is refused while the press is at the forge"
    );
    assert!(matches!(first, Err(NotMerged::Forge(_))), "{first:?}");
    assert_eq!(listed, 1, "the ask waits again, answered once by its press");
    assert_eq!(
        holds.refresh(4, &key_at(HEAD), key_at(MOVED), facts(), Reread::Watches),
        Ok(Refreshed::Retired),
        "and the read after the press retires it"
    );
    assert!(holds.every().is_empty(), "no row is left");
}

/// The watch leaves a performing row alone: a request the forge shows landed is not settled
/// (and the row not removed) while its own press is at the forge.
#[test]
fn the_watch_skips_a_row_whose_press_is_at_the_forge() {
    purlis_core::unsteered!();
    let holds = Holds::default();
    raised_as(&holds, LandAs::Enqueue, HEAD);
    asked_once_more(&holds, &key_at(HEAD));
    let mut watched = None;
    let (first, listed) = failing_press_with(&holds, |holds| {
        watched = Some(holds.watch(
            &|_, _| Some(purlis_core::forge::pr::Landing::Merged),
            &|_, _| panic!("a performing row is not read"),
        ));
    });
    assert_eq!(watched, Some(Vec::new()), "the watch said nothing of it");
    assert!(matches!(first, Err(NotMerged::Forge(_))), "{first:?}");
    assert_eq!(listed, 1, "the ask waits again");
}

/// Don't merge on an ask whose press is at the forge says so, never "not waiting any more".
#[test]
fn dont_merge_on_a_performing_ask_says_the_press_is_still_running() {
    purlis_core::unsteered!();
    let holds = Holds::default();
    raised_as(&holds, LandAs::Enqueue, HEAD);
    asked_once_more(&holds, &key_at(HEAD));
    let mut dismissed = None;
    let (_, listed) = failing_press_with(&holds, |holds| {
        dismissed = Some(holds.dont_merge(4, &key_at(HEAD), the_window()));
    });
    assert_eq!(
        dismissed,
        Some(Err(NotMerged::PerformingNotPutAway(LandAs::Enqueue)))
    );
    assert_eq!(listed, 1, "the ask still waits");
    assert_eq!(
        holds.dont_merge(4, &key_at(HEAD), the_window()),
        Ok(()),
        "and is dismissed once the press is over"
    );
    assert_eq!(
        holds.dont_merge(4, &key_at(HEAD), the_window()),
        Err(NotMerged::NotHeld)
    );
}

/// A forge whose enqueue blocks until the test lets it go, then queues it.
struct BlocksThenQueues {
    entered: Mutex<std::sync::mpsc::Sender<()>>,
    release: Mutex<std::sync::mpsc::Receiver<()>>,
}

impl MergeForge for BlocksThenQueues {
    fn at(&self, _: &MergeKey) -> Result<At, String> {
        Ok(At {
            base: "main".try_into().unwrap(),
            squash: false,
            conflicts: false,
        })
    }

    fn merge_at(&self, _: &MergeKey, _: bool) -> Result<Merged, String> {
        Err("an enqueue never merges".to_owned())
    }

    fn enqueue_at(&self, _: &MergeKey, _: bool) -> Result<Merged, String> {
        self.entered.lock().unwrap().send(()).unwrap();
        self.release.lock().unwrap().recv().unwrap();
        Ok(Merged::Queued { position: None })
    }
}

/// A press of chat 4's ask on a thread of its own, held at the forge until `release` is sent.
/// Returns once it is there.
fn press_held_at_the_forge(
    holds: &Arc<Holds>,
) -> (
    std::sync::mpsc::Sender<()>,
    std::thread::JoinHandle<Result<(), NotMerged>>,
) {
    let (entered, entered_rx) = std::sync::mpsc::channel();
    let (release_tx, release) = std::sync::mpsc::channel();
    let holds = holds.clone();
    let press = std::thread::spawn(move || {
        let forge = BlocksThenQueues {
            entered: Mutex::new(entered),
            release: Mutex::new(release),
        };
        holds
            .press(4, &key_at(HEAD), Seen::None, the_window(), &forge)
            .map(|_| ())
    });
    entered_rx.recv().expect("the press reached the forge");
    (release_tx, press)
}

/// #9156: the watch took its list before the press started, and reads the request queued while
/// the press is still at the forge. The row is the press's to answer, so the watch leaves it.
#[test]
fn a_press_that_starts_after_the_watch_looked_is_not_settled_by_the_watch() {
    purlis_core::unsteered!();
    for landing in [
        purlis_core::forge::pr::Landing::Queued,
        purlis_core::forge::pr::Landing::Merged,
    ] {
        let holds = Arc::new(Holds::default());
        raised_as(&holds, LandAs::Enqueue, HEAD);
        asked_once_more(&holds, &key_at(HEAD));
        let pressing = Mutex::new(None);
        let watched = holds.watch(
            &|_, _| {
                *pressing.lock().unwrap() = Some(press_held_at_the_forge(&holds));
                Some(landing)
            },
            &|_, _| None,
        );
        let listed = holds.every().len();
        let (release, press) = pressing.into_inner().unwrap().expect("pressed");
        release.send(()).unwrap();
        assert_eq!(press.join().unwrap(), Ok(()), "{landing:?}");
        assert_eq!(watched, Vec::new(), "{landing:?}: the watch said nothing");
        assert_eq!(listed, 1, "{landing:?}: the row stayed the press's");
    }
}

/// #9156: while one press is at the forge, its ask goes, is raised again at the same key and is
/// pressed again. The first press coming back must not mark the second one's row as over.
#[test]
fn a_press_coming_back_leaves_a_later_press_of_the_same_key_marked() {
    purlis_core::unsteered!();
    let holds = Arc::new(Holds::default());
    raised_as(&holds, LandAs::Enqueue, HEAD);
    asked_once_more(&holds, &key_at(HEAD));
    let (release_first, first) = press_held_at_the_forge(&holds);
    // The chat's try again at another head retires it, and one more at the first head raises it
    // again (a chat that closes no longer takes a pressing ask away: #9463).
    raised_as(&holds, LandAs::Enqueue, MOVED);
    raised_as(&holds, LandAs::Enqueue, HEAD);
    asked_once_more(&holds, &key_at(HEAD));
    // The second press fails fast if it is let through, so it is held on a thread too.
    let (release_second, second) = press_held_at_the_forge(&holds);
    // The first press fails: its refusal clears only its own mark.
    drop(release_first);
    assert!(first.join().is_err(), "the first press ended");
    let dismissed = holds.dont_merge(4, &key_at(HEAD), the_window());
    release_second.send(()).unwrap();
    assert_eq!(second.join().unwrap(), Ok(()));
    assert!(
        dismissed.is_err(),
        "the second press is still at the forge: {dismissed:?}"
    );
}

/// #9156: the sentence names the press that is running, and what was pressed against it.
#[test]
fn a_press_against_a_running_one_names_both_acts() {
    purlis_core::unsteered!();
    for (act, named) in [(LandAs::Merge, "Merge"), (LandAs::Enqueue, "Enqueue")] {
        let holds = Holds::default();
        raised_as(&holds, act, HEAD);
        asked_once_more(&holds, &key_at(HEAD));
        let said = Mutex::new(Vec::new());
        // The press asks the forge where the request is while it is marked as running.
        struct During<'a>(&'a Holds, &'a Mutex<Vec<String>>);
        impl MergeForge for During<'_> {
            fn at(&self, key: &MergeKey) -> Result<At, String> {
                let again = self
                    .0
                    .press(4, key, Seen::None, the_window(), &Forge::default());
                let dont = self.0.dont_merge(4, key, the_window());
                let mut said = self.1.lock().unwrap();
                said.push(again.map_or_else(|why| why.to_string(), |_| "pressed".to_owned()));
                said.push(dont.map_or_else(|why| why.to_string(), |()| "put away".to_owned()));
                Err("enough".to_owned())
            }

            fn merge_at(&self, _: &MergeKey, _: bool) -> Result<Merged, String> {
                Err("never reached".to_owned())
            }
        }
        let _ = holds.press(
            4,
            &key_at(HEAD),
            Seen::None,
            the_window(),
            &During(&holds, &said),
        );
        let said = said.into_inner().unwrap();
        let running = format!("an earlier press of {named} on this ask is still being performed");
        assert_eq!(
            said,
            [
                format!(
                    "{running}, so nothing more was done. Wait for its answer, which shows here"
                ),
                format!(
                    "{running}, so Don't merge did not put it away. Wait for its answer, which \
                     shows here"
                ),
            ],
            "{act:?}"
        );
    }
}

/// #9463: a chat that ends while a press of its ask is at the forge leaves the ask listed until
/// the press returns, so whatever asks whether a merge ask waits on the request (the forge
/// route's refusal of a retarget) still sees it for the whole press. The press's return takes
/// it away, whatever it answers, and a later ask of another chat is left as it is.
#[test]
fn a_pressing_ask_stays_listed_until_its_press_returns_though_its_chat_ends() {
    purlis_core::unsteered!();
    for released in [true, false] {
        let holds = Arc::new(Holds::default());
        raised_as(&holds, LandAs::Enqueue, HEAD);
        asked_once_more(&holds, &key_at(HEAD));
        holds.raise_as(5, key_at(MOVED), facts(), LandAs::Merge, 1_000);
        let (release, press) = press_held_at_the_forge(&holds);

        holds.forget(4);

        let sessions = |holds: &Holds| {
            holds
                .every()
                .iter()
                .map(|one| one.session)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            sessions(&holds),
            vec![4, 5],
            "released {released}: the pressing ask is still listed"
        );
        if released {
            release.send(()).unwrap();
            assert_eq!(press.join().unwrap(), Ok(()));
        } else {
            drop(release);
            assert!(press.join().is_err(), "the press ended with no answer");
        }
        assert_eq!(
            sessions(&holds),
            vec![5],
            "released {released}: its press returned, so its closed chat's ask went"
        );
    }
}
