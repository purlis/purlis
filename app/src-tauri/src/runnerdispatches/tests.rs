// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A runner chat's open or dispatch, held for the person: what its row says and offers.

use super::*;
use purlis_core::machine::StartChoice;

fn a_task(chat: u32, name: &str, brief: &str) -> Wanted {
    Wanted {
        runs_on: None,
        chat,
        to: None,
        name: name.to_owned(),
        brief: brief.to_owned(),
        profile: None,
        place: None,
        by: purlis_core::dispatchdecision::By::Chat,
        moved: None,
        long: false,
        start: None,
        lapsed: false,
    }
}

/// **A dispatch heard from a pool's runner is answered in its card** (#9922): Approve and
/// Refuse there, with its brief whole in the card, folded, so nothing is read on a page of its
/// own and no Open is offered.
#[test]
fn a_dispatch_from_a_pools_runner_is_approved_or_refused_in_its_card_with_its_brief_whole() {
    let held = RunnerDispatches::default();
    let id = held
        .note(
            Some("builds"),
            Some("devops".to_owned()),
            a_task(4, "check prod", "look at the cluster"),
            100,
        )
        .expect("held");
    let one = &held.every()[0];
    assert_eq!(
        one.to(),
        Some("devops"),
        "the chat's own persona, named none"
    );

    let shown = crate::asking::runner_dispatch(one);
    assert_eq!(
        shown.says,
        "Asks, from pool builds, to start the task 'check prod' as devops: look \
         at the cluster"
    );
    let offered: Vec<(&str, bool)> = shown
        .options
        .iter()
        .map(|one| (one.id.as_str(), one.allows))
        .collect();
    assert_eq!(
        offered,
        vec![
            (crate::asking::APPROVE, true),
            (crate::asking::REFUSE, false)
        ],
        "answered in its card, never on a page of its own"
    );
    assert_eq!(
        shown.dispatch.map(|it| it.brief),
        Some("look at the cluster".to_owned())
    );
    assert_eq!(
        shown.answer,
        crate::asking::AnswerPath::RunnerDispatch { id }
    );
    assert_eq!(shown.session, 4);
}

/// **A brief longer than the card's line keeps its answers in the card** (#9922): the line is
/// cut, the brief is whole in the card's fold, and #9680's keeps are all there. It was offered
/// Open, a page of its own with no keep, as soon as the line was cut, which a real brief always is.
#[test]
fn a_move_to_a_pool_with_a_brief_longer_than_its_line_keeps_its_answers_in_its_card() {
    let held = RunnerDispatches::default();
    let brief = "Probe the pool's runner end to end.\n".repeat(20);
    let mut wanted = a_task(4, "Remote probe 4", &brief);
    wanted.runs_on = Some(StartChoice::Pool("docker-local".to_owned()));
    let id = held
        .note(None, Some("steward".to_owned()), wanted, 100)
        .expect("held");
    held.describe(
        id,
        vec![Keep::Once, Keep::Chat, Keep::Persona],
        Some("smart-ide".to_owned()),
        Some("works in smart-ide, on profile work".to_owned()),
    );

    let shown = crate::asking::runner_dispatch(&held.every()[0]);

    let offered: Vec<&str> = shown.options.iter().map(|one| one.id.as_str()).collect();
    assert_eq!(
        offered,
        vec![
            crate::asking::APPROVE,
            crate::asking::APPROVE_CHAT,
            crate::asking::APPROVE_PERSONA,
            crate::asking::REFUSE,
        ]
    );
    assert!(shown.says.ends_with('…'), "the line is cut: {}", shown.says);
    assert_eq!(
        shown.dispatch.map(|it| it.brief),
        Some(brief),
        "the brief is whole in the card"
    );
}

