// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! What a paired phone approves with (ADR 0136 as amended 2026-12-26): a new key it gives waits
//! for the person's press, an old one has a last day, and one that is gone is forgotten. Keys made
//! in software stand in for the phone's Secure Enclave.

use purlis_client_protocol::signed::{PhoneKey, key_name};
use purlis_client_protocol::{Approves, ApprovesWith, KeyIs, Unlock};
use purlis_session_protocol::phones::PhoneApproves;

use super::*;

const DAY: u64 = 24 * 60 * 60;

fn a_key(seed: u8) -> SigningKey {
    SigningKey::from_slice(&[seed; 32]).unwrap()
}

fn public(key: &SigningKey) -> PhoneKey {
    PhoneKey::read(key.verifying_key().to_sec1_point(true).as_bytes()).unwrap()
}

fn written(key: &SigningKey) -> String {
    hex(&public(key).written())
}

/// The key's name, as the list and the snapshot give it.
fn name(key: &SigningKey) -> String {
    key_name(&public(key))
}

/// The paired phone, signing with `key`.
fn signing_with(key: &SigningKey) -> Keys {
    Keys {
        signing_key: key.clone(),
        ..phone()
    }
}

/// The step: `new` given to the home whose snapshot is `snapshot`, signed whole by `by`.
fn gives(snapshot: &Snapshot, by: &Keys, new: &SigningKey) -> Act {
    gives_proved_by(snapshot, by, new, new)
}

/// [`gives`], the new key's own signature made by `prover`.
fn gives_proved_by(snapshot: &Snapshot, by: &Keys, new: &SigningKey, prover: &SigningKey) -> Act {
    let mut step = act(snapshot, Doing::RemoveThisPhone {});
    let bytes = signed::approval_key_bytes(HOME, PHONE, &step.action, &public(new));
    let proof: Signature = prover.sign(&bytes);
    step.doing = Doing::UseApprovalKey {
        key: written(new),
        unlock: Unlock::Face,
        proof: hex(proof.to_der().as_bytes()),
    };
    by.unlocked(step)
}

fn no_key(outcome: &Outcome) -> Option<KeyIs> {
    match outcome {
        Outcome::NoApprovalKey { is, .. } => Some(*is),
        _ => None,
    }
}

impl Home {
    /// A home whose one phone's record holds `approves`.
    async fn whose_phone_has(asks: Vec<AskShown>, approves: HeldKey) -> Home {
        let home = Self::with(asks).await;
        let phones = home.host.phones().unwrap();
        phones.remove(PHONE).unwrap();
        phones
            .add(PhoneRecord {
                approves,
                ..phone().record()
            })
            .unwrap();
        home
    }

    /// What the phone approves with now, as it is shown it.
    fn approves(&self) -> Approves {
        let phones = self.host.phones().unwrap();
        phones.approves(PHONE, self.host.phones_clock()).unwrap()
    }

    /// Whether an action by the key `key` would still be carried out now.
    fn takes(&self, key: &SigningKey) -> Result<(), NotHeld> {
        let now = self.host.phones_clock();
        let phones = self.host.phones().unwrap();
        phones.while_held(PHONE, Some(&written(key)), now, || ())
    }

    fn phones_read_again(&self) -> Phones {
        Phones::kept_in(self.folder.path(), HOME, self.host.phones_clock())
    }
}

fn old_until(until: u64) -> HeldKey {
    HeldKey::OldKey {
        key: written(&phone().signing_key),
        until,
    }
}

#[tokio::test]
async fn a_new_approval_key_needs_both_keys_signatures() {
    let home = Home::with(Vec::new()).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;
    let new = a_key(60);

    let not_by_the_old = gives(&snapshot, &signing_with(&new), &new);
    let not_by_the_new = gives_proved_by(&snapshot, &phone(), &new, &a_key(61));
    let mut unsigned = gives(&snapshot, &phone(), &new);
    unsigned.signature = None;
    // The new key's signature, of another action.
    let mut of_another = gives(&snapshot, &phone(), &new);
    of_another.action = ulid::Ulid::generate().to_string();
    let of_another = phone().unlocked(of_another);

    for step in [not_by_the_old, not_by_the_new, unsigned, of_another] {
        let outcome = on.does(step).await;
        assert!(is_refused(&outcome), "{outcome:?}");
        assert_eq!(home.approves().waiting, None);
    }
    let both = gives(&snapshot, &phone(), &new);
    assert_eq!(on.does(both).await, Outcome::Done {});
    assert_eq!(home.approves().waiting, Some(name(&new)));
}

