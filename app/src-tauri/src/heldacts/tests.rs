// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The app's half of the held acts: what the window is shown, the two presses, and Don't, against a
//! forge that stands in for the person's and records what it was asked to do.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use purlis_core::forge::Kind;
use purlis_core::forge::proxy::ChatId;
use purlis_core::heldact::{
    Asked, Forked, HeldContext, HeldForge, OwnedWorld, Recorded, Requested, TagName, Trees,
    Unavailable, WorkflowCredential,
};
use purlis_core::mergehold::{Base, HeadSha, Repo, Request};
use purlis_core::secrets::keyring::Secret;

use super::{HeldActState, HeldPress, Protecting};

fn sha(c: char) -> HeadSha {
    HeadSha::try_from(c.to_string().repeat(40)).unwrap()
}

#[derive(Default)]
struct Forge {
    log: Mutex<Vec<String>>,
}

impl HeldForge for Forge {
    fn kind(&self) -> Kind {
        Kind::GitHub
    }
    fn host(&self) -> String {
        "github.com".to_owned()
    }
    fn rev_commit(&self, _: &Repo, _: &str) -> Result<HeadSha, String> {
        Ok(sha('2'))
    }
    fn default_branch(&self, _: &Repo) -> Result<(Base, HeadSha), String> {
        Ok((Base::try_from("main").unwrap(), sha('1')))
    }
    fn branch_tip(&self, _: &Repo, _: &Base) -> Result<Option<HeadSha>, String> {
        Ok(None)
    }
    fn on_branch(&self, _: &Repo, _: &Base, _: &HeadSha) -> Result<bool, String> {
        Ok(false)
    }
    fn tag_at(&self, _: &Repo, name: &TagName) -> Result<Option<HeadSha>, String> {
        let made = self
            .log
            .lock()
            .unwrap()
            .iter()
            .any(|l| l.contains(name.as_str()));
        Ok(made.then(|| sha('2')))
    }
    fn ci_config_path(&self, _: &Repo) -> Result<Option<String>, String> {
        Ok(None)
    }
    fn source_id(&self, _: &Repo) -> Result<String, String> {
        Ok("id-1".to_owned())
    }
    fn account(&self) -> Result<String, String> {
        Ok("aaron".to_owned())
    }
    fn may_fork(&self, _: &Repo) -> Result<bool, String> {
        Ok(true)
    }
    fn create_tag(&self, repo: &Repo, name: &TagName, at: &HeadSha) -> Result<(), String> {
        self.log.lock().unwrap().push(format!(
            "tag {} {} {}",
            repo.as_str(),
            name.as_str(),
            at.as_str()
        ));
        Ok(())
    }
    fn create_release(
        &self,
        _: &Repo,
        _: &TagName,
        _: &str,
        _: &str,
        _: bool,
        _: bool,
    ) -> Result<(), String> {
        Ok(())
    }
    fn make_fork(&self, source: &Repo, _: &str) -> Result<Forked, String> {
        self.log
            .lock()
            .unwrap()
            .push(format!("fork {}", source.as_str()));
        Ok(Forked {
            path: "aaron/app".to_owned(),
            id: "9".to_owned(),
        })
    }
    fn push_tip(
        &self,
        _: &Repo,
        _: &Base,
        _: &HeadSha,
        _: &HeadSha,
        _: bool,
        _: Option<&Secret>,
    ) -> Result<HeadSha, purlis_core::heldact::PushError> {
        Ok(HeadSha::try_from("e".repeat(40)).unwrap())
    }
}

struct NoTrees;
impl Trees for NoTrees {
    fn changed(&self, _: &HeadSha, _: &HeadSha) -> Result<Vec<String>, String> {
        Err("no clone".to_owned())
    }
    fn patch(&self, _: &HeadSha, _: &HeadSha, _: &[String]) -> Result<String, String> {
        Err("no clone".to_owned())
    }
}

struct NoSecond;
impl WorkflowCredential for NoSecond {
    fn available(&self, _: &str) -> Result<(), Unavailable> {
        Err(Unavailable("not made".to_owned()))
    }
    fn secret(&self, _: &str) -> Result<Secret, Unavailable> {
        Err(Unavailable("not made".to_owned()))
    }
}

struct Rec;
impl Recorded for Rec {
    fn resolve(&self, _: Kind, id: &str) -> Option<Repo> {
        Repo::try_from(id).ok()
    }
    fn holds(&self, _: &Repo) -> bool {
        true
    }
}