/// **A brief is masked in the card as a line is** (#9922): a credential's shape is never drawn,
/// and the brief keeps its line breaks, drawn inertly.
#[test]
fn a_brief_in_its_card_is_masked_and_inert_and_keeps_its_lines() {
    let held = RunnerDispatches::default();
    let token = format!("{}{}", "ghp_", "0123456789abcdefghijABCDEFGHIJ012345");
    held.note(
        Some("builds"),
        None,
        a_task(4, "t", &format!("first\u{202e}line\nkey {token}")),
        100,
    )
    .expect("held");

    let brief = crate::asking::runner_dispatch(&held.every()[0])
        .dispatch
        .expect("its brief")
        .brief;

    assert!(!brief.contains('\u{202e}'), "{brief}");
    assert!(!brief.contains(&token), "{brief}");
    assert!(brief.contains('\n'), "{brief}");
}

#[test]
fn its_row_draws_a_brief_that_hides_or_reverses_characters_inertly() {
    let held = RunnerDispatches::default();
    held.note(
        Some("builds"),
        None,
        a_task(4, "t", "run\u{202e}gol\nnext"),
        100,
    )
    .expect("held");
    let shown = crate::asking::runner_dispatch(&held.every()[0]);
    assert!(!shown.says.contains('\u{202e}'), "{}", shown.says);
    assert!(!shown.says.contains('\n'), "{}", shown.says);
}

#[test]
fn a_chat_holds_at_most_eight_and_its_close_takes_them() {
    let held = RunnerDispatches::default();
    for _ in 0..AT_MOST_PER_CHAT {
        assert!(
            held.note(Some("builds"), None, a_task(4, "t", "b"), 100)
                .is_ok()
        );
    }
    assert_eq!(
        held.note(Some("builds"), None, a_task(4, "t", "b"), 100),
        Err(NotHeld::Full)
    );
    // Another chat holds its own eight: on another pool, since a pool's chats share eight.
    assert!(
        held.note(Some("tests"), None, a_task(5, "t", "b"), 100)
            .is_ok()
    );
    held.forget(4);
    assert_eq!(held.every().len(), 1);
}

/// A task of chat `chat` that names pool `pool` to run on: held because it moves work (#4536).
fn a_move(chat: u32, pool: &str) -> Wanted {
    Wanted {
        runs_on: Some(StartChoice::Pool(pool.to_owned())),
        ..a_task(chat, "t", "b")
    }
}

/// **A refused move isn't asked again by the same chat** (#4862): once the person refuses a
/// chat's dispatch to a place, that chat's later dispatches to that place are refused without
/// asking, while it runs. Other places and other chats still ask.
#[test]
fn a_refused_move_is_refused_again_for_its_chat_and_place_alone_while_the_chat_runs() {
    let held = RunnerDispatches::default();
    let builds = StartChoice::Pool("builds".to_owned());
    let id = held
        .note(None, None, a_move(4, "builds"), 100)
        .expect("held");
    assert!(
        !held.refused_before(4, &builds),
        "not before the person refuses"
    );

    held.refuse(id).expect("it was held");

    assert!(held.refused_before(4, &builds));
    assert!(!held.refused_before(4, &StartChoice::Pool("tests".to_owned())));
    assert!(!held.refused_before(4, &StartChoice::ThisMachine));
    assert!(!held.refused_before(5, &builds), "another chat still asks");
    held.forget(4);
    assert!(!held.refused_before(4, &builds), "it ends with the chat");
}

/// Only the person's Refuse of a move is kept: an Approve keeps nothing, and a refused ask of a
/// chat on a pool's runner is held for another reason, so it is no refusal of a place.
#[test]
fn only_a_refused_move_is_kept_never_an_approved_one_or_a_pool_chats() {
    let held = RunnerDispatches::default();
    let builds = StartChoice::Pool("builds".to_owned());
    let approved = held
        .note(None, None, a_move(4, "builds"), 100)
        .expect("held");
    held.take(approved).expect("it was held");
    assert!(!held.refused_before(4, &builds));

    let on_a_pool = held
        .note(Some("builds"), None, a_move(4, "builds"), 100)
        .expect("held");
    held.refuse(on_a_pool).expect("it was held");
    assert!(!held.refused_before(4, &builds));
}