#[tokio::test]
async fn a_new_approval_key_waits_for_a_press_at_the_computer() {
    let home = Home::with(vec![an_ask("A")]).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;
    let new = a_key(60);
    let step = gives(&snapshot, &phone(), &new);
    assert_eq!(on.does(step.clone()).await, Outcome::Done {});

    let listed = home.window.phones().await.unwrap().phones.remove(0);
    let waiting = listed.waiting_key.expect("the window is shown it");
    assert_eq!(waiting.key, name(&new));
    assert!(waiting.given_at > 0);
    assert!(matches!(
        listed.approves,
        Some(PhoneApproves::OldKey { .. })
    ));

    home.window
        .settle_phone_key(PHONE, &waiting.key, true)
        .await
        .unwrap();

    let held = home.approves();
    assert_eq!(held.with, ApprovesWith::ApprovalKey { key: name(&new) });
    assert_eq!(held.waiting, None);
    assert_eq!(home.takes(&new), Ok(()));
    assert!(home.log.said().contains(&format!("{PHONE} key used true")));
    // The phone that never heard the answer asks again under the same id, by a key now retired.
    assert_eq!(on.does(step).await, Outcome::Done {});
    assert_eq!(home.approves(), held);
}

#[tokio::test]
async fn a_waiting_key_signs_nothing() {
    let home = Home::with(vec![an_ask("A")]).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;
    settled().await;
    let new = a_key(60);
    on.does(gives(&snapshot, &phone(), &new)).await;

    let allow = act(&snapshot, answer(&snapshot.asks[0], "allow"));
    let outcome = on.does(signing_with(&new).unlocked(allow)).await;

    assert!(is_refused(&outcome), "{outcome:?}");
    assert_eq!(home.takes(&new), Err(NotHeld::Key(KeyIs::Retired)));
    assert_eq!(home.takes(&phone().signing_key), Ok(()));
}

#[tokio::test]
async fn a_press_for_a_key_the_list_no_longer_holds_is_refused() {
    let home = Home::with(Vec::new()).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;
    let (first, second) = (a_key(60), a_key(61));
    on.does(gives(&snapshot, &phone(), &first)).await;
    on.does(gives(&snapshot, &phone(), &second)).await;

    for use_it in [true, false] {
        for (device, key) in [(PHONE, &first), (OTHER, &second)] {
            home.window
                .settle_phone_key(device, &name(key), use_it)
                .await
                .unwrap_err();
        }
    }

    let held = home.approves();
    assert_eq!(held.waiting, Some(name(&second)));
    assert!(matches!(held.with, ApprovesWith::OldKey { .. }));
}

#[tokio::test]
async fn a_refused_key_leaves_the_old_one_as_it_was() {
    let home = Home::with(Vec::new()).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;
    let before = home.approves();
    let new = a_key(60);
    on.does(gives(&snapshot, &phone(), &new)).await;

    home.window
        .settle_phone_key(PHONE, &name(&new), false)
        .await
        .unwrap();

    assert_eq!(home.approves(), before);
    assert_eq!(home.takes(&phone().signing_key), Ok(()));
    assert!(home.log.said().contains(&format!("{PHONE} key used false")));
}

#[tokio::test]
async fn a_key_waiting_on_the_last_day_still_takes_its_press() {
    let home = Home::with(Vec::new()).await;
    let now = home.host.phones_clock();
    drop(home);
    let home = Home::whose_phone_has(Vec::new(), old_until(now + DAY)).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;
    let new = a_key(60);
    assert_eq!(
        on.does(gives(&snapshot, &phone(), &new)).await,
        Outcome::Done {}
    );

    home.host.phones_clock_moves_on(2 * DAY);
    let held = home.approves();
    assert_eq!(held.with, ApprovesWith::Nothing {});
    assert_eq!(held.waiting, Some(name(&new)));
    home.window
        .settle_phone_key(PHONE, &name(&new), true)
        .await
        .unwrap();

    assert_eq!(home.takes(&new), Ok(()));
}