struct Context {
    forge: Arc<Forge>,
    /// The clock the asks are stamped and expired by.
    now: Arc<AtomicU64>,
}

impl HeldContext for Context {
    fn session(&self, _: &ChatId) -> Option<u32> {
        Some(4)
    }
    fn attended(&self) -> bool {
        true
    }
    fn now(&self) -> u64 {
        self.now.load(Ordering::Relaxed)
    }
    fn world(&self, _: u32, _: &Repo) -> Result<OwnedWorld, String> {
        Ok(OwnedWorld {
            forge: self.forge.clone(),
            trees: Arc::new(NoTrees),
            workflow: Arc::new(NoSecond),
            recorded: Arc::new(Rec),
        })
    }
    fn merge(&self, _: &ChatId, _: &Request) -> String {
        String::new()
    }
}

/// The person's window, which shows every ask.
struct Shown;

impl purlis_core::heldact::AsksWindow for Shown {
    fn raised(&self, _: u32, _: u64) -> Result<(), String> {
        Ok(())
    }
}

fn state() -> (HeldActState, Arc<Forge>) {
    let (state, forge, _) = state_with_clock();
    (state, forge)
}

/// [`state`], with the clock its context reads, at 50.
fn state_with_clock() -> (HeldActState, Arc<Forge>, Arc<AtomicU64>) {
    let state = HeldActState::default();
    let forge = Arc::new(Forge::default());
    let now = Arc::new(AtomicU64::new(50));
    state.set_context(Arc::new(Context {
        forge: forge.clone(),
        now: now.clone(),
    }));
    (state, forge, now)
}

fn ask_for_a_tag(state: &HeldActState) {
    let sink = state.handoff(Arc::new(Shown)).unwrap();
    use purlis_core::forge::proxy::HeldSink;
    let said = sink.ask(
        &ChatId::new("chat-4"),
        &Requested::Tag {
            repo: Repo::try_from("acme/app").unwrap(),
            name: TagName::try_from("v1".to_owned()).unwrap(),
            rev: "feature".to_owned(),
        },
    );
    assert!(said.contains("Ask 1: tag v1 in acme/app."), "{said}");
}

#[test]
fn a_waiting_tag_is_listed_with_every_field_its_digest_covers() {
    let (state, _) = state();
    ask_for_a_tag(&state);
    let waiting = state.waiting();
    assert_eq!(waiting.len(), 1);
    let one = &waiting[0];
    assert_eq!((one.ask, one.session, one.kind.as_str()), (1, 4, "tag"));
    let rows: Vec<(&str, &str)> = one
        .rows
        .iter()
        .map(|r| (r.label.as_str(), r.value.as_str()))
        .collect();
    assert!(rows.contains(&("Tag", "v1")), "{rows:?}");
    assert!(rows.contains(&("Commit", sha('2').as_str())), "{rows:?}");
    assert!(
        rows.iter()
            .any(|(l, v)| *l == "On the default branch" && v.starts_with("No")),
        "{rows:?}"
    );
    assert!(!one.digest.is_empty());
}

#[test]
fn two_presses_make_exactly_the_tag_shown_and_the_first_makes_nothing() {
    let (state, forge) = state();
    ask_for_a_tag(&state);
    let digest = state.waiting()[0].digest.clone();
    let HeldPress::AsksOnceMore { shown, nonce } = state.press(1, &digest, None).unwrap() else {
        panic!("the first press asks once more");
    };
    assert_eq!(shown.digest, digest);
    assert!(forge.log.lock().unwrap().is_empty());
    // A double click of the first press performs nothing either.
    assert!(matches!(
        state.press(1, &digest, None),
        Ok(HeldPress::AsksOnceMore { .. })
    ));
    assert!(forge.log.lock().unwrap().is_empty());
    let HeldPress::Done { said } = state.press(1, &digest, Some(&nonce)).unwrap() else {
        panic!("the second press performs");
    };
    assert!(
        said.starts_with("Made the tag v1 at 222222222222"),
        "{said}"
    );
    assert_eq!(
        forge.log.lock().unwrap().as_slice(),
        [format!("tag acme/app v1 {}", sha('2').as_str())]
    );
    assert!(state.waiting().is_empty());
}