/// What a chat is told when the person refuses its move says, in words, that it won't be asked
/// again for that place.
#[test]
fn a_refused_moves_chat_is_told_it_is_not_asked_again_for_that_place() {
    let held = RunnerDispatches::default();
    let id = held
        .note(None, None, a_move(4, "builds"), 100)
        .expect("held");
    let said = refused_said(&held.refuse(id).expect("it was held").one);
    assert!(said.starts_with("the person refused it"), "{said}");
    assert!(said.contains("pool builds"), "{said}");
    assert!(
        said.contains("refused from now on without asking the person"),
        "{said}"
    );
}

/// **Refuse takes the chat's other asks to the same place with it** (#4862): the person isn't
/// left to answer, one by one, asks about a place they just refused. Its asks to another place,
/// and another chat's, still wait.
#[test]
fn refuse_takes_the_chats_other_asks_to_the_same_place_with_it() {
    let held = RunnerDispatches::default();
    let first = held
        .note(None, None, a_move(4, "builds"), 100)
        .expect("held");
    let again = held
        .note(None, None, a_move(4, "builds"), 101)
        .expect("held");
    let elsewhere = held
        .note(None, None, a_move(4, "tests"), 102)
        .expect("held");
    let another_chat = held
        .note(None, None, a_move(5, "builds"), 103)
        .expect("held");

    let refused = held.refuse(first).expect("it was held");

    assert_eq!(refused.one.id, first);
    let with_it: Vec<u32> = refused.with_it.iter().map(|one| one.id).collect();
    assert_eq!(with_it, vec![again]);
    let left: Vec<u32> = held.every().iter().map(|one| one.id).collect();
    assert_eq!(left, vec![elsewhere, another_chat]);
}

/// A move to a place the person refused the chat is not held: `note` says why, so the check
/// and the hold are one step, and the person is never asked again in between.
#[test]
fn a_move_to_a_refused_place_is_not_held() {
    let held = RunnerDispatches::default();
    let id = held
        .note(None, None, a_move(4, "builds"), 100)
        .expect("held");
    held.refuse(id).expect("it was held");

    assert_eq!(
        held.note(None, None, a_move(4, "builds"), 101),
        Err(NotHeld::RefusedBefore(StartChoice::Pool(
            "builds".to_owned()
        )))
    );
    assert!(held.every().is_empty());
}

/// **A restart keeps what the person refused** (#4862): the same chat started again under a new
/// number is not let ask them again.
#[test]
fn a_chat_started_again_keeps_the_places_the_person_refused_it() {
    let held = RunnerDispatches::default();
    let builds = StartChoice::Pool("builds".to_owned());
    let id = held
        .note(None, None, a_move(4, "builds"), 100)
        .expect("held");
    held.refuse(id).expect("it was held");

    held.followed(4, 9);
    held.forget(4);

    assert!(held.refused_before(9, &builds));
    assert!(!held.refused_before(4, &builds));
}

/// **A pool's chats hold at most eight together**: one more from any chat of that pool is
/// refused, whichever chat asks, while another pool's chats and a chat of this machine still
/// ask. An answer frees a place.
#[test]
fn a_pools_chats_hold_at_most_eight_together() {
    let held = RunnerDispatches::default();
    for chat in 0..u32::try_from(AT_MOST_PER_POOL).expect("a few") {
        assert!(
            held.note(Some("builds"), None, a_task(chat, "t", "b"), 100)
                .is_ok()
        );
    }
    assert_eq!(
        held.note(Some("builds"), None, a_task(40, "t", "b"), 100),
        Err(NotHeld::PoolFull)
    );
    assert!(
        held.note(Some("tests"), None, a_task(41, "t", "b"), 100)
            .is_ok(),
        "another pool's chats still ask"
    );
    assert!(
        held.note(None, None, a_move(42, "builds"), 100).is_ok(),
        "a chat of this machine still asks"
    );
    let first = held.every()[0].id;
    held.take(first).expect("it was held");
    assert!(
        held.note(Some("builds"), None, a_task(40, "t", "b"), 100)
            .is_ok(),
        "an answer frees a place"
    );
}