#[tokio::test]
async fn a_waiting_key_past_its_wait_is_dropped() {
    let home = Home::with(Vec::new()).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;
    let new = a_key(60);
    on.does(gives(&snapshot, &phone(), &new)).await;

    home.host.phones_clock_moves_on(7 * DAY);

    assert_eq!(home.approves().waiting, None);
    home.window
        .settle_phone_key(PHONE, &name(&new), true)
        .await
        .unwrap_err();
    let listed = home.window.phones().await.unwrap().phones.remove(0);
    assert_eq!(listed.waiting_key, None);
    assert_eq!(
        home.phones_read_again().now().unwrap().phones[0].waiting_key,
        None
    );
    assert!(home.log.said().contains(&format!("{PHONE} key wait over")));
    assert_eq!(home.takes(&phone().signing_key), Ok(()));
}

#[tokio::test]
async fn a_phone_gives_three_new_keys_an_hour_and_no_more() {
    let home = Home::with(Vec::new()).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;
    for seed in 60..63 {
        let step = gives(&snapshot, &phone(), &a_key(seed));
        assert_eq!(on.does(step).await, Outcome::Done {});
    }

    let outcome = on.does(gives(&snapshot, &phone(), &a_key(63))).await;

    assert!(is_refused(&outcome), "{outcome:?}");
    assert_eq!(home.approves().waiting, Some(name(&a_key(62))));
}

/// Gives `new` at `now`, signed by the phone's old key.
fn given(phones: &Phones, new: &SigningKey, now: u64) -> Result<(), String> {
    let old = written(&phone().signing_key);
    phones
        .waits_with(PHONE, Some(&old), now, &public(new), Unlock::Face)
        .unwrap()
}

/// When the key that waits was given, as the list has it.
fn waits_from(phones: &Phones) -> Option<u64> {
    let listed = phones.now().unwrap().phones.remove(0);
    listed.waiting_key.map(|new| new.given_at)
}

#[test]
fn the_hour_of_three_new_keys_slides_and_is_kept_through_a_restart() {
    let folder = tempfile::tempdir().unwrap();
    let first = Phones::kept_in(folder.path(), HOME, 10_000);
    first.add(phone().record()).unwrap();
    for (seed, at) in [(60, 10_000), (61, 13_000), (62, 13_100)] {
        given(&first, &a_key(seed), at).unwrap();
    }

    let next = Phones::kept_in(folder.path(), HOME, 13_200);

    let why = given(&next, &a_key(63), 13_200).unwrap_err();
    assert!(why.contains("too many new keys"), "{why}");
    // An hour after the first of them, there is room for one, and not for three.
    given(&next, &a_key(63), 13_600).unwrap();
    given(&next, &a_key(64), 13_601).unwrap_err();
}

#[test]
fn a_key_given_again_waits_from_when_it_was_first_given() {
    let folder = tempfile::tempdir().unwrap();
    let phones = Phones::kept_in(folder.path(), HOME, 10_000);
    phones.add(phone().record()).unwrap();
    let (one, another) = (a_key(60), a_key(61));
    given(&phones, &one, 10_000).unwrap();
    given(&phones, &another, 10_000 + DAY).unwrap();

    let phones = Phones::kept_in(folder.path(), HOME, 10_000 + 2 * DAY);
    given(&phones, &one, 10_000 + 2 * DAY).unwrap();
    assert_eq!(waits_from(&phones), Some(10_000));

    // Its wait is over, and giving it again begins no other.
    phones.ends_what_ran_out(10_000 + 7 * DAY);
    assert_eq!(waits_from(&phones), None);
    let why = given(&phones, &one, 10_000 + 7 * DAY).unwrap_err();
    assert!(why.contains("waited too long"), "{why}");
    assert_eq!(waits_from(&phones), None);
}

#[test]
fn a_key_that_waited_too_long_does_not_count_to_the_three_an_hour() {
    let folder = tempfile::tempdir().unwrap();
    let phones = Phones::kept_in(folder.path(), HOME, 10_000);
    phones.add(phone().record()).unwrap();
    let late = a_key(60);
    given(&phones, &late, 10_000).unwrap();
    let now = 10_000 + 7 * DAY;
    phones.ends_what_ran_out(now);

    for _ in 0..3 {
        let why = given(&phones, &late, now).unwrap_err();
        assert!(why.contains("waited too long"), "{why}");
    }

    for seed in 61..64 {
        given(&phones, &a_key(seed), now).unwrap();
    }
    let why = given(&phones, &a_key(64), now).unwrap_err();
    assert!(why.contains("too many new keys"), "{why}");
}