#[test]
fn a_press_of_a_row_that_is_not_the_one_drawn_does_nothing() {
    let (state, forge) = state();
    ask_for_a_tag(&state);
    let said = state.press(1, "not-the-digest", None).unwrap_err();
    assert!(said.contains("no longer shows what you pressed"), "{said}");
    assert!(forge.log.lock().unwrap().is_empty());
}

#[test]
fn a_second_press_naming_another_nonce_does_nothing() {
    let (state, forge) = state();
    ask_for_a_tag(&state);
    let digest = state.waiting()[0].digest.clone();
    state.press(1, &digest, None).unwrap();
    assert!(
        state
            .press(1, &digest, Some("a-nonce-nobody-gave"))
            .is_err()
    );
    assert!(forge.log.lock().unwrap().is_empty());
}

#[test]
fn dont_puts_the_ask_away_and_makes_nothing() {
    let (state, forge) = state();
    ask_for_a_tag(&state);
    assert_eq!(state.dont(1), Ok(true));
    assert_eq!(state.dont(1), Ok(false));
    assert!(state.waiting().is_empty());
    assert!(forge.log.lock().unwrap().is_empty());
}

#[test]
fn the_persons_dont_is_told_to_the_chat_that_asked() {
    let (state, _) = state();
    let told: Arc<Mutex<Vec<(u32, purlis_core::askoutcome::Outcome)>>> = Arc::default();
    let keep = told.clone();
    state.tell_endings_to(Arc::new(move |session, outcome| {
        keep.lock().unwrap().push((session, outcome));
    }));
    ask_for_a_tag(&state);
    assert!(told.lock().unwrap().is_empty(), "nothing ended yet");
    assert_eq!(state.dont(1), Ok(true));
    let told = told.lock().unwrap();
    let [(4, outcome)] = told.as_slice() else {
        panic!("told chat 4 once: {told:?}")
    };
    assert_eq!(
        outcome.answer,
        purlis_core::askoutcome::Answer::KeptBlocked { reason: None }
    );
    assert!(
        outcome
            .line()
            .contains("your held tag of `v1` in `acme/app` (Ask 1)"),
        "{}",
        outcome.line()
    );
}

#[test]
fn a_press_after_the_wait_ran_out_performs_nothing_and_the_chat_is_told_nobody_answered() {
    let (state, forge, now) = state_with_clock();
    let told: Arc<Mutex<Vec<(u32, purlis_core::askoutcome::Outcome)>>> = Arc::default();
    let keep = told.clone();
    state.tell_endings_to(Arc::new(move |session, outcome| {
        keep.lock().unwrap().push((session, outcome));
    }));
    ask_for_a_tag(&state);
    let digest = state.waiting()[0].digest.clone();
    let HeldPress::AsksOnceMore { nonce, .. } = state.press(1, &digest, None).unwrap() else {
        panic!("the first press asks once more");
    };
    // The wait runs out with the row still drawn: the window has not listed the asks since.
    now.fetch_add(purlis_core::heldact::MOST_WAIT, Ordering::Relaxed);
    let said = state.press(1, &digest, Some(&nonce)).unwrap_err();
    assert!(said.contains("not waiting"), "{said}");
    assert!(forge.log.lock().unwrap().is_empty(), "nothing was made");
    let told = told.lock().unwrap();
    let [(4, outcome)] = told.as_slice() else {
        panic!("told chat 4 once: {told:?}")
    };
    assert_eq!(outcome.answer, purlis_core::askoutcome::Answer::NotAnswered);
}

#[test]
fn a_press_without_the_projects_context_says_so_and_does_nothing() {
    let (state, _) = state();
    ask_for_a_tag(&state);
    let fresh = HeldActState::default();
    let said = fresh.press(1, "x", None).unwrap_err();
    assert!(
        said.contains("not waiting") || said.contains("not turned on"),
        "{said}"
    );
}

#[test]
fn a_closed_chat_leaves_none_of_its_asks() {
    let (state, _) = state();
    ask_for_a_tag(&state);
    state.forget(4);
    assert!(state.waiting().is_empty());
    let _ = Asked::TooMany;
}