/// #8339 round 2: the backstop beside the token's own answer. A dispatch whose (chat, start
/// token) is already held is not held a second time: the person sees one row, and the second
/// note answers the first one's id. One with no token is held as asked.
#[test]
fn a_dispatch_of_a_start_token_already_held_is_one_row() {
    let held = RunnerDispatches::default();
    let mut task = a_task(4, "check prod", "look at the cluster");
    task.start = Some("0123456789abcdef0123456789abcdef".to_owned());
    let first = held
        .note(Some("builds"), None, task.clone(), 100)
        .expect("held");
    let again = held.note(Some("builds"), None, task, 101).expect("held");
    assert_eq!(again, first);
    assert_eq!(held.every().len(), 1);

    let untokened = a_task(4, "check prod", "look at the cluster");
    held.note(Some("builds"), None, untokened.clone(), 102)
        .expect("held");
    held.note(Some("builds"), None, untokened, 103)
        .expect("held");
    assert_eq!(held.every().len(), 3, "no token, no claim to be the same");
}

/// **A dispatch of a chat here that names a pool is answered in its ask** (#9677): Approve at
/// each length the app offered, then Refuse, and no Open: the row says where it works and what
/// it asks for, so nothing is read in another tab.
#[test]
fn a_move_to_a_pool_offers_approve_at_each_length_offered_and_refuse_in_its_ask() {
    let held = RunnerDispatches::default();
    let mut wanted = a_task(4, "check prod", "look at the cluster");
    wanted.runs_on = Some(StartChoice::Pool("builds".to_owned()));
    let id = held
        .note(None, Some("devops".to_owned()), wanted, 100)
        .expect("held");
    held.describe(
        id,
        vec![Keep::Once, Keep::Chat, Keep::Persona],
        Some("runners".to_owned()),
        Some("works in runners".to_owned()),
    );

    let shown = crate::asking::runner_dispatch(&held.every()[0]);

    assert_eq!(shown.source, crate::asking::AskSource::PoolMove);
    let offered: Vec<(&str, bool)> = shown
        .options
        .iter()
        .map(|one| (one.id.as_str(), one.allows))
        .collect();
    assert_eq!(
        offered,
        vec![
            (crate::asking::APPROVE, true),
            (crate::asking::APPROVE_CHAT, true),
            (crate::asking::APPROVE_PERSONA, true),
            (crate::asking::REFUSE, false),
        ]
    );
    assert!(shown.says.contains("on pool builds"), "{}", shown.says);
    assert!(shown.says.contains("works in runners"), "{}", shown.says);
    let persona = &shown.options[2].label;
    assert!(
        persona.contains("devops") && persona.contains("runners") && persona.contains("builds"),
        "{persona}"
    );
}

#[test]
fn a_move_to_a_pool_whose_answers_were_not_read_offers_approve_and_refuse_in_its_card() {
    let held = RunnerDispatches::default();
    let mut wanted = a_task(4, "t", "b");
    wanted.runs_on = Some(StartChoice::Pool("builds".to_owned()));
    held.note(None, None, wanted, 100).expect("held");

    let shown = crate::asking::runner_dispatch(&held.every()[0]);

    let offered: Vec<&str> = shown.options.iter().map(|one| one.id.as_str()).collect();
    assert_eq!(
        offered,
        vec![crate::asking::APPROVE, crate::asking::REFUSE],
        "Approve once and Refuse, in its card (#9922)"
    );
}