/// Takes every name a write of the phones' file would make its new file under, so that each write
/// fails until they are removed.
fn no_write_goes_through(folder: &Path) -> Vec<std::path::PathBuf> {
    let taken: Vec<_> = (0..=64)
        .map(|tried| format!(".{PHONES}.{}.{tried}.part", std::process::id()))
        .map(|name| folder.join(name))
        .collect();
    for one in &taken {
        std::fs::write(one, "").unwrap();
    }
    taken
}

#[test]
fn a_new_key_that_is_not_taken_writes_nothing() {
    let folder = tempfile::tempdir().unwrap();
    let phones = Phones::kept_in(folder.path(), HOME, 10_000);
    phones.add(phone().record()).unwrap();
    let late = a_key(60);
    given(&phones, &late, 10_000).unwrap();
    let now = 10_000 + 7 * DAY;
    for seed in 61..64 {
        given(&phones, &a_key(seed), now).unwrap();
    }
    let file = || std::fs::read_to_string(folder.path().join(PHONES)).unwrap();
    let (kept, waits) = (file(), waits_from(&phones));
    let taken = no_write_goes_through(folder.path());

    // Each is refused for its own reason: a write would fail, and say so in its place.
    for (new, reason) in [
        (&late, "waited too long"),
        (&a_key(64), "too many new keys"),
    ] {
        let why = given(&phones, new, now).unwrap_err();
        assert!(why.contains(reason), "{why}");
    }

    assert_eq!(file(), kept);
    assert_eq!(waits_from(&phones), waits);
    for one in &taken {
        std::fs::remove_file(one).unwrap();
    }
    let again = Phones::kept_in(folder.path(), HOME, now);
    assert_eq!(waits_from(&again), waits);
}

#[tokio::test]
async fn a_waiting_key_is_kept_through_a_restart() {
    let home = Home::with(Vec::new()).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;
    let new = a_key(60);
    on.does(gives(&snapshot, &phone(), &new)).await;

    let next = home.phones_read_again();

    let now = home.host.phones_clock();
    assert_eq!(next.approves(PHONE, now), Some(home.approves()));
    assert_eq!(next.settles(PHONE, &name(&new), true, now), Ok(true));
}

#[tokio::test]
async fn the_old_key_is_refused_from_the_write_that_retires_it() {
    let home = Home::with(vec![an_ask("A")]).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;
    settled().await;
    let new = a_key(60);
    on.does(gives(&snapshot, &phone(), &new)).await;
    home.window
        .settle_phone_key(PHONE, &name(&new), true)
        .await
        .unwrap();

    let allow = act(&snapshot, answer(&snapshot.asks[0], "allow"));
    let outcome = on.does(phone().unlocked(allow)).await;

    assert_eq!(no_key(&outcome), Some(KeyIs::Retired), "{outcome:?}");
    let next = home.phones_read_again();
    let old = written(&phone().signing_key);
    assert_eq!(
        next.while_held(PHONE, Some(&old), home.host.phones_clock(), || ()),
        Err(NotHeld::Key(KeyIs::Retired))
    );
    let file = std::fs::read_to_string(home.folder.path().join(PHONES)).unwrap();
    assert!(!file.contains(&old), "the old key is deleted");
}

/// The answer's signature was checked before the press, and it is handed over after it.
#[tokio::test]
async fn an_action_in_flight_under_a_retired_key_is_refused() {
    let home = Home::with(vec![an_ask("A")]).await;
    let new = public(&a_key(60));
    let (old, now) = (written(&phone().signing_key), home.host.phones_clock());
    let phones = home.host.phones().unwrap();
    assert!(phones.signing_key(PHONE, now).is_ok());
    phones
        .waits_with(PHONE, Some(&old), now, &new, Unlock::Touch)
        .unwrap()
        .unwrap();
    assert!(phones.settles(PHONE, &name(&a_key(60)), true, now).unwrap());

    let mut worked = false;
    let held = phones.while_held(PHONE, Some(&old), now, || worked = true);
    let removed = phones.remove_itself(PHONE, Some(&old), now);

    assert_eq!(held, Err(NotHeld::Key(KeyIs::Retired)));
    assert_eq!(removed, Err(NotHeld::Key(KeyIs::Retired)));
    assert!(!worked);
    assert_eq!(phones.now().unwrap().phones.len(), 1);
}