#[test]
fn a_waiting_held_act_is_one_ask_in_the_registry_that_names_what_and_where_and_offers_no_answer_of_its_own()
 {
    let (state, _) = state();
    ask_for_a_tag(&state);

    let waiting = state.waiting();
    let listed = crate::asking::held_act(&waiting[0]);

    assert_eq!(listed.source, crate::asking::AskSource::HeldAct);
    assert_eq!((listed.session, listed.ask.as_str()), (4, "held-act:1"));
    assert_eq!(
        listed.answer,
        crate::asking::AnswerPath::HeldAct { ask: 1 },
        "its card presses it, as it drew it"
    );
    assert!(listed.options.is_empty(), "{:?}", listed.options);
    assert!(
        listed.says.contains("tag") && listed.says.contains("acme/app"),
        "{}",
        listed.says
    );
}

/// [`state_with_clock`] with chat 4's tag asked and the project's record kept in `dir`, the
/// launch's lost asks already told: the record names the ask.
fn recorded_ask(dir: &std::path::Path) -> (HeldActState, Arc<AtomicU64>) {
    std::fs::create_dir_all(purlis_core::plane::state_dir(dir)).unwrap();
    let (state, _, now) = state_with_clock();
    state.keep_record_in(Arc::new(crate::heldlost::Record::new(
        dir.to_path_buf(),
        Arc::new(|session| (session == 4).then(|| "chat-four".to_owned())),
    )));
    assert!(state.told_lost(|_| None).is_empty());
    ask_for_a_tag(&state);
    state.keep_record();
    assert!(
        crate::heldlost::path_of(dir).exists(),
        "the ask is recorded"
    );
    (state, now)
}

#[test]
fn an_ask_that_expires_as_the_asks_are_listed_leaves_the_record_so_no_restart_tells_it_lost() {
    let dir = tempfile::tempdir().unwrap();
    let (state, now) = recorded_ask(dir.path());
    now.fetch_add(purlis_core::heldact::MOST_WAIT, Ordering::Relaxed);
    assert!(state.waiting().is_empty(), "it expired");
    assert!(
        crate::heldlost::take(dir.path()).is_empty(),
        "its chat was told nobody answered, so a restart tells it nothing more"
    );
}

#[test]
fn an_ask_that_expires_at_a_press_leaves_the_record_though_the_press_goes_no_further() {
    let dir = tempfile::tempdir().unwrap();
    let (state, now) = recorded_ask(dir.path());
    let digest = state.waiting()[0].digest.clone();
    now.fetch_add(purlis_core::heldact::MOST_WAIT, Ordering::Relaxed);
    assert!(state.press(1, &digest, None).is_err(), "nothing waits");
    assert!(crate::heldlost::take(dir.path()).is_empty());
}

/// A context that records each Protect this branch it is asked to make (#8747).
#[derive(Default)]
struct Protector {
    pressed: std::sync::Mutex<Vec<(u32, String, String)>>,
}

impl Protecting for Protector {
    fn protect(&self, session: u32, repo: &Repo, branch: &str) -> Result<(), String> {
        self.pressed
            .lock()
            .unwrap()
            .push((session, repo.as_str().to_owned(), branch.to_owned()));
        Ok(())
    }
}

#[test]
fn protect_this_branch_is_no_press_of_an_ask_that_is_no_ci_file_push() {
    let (state, forge) = state();
    let protector = Arc::new(Protector::default());
    state.set_protecting(protector.clone());
    ask_for_a_tag(&state);
    // A tag's row offers nothing to protect, and its press protects nothing.
    assert_eq!(state.waiting()[0].protect, None);
    assert!(state.protect(1, "m75-policy").is_err());
    assert!(protector.pressed.lock().unwrap().is_empty());
    assert_eq!(state.waiting().len(), 1, "the ask still waits");
    assert!(forge.log.lock().unwrap().is_empty());
}

#[test]
fn protect_this_branch_names_an_ask_that_does_not_wait_and_protects_nothing() {
    let (state, _) = state();
    let protector = Arc::new(Protector::default());
    state.set_protecting(protector.clone());
    assert!(state.protect(9, "m75-policy").is_err());
    assert!(protector.pressed.lock().unwrap().is_empty());
}

const WORKFLOW: &str = ".github/workflows/ci.yml";

/// A push's objects whose tip changes the workflow, on its base.
struct CiTrees;

impl Trees for CiTrees {
    fn changed(&self, _: &HeadSha, _: &HeadSha) -> Result<Vec<String>, String> {
        Ok(vec![WORKFLOW.to_owned()])
    }
    fn patch(&self, _: &HeadSha, _: &HeadSha, _: &[String]) -> Result<String, String> {
        Ok(format!(
            "--- a/{WORKFLOW}\n+++ b/{WORKFLOW}\n@@ -1 +1 @@\n-name: ci\n+name: ci2\n"
        ))
    }
    fn message(&self, _: &HeadSha) -> Result<String, String> {
        Ok("Merge main".to_owned())
    }
    fn missing(&self, _: &HeadSha, _: &HeadSha) -> Result<usize, String> {
        Ok(0)
    }
}