/// **Approve kept for the chat is a rule in Rules I made** (#9922), and its Undo asks again:
/// the chat's next dispatch to that pool waits on the person once more.
#[test]
fn approve_kept_for_the_chat_is_a_rule_whose_undo_asks_again() {
    let held = RunnerDispatches::default();
    let mut wanted = a_task(4, "check prod", "look at the cluster");
    wanted.runs_on = Some(StartChoice::Pool("builds".to_owned()));
    let id = held
        .note(None, Some("devops".to_owned()), wanted, 100)
        .expect("held");
    held.describe(id, vec![Keep::Once, Keep::Chat], None, None);
    let one = held.every()[0].clone();
    held.let_chat_use(4, "builds");

    let rule = kept_rule(
        std::path::Path::new("/projects/shop"),
        &one,
        Keep::Chat,
        200,
    )
    .expect("a kept Approve is a rule");

    assert_eq!(rule.source, "pool-move");
    assert_eq!(rule.session, 4);
    assert_eq!(rule.scope, purlis_core::askrules::Scope::Chat);
    assert_eq!(rule.label, "Approve, and let this chat use pool builds");
    let grant = rule.grant.expect("its Undo takes something away");
    assert!(held.forget_kept(&grant), "the chat's keep is this store's");
    assert!(!held.chat_may_use(4, "builds"), "asked again after Undo");
    assert!(!held.forget_kept(&crate::dispatchgrants::pool_grant_id(
        "devops", "w", "builds"
    )));
}

/// **Approve kept for the persona is a rule too** (#9922), naming the standing grant Settings
/// lists, which its Undo revokes; Approve once is no rule.
#[test]
fn approve_kept_for_the_persona_is_a_rule_naming_its_grant_and_once_is_none() {
    let held = RunnerDispatches::default();
    let mut wanted = a_task(4, "check prod", "look at the cluster");
    wanted.runs_on = Some(StartChoice::Pool("builds".to_owned()));
    let id = held
        .note(None, Some("devops".to_owned()), wanted, 100)
        .expect("held");
    held.describe(
        id,
        vec![Keep::Once, Keep::Chat, Keep::Persona],
        Some("runners".to_owned()),
        None,
    );
    let one = held.every()[0].clone();
    let root = std::path::Path::new("/projects/shop");

    let rule = kept_rule(root, &one, Keep::Persona, 200).expect("a rule");

    assert_eq!(rule.scope, purlis_core::askrules::Scope::Machine);
    assert_eq!(
        rule.label,
        "Approve, and let devops in runners use pool builds"
    );
    assert_eq!(
        rule.grant,
        Some(crate::dispatchgrants::pool_grant_id(
            "devops", "runners", "builds"
        ))
    );
    assert_eq!(kept_rule(root, &one, Keep::Once, 200), None);
}

#[test]
fn a_chat_let_use_a_pool_may_until_it_closes_and_only_that_pool() {
    let held = RunnerDispatches::default();
    held.let_chat_use(4, "builds");
    assert!(held.chat_may_use(4, "builds"));
    assert!(!held.chat_may_use(4, "tests"), "another pool still asks");
    assert!(!held.chat_may_use(5, "builds"), "another chat still asks");
    held.forget(4);
    assert!(!held.chat_may_use(4, "builds"));
}

#[test]
fn a_chat_started_again_keeps_the_pools_it_was_let_use() {
    let held = RunnerDispatches::default();
    held.let_chat_use(4, "builds");
    held.followed(4, 9);
    assert!(held.chat_may_use(9, "builds"));
}

#[test]
fn a_chat_let_use_a_pool_that_is_removed_and_added_again_is_asked_again() {
    let held = RunnerDispatches::default();
    held.let_chat_use(4, "removed-and-back");
    held.let_chat_use(5, "removed-and-back");
    assert!(held.chat_may_use(4, "removed-and-back"));
    pool_gone("removed-and-back");
    assert!(
        !held.chat_may_use(4, "removed-and-back"),
        "a pool of that name added again inherits no yes"
    );
    assert!(!held.chat_may_use(5, "removed-and-back"));
    held.let_chat_use(4, "removed-and-back");
    assert!(held.chat_may_use(4, "removed-and-back"), "a new yes holds");
    assert!(!held.chat_may_use(5, "removed-and-back"));
}

#[test]
fn a_keep_followed_to_a_restarted_chat_ends_with_its_pool_too() {
    let held = RunnerDispatches::default();
    held.let_chat_use(4, "removed-after-restart");
    held.followed(4, 9);
    pool_gone("removed-after-restart");
    assert!(!held.chat_may_use(9, "removed-after-restart"));
}