#[tokio::test]
async fn an_old_key_is_refused_after_its_last_day_and_cannot_bring_a_new_one() {
    let first = Home::with(Vec::new()).await;
    let now = first.host.phones_clock();
    drop(first);
    let home = Home::whose_phone_has(vec![an_ask("A")], old_until(now + DAY)).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;
    home.host.phones_clock_moves_on(DAY);
    let later = Snapshot {
        now: home.host.phones_clock(),
        ..snapshot
    };

    let allow = phone().unlocked(act(&later, answer(&later.asks[0], "allow")));
    let step = gives(&later, &phone(), &a_key(60));
    for asked in [allow, step] {
        let outcome = on.does(asked).await;
        assert_eq!(no_key(&outcome), Some(KeyIs::PastItsDay), "{outcome:?}");
        let Outcome::NoApprovalKey { why, .. } = outcome else {
            unreachable!()
        };
        assert_eq!(
            why,
            "Update purlis on this phone, then pair it again to answer from it"
        );
    }

    let held = home.approves();
    assert_eq!((held.with, held.waiting), (ApprovesWith::Nothing {}, None));
    let said = home.log.said();
    let ended = format!("{PHONE} key past its day");
    assert_eq!(said.iter().filter(|line| **line == ended).count(), 1);
    let file = std::fs::read_to_string(home.folder.path().join(PHONES)).unwrap();
    assert!(!file.contains(&written(&phone().signing_key)), "{file}");
}

/// `phones.json` as a purlis from before approval keys wrote it.
fn before_approval_keys(folder: &Path) {
    let one = phone().record();
    let said = serde_json::json!({"version": 1, "phones": [{
        "device": one.device,
        "name": one.name,
        "link_key": one.link_key,
        "device_key": one.device_key,
        "signing_key": written(&phone().signing_key),
        "paired_at": 5,
        "last_seen": 6,
    }]});
    purlis_same_user::PrivateDirectory::open(folder)
        .unwrap()
        .replace_file(PHONES, said.to_string().as_bytes())
        .unwrap();
}

#[test]
fn version_1_phone_records_are_read_and_given_a_last_day() {
    let folder = tempfile::tempdir().unwrap();
    before_approval_keys(folder.path());
    assert_eq!(names_kept_in(folder.path()), ["Sam's iPhone"]);

    let phones = Arc::new(Phones::kept_in(folder.path(), HOME, 1_000));

    let listed = phones.now().unwrap().phones.remove(0);
    assert_eq!((listed.paired_at, listed.last_seen), (5, Some(6)));
    let until = 1_000 + 30 * DAY;
    assert_eq!(listed.approves, Some(PhoneApproves::OldKey { until }));
    let held = |now| phones.while_held(PHONE, Some(&written(&phone().signing_key)), now, || ());
    assert_eq!(held(until - 1), Ok(()));
    assert_eq!(held(until), Err(NotHeld::Key(KeyIs::PastItsDay)));
    let keys = phone();
    assert!(
        phones
            .admit(&proved(&keys, &keys.proof(&HASH)), 7)
            .is_some()
    );
    let file = std::fs::read_to_string(folder.path().join(PHONES)).unwrap();
    assert!(file.contains("\"version\": 2"), "{file}");
}

#[test]
fn a_last_day_is_kept_through_a_restart() {
    let folder = tempfile::tempdir().unwrap();
    before_approval_keys(folder.path());
    let first = Phones::kept_in(folder.path(), HOME, 1_000);

    let next = Phones::kept_in(folder.path(), HOME, 1_000 + 20 * DAY);

    assert_eq!(next.approves(PHONE, 1_000), first.approves(PHONE, 1_000));
    let until = 1_000 + 30 * DAY;
    assert_eq!(
        next.approves(PHONE, 1_000).unwrap().with,
        ApprovesWith::OldKey { until }
    );
}

#[test]
fn a_last_day_that_could_not_be_kept_lets_no_phone_in_and_is_not_given_anew() {
    let folder = tempfile::tempdir().unwrap();
    before_approval_keys(folder.path());
    let taken = no_write_goes_through(folder.path());
    let keys = phone();
    let old = written(&keys.signing_key);

    let phones = Arc::new(Phones::kept_in(folder.path(), HOME, 1_000));

    phones.now().unwrap_err();
    assert!(
        phones
            .admit(&proved(&keys, &keys.proof(&HASH)), 7)
            .is_none()
    );
    assert_eq!(
        phones.while_held(PHONE, Some(&old), 1_000, || ()),
        Err(NotHeld::NotPaired)
    );
    let file = std::fs::read_to_string(folder.path().join(PHONES)).unwrap();
    assert!(file.contains("signing_key"), "it is as it was: {file}");

    // A start that can write it gives the day, once.
    for one in &taken {
        std::fs::remove_file(one).unwrap();
    }
    Phones::kept_in(folder.path(), HOME, 2_000);
    let next = Phones::kept_in(folder.path(), HOME, 9_000);
    let until = 2_000 + 30 * DAY;
    assert_eq!(
        next.approves(PHONE, 9_000).unwrap().with,
        ApprovesWith::OldKey { until }
    );
}