/// The person's second sign-in, with the workflow permission.
struct Second;

impl WorkflowCredential for Second {
    fn available(&self, _: &str) -> Result<(), Unavailable> {
        Ok(())
    }
    fn secret(&self, _: &str) -> Result<Secret, Unavailable> {
        Ok(Secret::new("workflow-token".to_owned()))
    }
}

/// [`Context`], for CI-file pushes.
struct CiContext(Arc<Forge>);

impl HeldContext for CiContext {
    fn session(&self, _: &ChatId) -> Option<u32> {
        Some(4)
    }
    fn attended(&self) -> bool {
        true
    }
    fn now(&self) -> u64 {
        50
    }
    fn world(&self, _: u32, _: &Repo) -> Result<OwnedWorld, String> {
        Ok(OwnedWorld {
            forge: self.0.clone(),
            trees: Arc::new(CiTrees),
            workflow: Arc::new(Second),
            recorded: Arc::new(Rec),
        })
    }
    fn merge(&self, _: &ChatId, _: &Request) -> String {
        String::new()
    }
}

/// Chat 4's held push of `tip` to `branch` of acme/app, which the app read to offer `offer`: the
/// offer kept as the route keeps it, then the ask raised. Answers the ask's id.
fn held_push(state: &HeldActState, branch: &str, tip: char, offer: &str) -> u32 {
    use purlis_core::forge::proxy::HeldSink;
    let repo = Repo::try_from("acme/app").unwrap();
    let branch = Base::try_from(branch).unwrap();
    state.offer_for(4, &repo, &branch, &sha(tip), Some(offer.to_owned()));
    let said = state.handoff(Arc::new(Shown)).unwrap().ask(
        &ChatId::new("chat-4"),
        &Requested::CiPush {
            repo,
            branch: branch.clone(),
            tip: sha(tip),
        },
    );
    let ask = state
        .waiting()
        .into_iter()
        .find(|one| one.rows.iter().any(|row| row.value == branch.as_str()))
        .unwrap_or_else(|| panic!("no ask for {}: {said}", branch.as_str()));
    ask.ask
}

fn ci_state() -> (HeldActState, Arc<Protector>) {
    let state = HeldActState::default();
    state.set_context(Arc::new(CiContext(Arc::new(Forge::default()))));
    let protector = Arc::new(Protector::default());
    state.set_protecting(protector.clone());
    (state, protector)
}

fn offered(state: &HeldActState, ask: u32) -> Option<String> {
    state
        .waiting()
        .into_iter()
        .find(|one| one.ask == ask)
        .and_then(|one| one.protect)
}

#[test]
fn a_second_held_push_of_the_same_chat_and_repo_leaves_the_first_rows_branch_as_it_was() {
    let (state, protector) = ci_state();
    let first = held_push(&state, "sync-m75", '3', "m75-policy");
    assert_eq!(offered(&state, first).as_deref(), Some("m75-policy"));
    let second = held_push(&state, "sync-phase-1", '4', "phase-1-proven");
    assert_ne!(first, second, "two asks");
    assert_eq!(offered(&state, first).as_deref(), Some("m75-policy"));
    assert_eq!(offered(&state, second).as_deref(), Some("phase-1-proven"));
    // The press of the first row protects the first row's branch.
    state.protect(first, "m75-policy").unwrap();
    assert_eq!(
        *protector.pressed.lock().unwrap(),
        vec![(4, "acme/app".to_owned(), "m75-policy".to_owned())]
    );
}

#[test]
fn protect_this_branch_refuses_a_branch_the_window_names_that_is_not_the_asks() {
    let (state, protector) = ci_state();
    let ask = held_push(&state, "sync-m75", '3', "m75-policy");
    let refused = state.protect(ask, "phase-1-proven").unwrap_err();
    assert!(
        refused.contains("offers m75-policy, not phase-1-proven"),
        "{refused}"
    );
    assert!(protector.pressed.lock().unwrap().is_empty());
    assert_eq!(
        offered(&state, ask).as_deref(),
        Some("m75-policy"),
        "it waits"
    );
}