/// **An approved dispatch stays in its card while it starts** (#9606): its card says the start
/// under way, named by the window's Start, and offers nothing to press; a second Approve, from
/// any window, is refused in words, and so is Refuse. It leaves the list only once its start
/// answers. It was taken out at Approve, so its card went and its tab said it "waits no more"
/// while the start ran for minutes.
#[test]
fn an_approved_dispatch_stays_in_its_card_as_starting_with_nothing_to_press_until_its_start_answers()
 {
    let held = RunnerDispatches::default();
    let mut wanted = a_task(4, "Remote probe 1", "probe the runner");
    wanted.runs_on = Some(StartChoice::Pool("docker-local".to_owned()));
    let id = held
        .note(None, Some("steward".to_owned()), wanted, 100)
        .expect("held");
    held.describe(id, vec![Keep::Once, Keep::Chat], None, None);

    let claim = held.claim(id, "01START").expect("it starts");

    assert_eq!(claim.one().id, id);
    let shown = crate::asking::runner_dispatch(&held.every()[0]);
    assert!(shown.options.is_empty(), "nothing to press while it starts");
    let dispatch = shown.dispatch.expect("its card");
    assert_eq!(dispatch.starting.as_deref(), Some("01START"));
    assert_eq!(dispatch.pool.as_deref(), Some("docker-local"));
    assert_eq!(
        held.claim(id, "01OTHER").map(|_| ()),
        Err(STARTING_ALREADY.to_owned()),
        "a second Approve starts nothing"
    );
    assert!(
        held.refuse(id).is_none(),
        "a dispatch starting is not refused"
    );
    drop(claim);
    assert!(held.every().is_empty(), "its start answered");
}

/// **A dispatch heard from a pool's runner starts on this machine** (#9606): its card's start
/// names no pool, so its steps are said of this machine.
#[test]
fn a_dispatch_from_a_runner_starts_here_so_its_card_names_no_pool() {
    let held = RunnerDispatches::default();
    let id = held
        .note(Some("builds"), None, a_task(4, "t", "b"), 100)
        .expect("held");

    let _claim = held.claim(id, "01START").expect("it starts");

    let dispatch = crate::asking::runner_dispatch(&held.every()[0])
        .dispatch
        .expect("its card");
    assert_eq!(dispatch.pool, None);
    assert_eq!(dispatch.starting.as_deref(), Some("01START"));
}

/// **What waits no more is said only of what waits no more** (#9606): a dispatch already
/// answered, or whose chat closed.
#[test]
fn approve_of_a_dispatch_no_longer_held_says_it_waits_no_more() {
    let held = RunnerDispatches::default();
    assert_eq!(
        held.claim(7, "01START").map(|_| ()),
        Err(WAITS_NO_MORE.to_owned())
    );
}

/// **Undo of a chat's keep follows the chat through a restart** (#9922 review): the keep the
/// restarted chat carries goes too, and an Undo that finds nothing says so.
#[test]
fn undo_of_a_chat_keep_follows_the_chat_through_a_restart() {
    let held = RunnerDispatches::default();
    held.let_chat_use(4, "builds");
    held.followed(4, 9);

    assert!(held.forget_kept(&chat_keep_id(4, "builds")));

    assert!(
        !held.chat_may_use(9, "builds"),
        "the restarted chat is asked again"
    );
    assert!(!held.chat_may_use(4, "builds"));
    assert!(
        !held.forget_kept(&chat_keep_id(4, "builds")),
        "nothing was left to take away"
    );
}

/// **A chat's keep ends with the chat, and names its rule once nothing carries it** (#9922
/// review): a restart carries it on, so the rule stays until the last chat holding it closes.
#[test]
fn a_closed_chats_keep_names_its_rule_once_no_restart_carries_it() {
    let held = RunnerDispatches::default();
    held.let_chat_use(4, "builds");
    held.followed(4, 9);

    assert_eq!(held.forget(4), Vec::<String>::new(), "chat 9 carries it");
    assert_eq!(held.forget(9), vec![chat_keep_id(4, "builds")]);
}