/// This guards a record that only reading version 1 of the file builds: no pairing brings an old
/// key now.
#[test]
fn a_phone_paired_again_with_an_old_key_keeps_the_earlier_last_day() {
    let old = |until| HeldKey::OldKey {
        key: written(&a_key(70)),
        until,
    };
    for (had, brings, kept) in [
        (old_until(1_000), 9_000, 1_000),
        (HeldKey::PastItsDay { until: 1_000 }, 9_000, 1_000),
        (old_until(9_000), 1_000, 1_000),
        (HeldKey::Nothing {}, 9_000, 9_000),
    ] {
        let phones = Phones::in_memory(HOME);
        phones
            .add(PhoneRecord {
                approves: had.clone(),
                ..phone().record()
            })
            .unwrap();
        let again = PhoneRecord {
            approves: old(brings),
            ..Keys::of(OTHER, 40).record()
        };

        let replaced = phones.pairs(again, Some(PHONE)).unwrap();

        assert_eq!(replaced.as_deref(), Some(PHONE));
        let listed = phones.now().unwrap().phones.remove(0);
        assert_eq!(
            listed.approves,
            Some(PhoneApproves::OldKey { until: kept }),
            "{had:?}"
        );
    }
}

#[tokio::test]
async fn a_phone_with_no_approval_key_may_deny_stop_and_mark_and_nothing_else() {
    let mut home = Home::whose_phone_has(vec![an_ask("A")], HeldKey::Nothing {}).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;
    settled().await;
    let ask = &snapshot.asks[0];
    let word = || "w".to_owned();
    let approves = snapshot.approves.clone().expect("it is told");
    assert_eq!(approves.with, ApprovesWith::Nothing {});

    for doing in [
        answer(ask, "allow"),
        Doing::Send {
            chat: word(),
            run: word(),
            last_turn: word(),
            words: word(),
        },
        Doing::StartChat {
            project: PROJECT.into(),
            words: word(),
        },
        Doing::RemoveThisPhone {},
    ] {
        let signed = on
            .does(phone().unlocked(act(&snapshot, doing.clone())))
            .await;
        assert_eq!(no_key(&signed), Some(KeyIs::Missing), "{signed:?}");
        let unsigned = on.does(act(&snapshot, doing)).await;
        assert!(is_refused(&unsigned), "{unsigned:?}");
    }
    let step = gives(&snapshot, &phone(), &a_key(60));
    assert_eq!(no_key(&on.does(step).await), Some(KeyIs::Missing));

    let stop = Doing::Stop {
        chat: word(),
        run: word(),
    };
    assert_eq!(on.does(act(&snapshot, stop)).await, Outcome::Gone {});
    let mark = Doing::Mark {
        project: PROJECT.into(),
        item: word(),
        digest: word(),
        mark: Mark::Seen {},
    };
    let marked = on.does(act(&snapshot, mark)).await;
    assert!(!is_refused(&marked), "{marked:?}");
    let deny = act(&snapshot, answer(ask, "deny"));
    let id = on.asks_for(serde_json::to_value(deny).unwrap()).await;
    assert_eq!(home.carries().await.answer, "deny");
    assert_eq!(on.outcome(id).await, Outcome::Done {});
}

#[tokio::test]
async fn a_key_reported_gone_is_forgotten_before_the_answer() {
    let held = a_key(60);
    let approval = HeldKey::ApprovalKey {
        key: written(&held),
        unlock: Unlock::Face,
    };
    let home = Home::whose_phone_has(Vec::new(), approval).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;
    assert_eq!(home.takes(&held), Ok(()));

    let gone = Doing::ApprovalKeyGone { key: name(&held) };
    assert_eq!(on.does(act(&snapshot, gone)).await, Outcome::Done {});

    assert_eq!(home.takes(&held), Err(NotHeld::Key(KeyIs::Missing)));
    let now = home.host.phones_clock();
    let next = home.phones_read_again();
    assert_eq!(
        next.approves(PHONE, now).unwrap().with,
        ApprovesWith::Nothing {}
    );
}

#[tokio::test]
async fn a_late_report_of_a_gone_key_leaves_a_newer_one() {
    let home = Home::with(Vec::new()).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;
    let (first, second) = (a_key(60), a_key(61));
    on.does(gives(&snapshot, &phone(), &first)).await;
    on.does(gives(&snapshot, &phone(), &second)).await;
    let gone = |key: &SigningKey| act(&snapshot, Doing::ApprovalKeyGone { key: name(key) });

    assert_eq!(on.does(gone(&first)).await, Outcome::Done {});
    assert_eq!(home.approves().waiting, Some(name(&second)));

    // The one that waits: only its wait ends, and the old key stands.
    assert_eq!(on.does(gone(&second)).await, Outcome::Done {});
    assert_eq!(home.approves().waiting, None);
    assert_eq!(home.takes(&phone().signing_key), Ok(()));
}

/// Nothing signs that word, so it ends no old key, which has a day and a press of its own.
#[tokio::test]
async fn a_report_that_an_old_key_is_gone_leaves_it_as_it_was() {
    let home = Home::with(Vec::new()).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;
    let before = home.approves();
    let old = phone().signing_key;

    let gone = Doing::ApprovalKeyGone { key: name(&old) };
    assert_eq!(on.does(act(&snapshot, gone)).await, Outcome::Done {});

    assert_eq!(home.approves(), before);
    assert_eq!(home.takes(&old), Ok(()));
}

#[tokio::test]
async fn an_approval_key_any_record_holds_is_refused() {
    let home = Home::with(Vec::new()).await;
    let other = Keys::of(OTHER, 40);
    let waiting = a_key(70);
    let phones = home.host.phones().unwrap();
    phones
        .add(PhoneRecord {
            waiting: Some(NewKey {
                key: written(&waiting),
                unlock: Unlock::Face,
                given_at: home.host.phones_clock(),
            }),
            ..other.record()
        })
        .unwrap();
    let mut on = home.linked().await;
    let snapshot = on.reads().await;

    for held in [
        &other.signing_key,
        &other.device_key,
        &waiting,
        &phone().signing_key,
        &phone().device_key,
    ] {
        // None of these counts to its three in an hour: nothing in the list moved.
        let outcome = on.does(gives(&snapshot, &phone(), held)).await;
        let Outcome::Refused { why } = &outcome else {
            panic!("{outcome:?}");
        };
        assert!(why.contains("in use"), "{why}");
        assert_eq!(home.approves().waiting, None);
    }
}

#[tokio::test]
async fn a_phone_that_follows_is_told_as_what_it_approves_with_changes_and_an_older_one_is_not() {
    let home = Home::with(Vec::new()).await;
    let mut on = home.linked().await;
    let mut older = home.linked_speaking(Pace::default(), 9).await;
    let snapshot = on.reads().await;
    assert!(older.reads().await.approves.is_none());
    let new = a_key(60);
    on.does(gives(&snapshot, &phone(), &new)).await;
    home.window
        .settle_phone_key(PHONE, &name(&new), true)
        .await
        .unwrap();

    let used = Approves {
        with: ApprovesWith::ApprovalKey { key: name(&new) },
        waiting: None,
    };
    loop {
        match on.hears().await {
            Some(FromHome::Change(change)) if change.moved == Moved::Approves(used.clone()) => {
                break;
            }
            Some(_) => {}
            None => panic!("the link ended"),
        }
    }
    // An answer comes after all that a link is told of the phone's keys until then, so every frame
    // up to this one's is all there was.
    let gone = Doing::ApprovalKeyGone { key: name(&new) };
    let id = older
        .asks_for(serde_json::to_value(act(&snapshot, gone)).unwrap())
        .await;
    let mut said = Vec::new();
    loop {
        let heard = older.hears().await.expect("the older phone's link holds");
        let answered = matches!(&heard, FromHome::Acted { id: of, .. } if *of == id);
        said.push(heard);
        if answered {
            break;
        }
    }
    for one in &said {
        let told =
            matches!(one, FromHome::Change(change) if matches!(change.moved, Moved::Approves(_)));
        assert!(!told, "{said:?}");
    }
}