/// **A start claimed and dropped takes its dispatch out** (#9922 review), a panic in the start
/// included, so nothing stays starting for ever; one released waits on the person again.
#[test]
fn a_claimed_start_dropped_takes_the_dispatch_out_even_on_a_panic_and_one_released_waits_again() {
    let held = RunnerDispatches::default();
    let first = held
        .note(None, None, a_task(4, "t", "b"), 100)
        .expect("held");
    let second = held
        .note(None, None, a_task(5, "t", "b"), 100)
        .expect("held");

    let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _claim = held.claim(first, "01START").expect("claimed");
        panic!("the start fell over");
    }));
    held.claim(second, "01START").expect("claimed").release();

    assert!(panicked.is_err());
    let left = held.every();
    assert_eq!(left.len(), 1, "the panicked one is out");
    assert_eq!(left[0].id, second);
    assert_eq!(
        left[0].starting, None,
        "released: it waits on the person again"
    );
}

/// **A held dispatch's name is held to a chat name's length** (#9922 review): a chat's name for
/// its task never pushes what the card says of it out of sight.
#[test]
fn a_held_dispatchs_name_is_capped() {
    let held = RunnerDispatches::default();
    held.note(None, None, a_task(4, &"n".repeat(300), "b"), 100)
        .expect("held");

    assert_eq!(
        held.every()[0].wanted.name.chars().count(),
        purlis_core::reopen::MOST_LABEL
    );
}

/// **A kept Approve's rule names its request** (#9922 review): the pool, as a host's rule
/// names its host, never an empty request.
#[test]
fn a_kept_approves_rule_names_the_pool_as_its_request() {
    let held = RunnerDispatches::default();
    let mut wanted = a_task(4, "t", "b");
    wanted.runs_on = Some(StartChoice::Pool("builds".to_owned()));
    let id = held
        .note(None, Some("devops".to_owned()), wanted, 100)
        .expect("held");
    held.describe(id, vec![Keep::Once, Keep::Chat], None, None);

    let rule = kept_rule(
        std::path::Path::new("/projects/shop"),
        &held.every()[0],
        Keep::Chat,
        200,
    )
    .expect("a rule");

    assert_eq!(rule.request, r#"["pool-move","builds"]"#);
}

/// **What waits for the person, and what starts, is kept for a restart to tell its chat** (#9928):
/// the record follows the held dispatches, a claimed start as starting, and empties as they end.
#[test]
fn what_is_held_and_what_starts_is_kept_for_a_restart_to_tell_its_chat() {
    let dir = tempfile::tempdir().unwrap();
    let record = std::sync::Arc::new(crate::dispatchlost::Record::new(
        dir.path().to_path_buf(),
        std::sync::Arc::new(|session| Some(format!("CHAT{session}"))),
    ));
    record.told(|_| None);
    let held = RunnerDispatches::default();
    held.keep_record_in(std::sync::Arc::clone(&record));
    let path = crate::dispatchlost::path_of(dir.path());
    let kept = || std::fs::read_to_string(&path).unwrap_or_default();

    let id = held
        .note(None, None, a_move(4, "builds"), 100)
        .expect("held");
    assert!(kept().contains("\"CHAT4\""), "{}", kept());
    assert!(kept().contains("\"starting\": false"), "{}", kept());

    let claim = held.claim(id, "start").expect("claimed");
    assert!(kept().contains("\"starting\": true"), "{}", kept());
    drop(claim);
    assert!(!path.exists(), "nothing waits or starts: {}", kept());

    // A start that goes on behind its command's answer is kept as one, until it is over (#10245).
    let behind = held.starts_behind(&a_move(4, "builds"), Some("builds".to_owned()));
    assert!(held.every().is_empty(), "nothing for the person to answer");
    assert!(kept().contains("\"CHAT4\""), "{}", kept());
    assert!(kept().contains("\"builds\""), "{}", kept());
    assert!(kept().contains("\"starting\": true"), "{}", kept());
    held.start_over(behind);
    assert!(!path.exists(), "nothing waits or starts: {}", kept());
}
