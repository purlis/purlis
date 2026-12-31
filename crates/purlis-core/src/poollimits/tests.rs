// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;
use serde_json::json;

#[test]
fn every_limit_has_a_default_within_its_checks_and_a_recorded_measurement() {
    for limit in all() {
        assert_eq!(limit.id.limit().key, limit.key, "{limit:?} is out of order");
        assert_eq!(of_key(limit.key), Some(limit));
        assert_eq!(limit.check(limit.default, None), Ok(()), "{}", limit.key);
        let Measurement {
            on,
            found,
            chosen_because,
        } = limit.measured;
        for said in [on, found, chosen_because] {
            assert!(!said.trim().is_empty(), "{} has no measurement", limit.key);
        }
    }
}

/// The list says what a pool holds when nothing is set, so neither can drift from the other.
#[test]
fn the_limits_shaping_a_runner_default_to_what_a_runner_is_made_with() {
    let made = crate::dockerpool::Limits::default();
    assert_eq!(LimitId::Cpus.limit().default, u64::from(made.millicpus()));
    assert_eq!(LimitId::Memory.limit().default, made.memory_mib());
    assert_eq!(LimitId::Processes.limit().default, u64::from(made.pids()));
    assert_eq!(LimitId::Tmp.limit().default, made.tmp_mib());
    assert_eq!(
        LimitId::SuspendAfter.limit().default * 60,
        crate::dockerpool::SUSPEND_AFTER.as_secs()
    );
    assert_eq!(
        LimitId::SuspendAfter.limit().most * 60,
        crate::dockerpool::MOST_SUSPEND_AFTER.as_secs()
    );
}

#[test]
fn cpus_are_typed_as_a_person_writes_them_and_held_in_thousandths() {
    let cpus = LimitId::Cpus.limit();
    assert_eq!(cpus.check_typed("1.5", None), Ok(1500));
    assert_eq!(cpus.check_typed(" 2 ", None), Ok(2000));
    assert_eq!(cpus.check_typed(".25", None), Ok(250));
    for bad in ["", ".", "1.2345", "1,5", "-1", "1e3", "0"] {
        assert!(cpus.check_typed(bad, None).is_err(), "{bad:?}");
    }
    assert_eq!(cpus.unit.said(1000), "1 CPU");
    assert_eq!(cpus.unit.said(1500), "1.5 CPUs");
    assert_eq!(cpus.unit.said(2000), "2 CPUs");
}

/// #9343 (R-021, R-023): each value in force says where it comes from: purlis's default, the
/// team's, the person, the team holding the person's to what it allows, or a value in the
/// file its limit can't be.
#[test]
fn a_limit_in_force_says_where_it_comes_from() {
    let id = LimitId::CodeSize;
    let ours = Chosen::default();
    assert_eq!(ours.from_said(id, &[]), "the default");
    assert_eq!(ours.with(id, Some(2048)).from_said(id, &[]), "set by you");
    let team = serde_json::json!({"codeSize": {"default": 512, "highest": 1000}});
    let by_team = Chosen::default().under_team(Some(&team));
    assert_eq!(by_team.from_said(id, &[]), "the team's default");
    assert_eq!(
        by_team.with(id, Some(2048)).from_said(id, &[]),
        "set by you, held to what this pool allows"
    );
    let refused = [RefusedValue {
        limit: id,
        held: serde_json::json!("lots"),
        why: "Largest code sent to a runner is a whole number".to_owned(),
    }];
    assert_eq!(
        ours.from_said(id, &refused),
        "could not be read, so the default"
    );
    assert_eq!(
        ours.from_said(LimitId::CodeSendTime, &refused),
        "the default",
        "a refused value is said on its own limit alone"
    );
}

/// The defaults hold what was measured, so an ordinary profile starts with no change.
#[test]
fn the_defaults_hold_the_largest_real_profile_measured() {
    assert!(LimitId::ProfileSize.limit().default >= 58);
    assert!(LimitId::ProfileFiles.limit().default >= 2901);
}

#[test]
fn a_value_is_refused_outside_what_a_limit_can_be_and_above_the_highest_allowed() {
    let size = LimitId::ProfileSize.limit();
    assert_eq!(size.check(1, None), Ok(()));
    assert_eq!(size.check(1024, None), Ok(()));
    let low = size.check(0, None).unwrap_err();
    assert!(low.contains("at least 1 MiB"), "{low}");
    assert!(size.check(1025, None).is_err());
    assert_eq!(size.check(512, Some(512)), Ok(()));
    let high = size.check(513, Some(512)).unwrap_err();
    assert!(high.contains("at most 512 MiB on this pool"), "{high}");
}

#[test]
fn what_a_person_types_is_a_value_or_the_same_refusal_as_the_file_gets() {
    let size = LimitId::ProfileSize.limit();
    assert_eq!(size.check_typed(" 256 ", None), Ok(256));
    for not_a_number in [
        "",
        "  ",
        "1.5",
        "-1",
        "+1",
        "1e3",
        "12a",
        "\u{663}",
        "99999999999999999999",
    ] {
        let why = size.check_typed(not_a_number, None).unwrap_err();
        assert!(why.contains("whole number"), "{not_a_number:?}: {why}");
    }
    assert_eq!(size.check_typed("0", None), size.check(0, None).map(|()| 0));
    assert_eq!(
        size.check_typed("513", Some(512)),
        size.check(513, Some(512)).map(|()| 513)
    );
}

/// Q12: the window's word is "limit", so nothing the list says reaches it as another.
#[test]
fn nothing_the_list_says_calls_a_limit_a_timeout_a_quota_or_config() {
    let mut said: Vec<String> = Group::ALL
        .iter()
        .flat_map(|group| [group.plain().to_owned(), group.help().to_owned()])
        .collect();
    said.extend(
        [TakesEffect::NextAttempt, TakesEffect::NextReplacement].map(|one| one.said().to_owned()),
    );
    for limit in all() {
        said.push(limit.plain.to_owned());
        said.push(limit.check(0, None).unwrap_err());
        said.push(limit.check(limit.most, Some(1)).unwrap_err());
        said.push(limit.check_typed("x", None).unwrap_err());
        said.push(limit.hit(limit.default, limit.default + 1, None).said());
    }
    for line in said {
        let lower = line.to_lowercase();
        for word in ["timeout", "time out", "quota", "config"] {
            assert!(!lower.contains(word), "{line}");
        }
    }
}

/// The page draws these, so a new group can't reach it without a heading and a line.
#[test]
fn every_group_and_every_way_of_taking_effect_says_itself() {
    for group in Group::ALL {
        assert!(!group.plain().is_empty() && !group.help().is_empty());
    }
    for limit in all() {
        assert!(Group::ALL.contains(&limit.group), "{}", limit.key);
        assert!(limit.takes_effect.said().starts_with("Applies "));
    }
}

#[test]
fn a_suggestion_is_what_is_needed_with_a_margin_rounded_up() {
    let table = [
        // A quarter over, then the next 16 MiB.
        (LimitId::ProfileSize, 150, None, Some(192)),
        // The least margin is one step.
        (LimitId::ProfileSize, 20, None, Some(48)),
        (LimitId::ProfileFiles, 9000, None, Some(11_264)),
        // Stops at the highest allowed, which still holds what is needed.
        (LimitId::ProfileSize, 150, Some(160), Some(160)),
        (LimitId::ProfileFiles, 60_000, None, Some(65_536)),
        // No value holds it: nothing to suggest.
        (LimitId::ProfileSize, 170, Some(160), None),
        (LimitId::ProfileSize, 2000, None, None),
    ];
    for (id, needed, highest, wanted) in table {
        assert_eq!(
            id.limit().hit(128, needed, highest).suggested,
            wanted,
            "{id:?} {needed} {highest:?}"
        );
    }
}

/// A wait is doubled, up to what it can be; at the top nothing raises it (Q9, Q8).
#[test]
fn a_suggestion_for_a_wait_is_double_it_and_never_past_the_most() {
    let table = [
        (LimitId::CodeSendTime, 10, None, Some(20)),
        (LimitId::SignInWait, 15, None, Some(30)),
        (LimitId::VouchWait, 5, None, Some(10)),
        (LimitId::AnswerWait, 30, None, Some(60)),
        (LimitId::AnswerWait, 400, None, Some(600)),
        (LimitId::AnswerWait, 600, None, None),
        // Stops at the highest allowed, and at it offers nothing.
        (LimitId::VouchWait, 5, Some(8), Some(8)),
        (LimitId::VouchWait, 8, Some(8), None),
    ];
    for (id, in_force, highest, wanted) in table {
        assert_eq!(
            id.limit().waited(in_force, highest).suggested,
            wanted,
            "{id:?} {in_force} {highest:?}"
        );
    }
}

#[test]
fn a_wait_run_out_says_its_limit_and_what_to_raise_it_to() {
    let said = LimitId::CodeSendTime.limit().waited(10, None).said();
    assert_eq!(
        said,
        "it took longer than this pool's limit of 10 minutes (Longest code send): raise it \
         to 20 minutes"
    );
    let top = LimitId::AnswerWait.limit().waited(600, None).said();
    assert!(top.contains("the most it can be"), "{top}");
    assert!(!top.contains("raise it"), "{top}");
}

/// An offer is what the attempt refused was hit on (spec #4275).
#[test]
fn an_attempt_has_the_limits_it_hit_and_no_other_attempts() {
    let hit = LimitId::CodeSize.limit().hit(1024, 1500, None);
    let said = hit_on("before-any-attempt", hit);

    let (words, refused) = attempt(|| format!("the code did not reach the runner: {said}"));
    assert!(words.contains(&said));
    assert_eq!(refused, None, "the same words, from no hit of this attempt");

    let (_, refused) = attempt(|| hit_on("builds", hit));
    assert_eq!(
        refused,
        Some(Refused {
            pool: "builds".to_owned(),
            hits: vec![hit],
        })
    );
    assert_eq!(attempt(|| ()).1, None, "and the next attempt starts empty");
}

#[test]
fn a_limit_counts_once_in_an_attempt_and_the_pool_last_refused_on_is_its_pool() {
    let code = |needed| LimitId::CodeSize.limit().hit(1024, needed, None);
    let wait = LimitId::AnswerWait.limit().waited(20, None);
    let (_, refused) = attempt(|| {
        let _ = hit_on("left", wait);
        let _ = hit_on("builds", code(1500));
        let _ = hit_on("builds", wait);
        let _ = hit_on("builds", code(1600));
    });
    let refused = refused.expect("it hit limits");
    assert_eq!(refused.pool, "builds");
    assert_eq!(refused.hits, vec![wait, code(1600)]);
}

#[test]
fn an_attempt_inside_another_keeps_its_hits_to_itself() {
    let hit = LimitId::CodeSize.limit().hit(1024, 1500, None);
    let wait = LimitId::AnswerWait.limit().waited(20, None);
    let (inner, outer) = attempt(|| {
        let _ = hit_on("outer", wait);
        let inner = attempt(|| hit_on("inner", hit)).1;
        let _ = hit_on("outer", wait);
        inner
    });
    assert_eq!(inner.expect("its own").pool, "inner");
    assert_eq!(outer.expect("its own").hits, vec![wait]);
}

#[test]
fn a_hit_on_another_thread_reaches_no_attempt_here() {
    let hit = LimitId::CodeSize.limit().hit(1024, 1500, None);
    let (_, refused) = attempt(|| {
        std::thread::spawn(move || hit_on("elsewhere", hit))
            .join()
            .unwrap()
    });
    assert_eq!(refused, None);
}

/// #4281: a fixed limit says why and what to do instead, and has no way to be changed.
#[test]
fn a_fixed_limit_says_why_and_what_instead_and_is_no_limit_that_can_change() {
    for limit in fixed() {
        assert!(of_key(limit.key).is_none(), "{}", limit.key);
        assert!(!limit.why.is_empty() && !limit.instead.is_empty());
        let said = limit.said();
        assert!(said.contains("fixed") && said.contains("Instead"), "{said}");
        let lower = format!("{} {said}", limit.plain).to_lowercase();
        for word in ["timeout", "time out", "quota", "config", "raise"] {
            assert!(!lower.contains(word), "{lower}");
        }
    }
}

/// A wait set and left unset, as what it is held to.
#[test]
fn only_a_time_is_a_length_of_time() {
    use std::time::Duration;
    assert_eq!(Unit::Minutes.as_time(2), Some(Duration::from_secs(120)));
    assert_eq!(Unit::Seconds.as_time(2), Some(Duration::from_secs(2)));
    assert_eq!(Unit::Mib.as_time(2), None);
    let set = Chosen::default().with(LimitId::AnswerWait, Some(45));
    assert_eq!(set.wait(LimitId::AnswerWait), Some(Duration::from_secs(45)));
    assert_eq!(
        set.wait(LimitId::VouchWait),
        Some(Duration::from_secs(20 * 60))
    );
    assert_eq!(set.wait(LimitId::CodeSize), None);
}

/// Only a cluster pool waits to be vouched for, and the answer wait is under Advanced.
#[test]
fn the_vouch_wait_is_a_cluster_pools_and_only_the_answer_wait_is_advanced() {
    for limit in all() {
        assert_eq!(
            limit.clusters_only,
            limit.id as usize == LimitId::VouchWait as usize
        );
        assert_eq!(
            limit.advanced,
            limit.id as usize == LimitId::AnswerWait as usize
        );
    }
}

/// The waits still kept beside what they hold are what the list says.
#[test]
fn the_defaults_of_the_waits_are_the_waits_in_the_code() {
    use crate::pools::VOUCHED_WITHIN;
    use crate::profilestore::sign_in::driven::LONGEST;
    let default = |id: LimitId| id.limit().unit.as_time(id.limit().default);
    assert_eq!(default(LimitId::SignInWait), Some(LONGEST));
    assert_eq!(default(LimitId::VouchWait), Some(VOUCHED_WITHIN));
}

/// What the list says a runner's end takes is what it takes.
#[test]
fn the_largest_code_is_what_a_runners_end_takes() {
    use purlis_session_protocol::code;
    let size = LimitId::CodeSize.limit();
    assert_eq!(size.most << 20, code::HIGHEST_BUNDLE_BYTES);
    let time = LimitId::CodeSendTime.limit();
    assert_eq!(time.most * 60, code::LONGEST_TRANSFER_SECS);
}

/// #10847: a new pool takes the 1167 MiB a send of purlis itself needed on 2026-12-28, with the
/// margin a raise would have offered, and the desktop keeps a send that large to resume it.
#[test]
fn a_new_pool_takes_a_large_real_repository_and_a_send_of_it_can_be_resumed() {
    let size = LimitId::CodeSize.limit();
    let raised_to = size.hit(1024, 1167, None).suggested.unwrap();
    assert!(size.default >= raised_to, "{raised_to}");
    assert!(size.default << 20 <= crate::codelink::kept::MOST_BYTES);
}

/// **#5175**: raising the limit can't help a profile over what an older runner takes, so it
/// says the runner's version holds it, and what does help.
#[test]
fn a_hit_at_an_older_runners_highest_says_its_version_holds_it_and_what_helps() {
    let hit = Chosen::default().hit(LimitId::ProfileSize, 120, 212, Some(120));
    assert!(hit.older_runner);
    assert_eq!(hit.suggested, None);
    assert_eq!(
        hit.said(),
        "it needs 212 MiB, and this pool's runner runs an older purlis, which takes at most \
         120 MiB (Most a profile may send: size): a runner on the current image takes more, \
         or send less"
    );
}

/// **#5175**: a new runner is offered only where it would take what is needed.
#[test]
fn a_hit_a_new_runner_would_not_hold_either_names_no_older_runner() {
    let over_what_it_can_be = Chosen::default().hit(LimitId::ProfileSize, 120, 1500, Some(120));
    assert!(!over_what_it_can_be.older_runner);
    assert!(
        over_what_it_can_be
            .said()
            .contains("send less than 120 MiB"),
        "{}",
        over_what_it_can_be.said()
    );
    // A wait has its own words, which say nothing of a runner's version.
    let waited = Chosen::default().waited(LimitId::CodeSendTime, 10, Some(10));
    assert!(!waited.older_runner);
}

/// **#5175**: where a value of the limit still helps, that is what it offers.
#[test]
fn a_hit_a_raised_limit_holds_offers_that_on_an_older_runner_too() {
    let hit = Chosen::default().hit(LimitId::ProfileSize, 64, 100, Some(120));
    assert!(!hit.older_runner);
    assert_eq!(hit.suggested, Some(120));
    assert!(hit.said().contains("raise it to 120 MiB"), "{}", hit.said());
}

/// **#5175**: no older runner, no word of one.
#[test]
fn a_hit_at_what_the_limit_can_be_names_no_runner() {
    let hit = Chosen::default().hit(LimitId::ProfileFiles, 65_536, 70_000, None);
    assert!(!hit.older_runner);
    assert!(
        hit.said().contains("more than this limit can be"),
        "{}",
        hit.said()
    );
}

#[test]
fn a_hit_says_what_is_needed_the_limit_and_the_value_to_raise_it_to() {
    let said = LimitId::ProfileSize.limit().hit(128, 150, None).said();
    assert_eq!(
        said,
        "it needs 150 MiB, over this pool's limit of 128 MiB (Most a profile may send: \
         size): raise it to 192 MiB"
    );
    let none = LimitId::ProfileFiles.limit().hit(8192, 70_000, None).said();
    assert!(none.contains("send less than 65536 files"), "{none}");
    assert!(!none.contains("raise it"), "{none}");
}

#[test]
fn an_unset_value_follows_the_default_and_a_set_one_is_kept_and_marked() {
    let unset = Chosen::default();
    assert_eq!(unset.get(LimitId::ProfileSize), None);
    assert_eq!(unset.in_force(LimitId::ProfileSize), 128);

    let set = unset.with(LimitId::ProfileSize, Some(128));
    assert_eq!(set.get(LimitId::ProfileSize), Some(128), "the person's own");
    assert_eq!(set.with(LimitId::ProfileSize, None), unset, "a reset");
}

#[test]
fn a_row_holds_only_the_values_set() {
    let chosen = Chosen::default().with(LimitId::ProfileFiles, Some(9000));
    let mut row = json!({"name": "builds"});
    chosen.to_row(&mut row);
    assert_eq!(row, json!({"name": "builds", "profileFiles": 9000}));
    assert_eq!(
        Chosen::read_row(row.as_object().unwrap(), PoolKind::Cluster, "team"),
        (chosen, Vec::new())
    );
}

/// #4287: what the team set is the default, the top, and what a suggestion stops at.
#[test]
fn a_teams_default_and_highest_hold_and_a_suggestion_stops_at_the_highest() {
    let team = json!({
        "signInWait": {"default": 10, "highest": 40},
        "profileSize": {"highest": 160},
    });
    let chosen = Chosen::default().under_team(Some(&team));
    assert_eq!(chosen.in_force(LimitId::SignInWait), 10);
    assert_eq!(chosen.team_highest(LimitId::SignInWait), Some(40));
    // A value kept from before the team lowered it holds to it.
    let high = chosen.with(LimitId::SignInWait, Some(100));
    assert_eq!(high.in_force(LimitId::SignInWait), 40);
    assert_eq!(
        high.get(LimitId::SignInWait),
        Some(100),
        "still the person's"
    );

    let hit = chosen.waited(LimitId::SignInWait, 30, None);
    assert_eq!(hit.suggested, Some(40));
    let top = chosen.waited(LimitId::SignInWait, 40, None);
    assert_eq!(top.suggested, None);
    assert!(
        top.said().contains("team that defines this pool"),
        "{}",
        top.said()
    );
    assert!(
        top.said().contains("its Pool in the cluster"),
        "{}",
        top.said()
    );

    let over = chosen.hit(LimitId::ProfileSize, 128, 170, None);
    assert_eq!(over.suggested, None);
    assert!(
        over.said().contains("team that defines this pool"),
        "{}",
        over.said()
    );

    assert!(over.said().contains("at most 160 MiB"), "{}", over.said());

    // Only a highest set: the default holds to it.
    let low = Chosen::default().under_team(Some(&json!({"profileSize": {"highest": 64}})));
    assert_eq!(low.default_of(LimitId::ProfileSize), 64);
    assert!(low.default_by_team(LimitId::ProfileSize));

    // A highest below what the limit can be holds at the least; the vouch wait is no Pool's.
    let odd = Chosen::default().under_team(Some(&json!({
        "answerWait": {"highest": 3},
        "vouchWait": {"default": 60, "highest": 60},
        "memory": {"highest": 1024},
    })));
    assert_eq!(odd.team_highest(LimitId::Memory), None);
    assert_eq!(odd.team_highest(LimitId::AnswerWait), Some(5));
    assert_eq!(odd.in_force(LimitId::VouchWait), 20);
    assert_eq!(odd.team_highest(LimitId::VouchWait), None);

    // An older runner's lower top is no team's.
    let older = chosen.waited(LimitId::SignInWait, 10, Some(10));
    assert!(!older.by_team);

    let why = LimitId::SignInWait.limit().check(41, Some(40)).unwrap_err();
    assert!(why.contains("team that defines this pool"), "{why}");
}

/// The person's ruling of 2026-11-01: a team's default only lowers unasked. A higher one is an
/// offer, on the page and on a hit, and holds nothing until the person sets it.
#[test]
fn a_teams_higher_default_is_an_offer_and_raises_nothing() {
    let team = json!({"profileSize": {"default": 256, "highest": 512}});
    let chosen = Chosen::default().under_team(Some(&team));
    assert_eq!(
        chosen.in_force(LimitId::ProfileSize),
        128,
        "purlis's default holds"
    );
    assert_eq!(chosen.default_of(LimitId::ProfileSize), 128);
    assert!(!chosen.default_by_team(LimitId::ProfileSize));
    assert_eq!(chosen.team_suggests(LimitId::ProfileSize), Some(256));

    // Offered where it holds what is needed; the usual suggestion where it doesn't.
    let hit = chosen.hit(LimitId::ProfileSize, 128, 150, None);
    assert_eq!(hit.suggested, Some(256));
    assert!(hit.team_suggested);
    assert!(hit.said().contains("raise it to 256 MiB"), "{}", hit.said());
    let more = chosen.hit(LimitId::ProfileSize, 128, 300, None);
    assert_eq!(more.suggested, Some(384));
    assert!(!more.team_suggested);

    // Once the person is there, nothing is offered.
    let set = chosen.with(LimitId::ProfileSize, Some(256));
    assert_eq!(set.in_force(LimitId::ProfileSize), 256);
    assert_eq!(set.team_suggests(LimitId::ProfileSize), None);

    // A lower one holds with no prompt, and offers nothing.
    let lower = Chosen::default().under_team(Some(&json!({"profileSize": {"default": 64}})));
    assert_eq!(lower.in_force(LimitId::ProfileSize), 64);
    assert_eq!(lower.team_suggests(LimitId::ProfileSize), None);
}

/// A Pool can't make a limit more than purlis carries, and what it set round-trips a row.
#[test]
fn what_a_team_set_is_checked_as_read_and_round_trips() {
    let team = json!({
        "signInWait": {"default": 5000, "highest": 100000},
        "codeSize": {"default": 2048, "highest": 1024},
        "answerWait": {"default": "lots", "highest": 90},
        "nothing": {"default": 1},
    });
    let chosen = Chosen::default().under_team(Some(&team));
    assert_eq!(chosen.in_force(LimitId::SignInWait), 15, "purlis's default");
    assert_eq!(chosen.team_highest(LimitId::SignInWait), None);
    assert_eq!(
        chosen.in_force(LimitId::CodeSize),
        1024,
        "a default over the top"
    );
    assert_eq!(chosen.team_highest(LimitId::AnswerWait), Some(90));
    let mut row = json!({});
    chosen.team_to_row(&mut row);
    assert_eq!(
        Chosen::default().under_team(row.get("teamLimits")),
        chosen,
        "{row}"
    );
    let mut none = json!({});
    Chosen::default().team_to_row(&mut none);
    assert_eq!(none, json!({}), "nothing written for a pool with none");
}

/// #4381: a bad value costs that limit alone, and the file's refusal is the command's and the
/// window's, word for word.
#[test]
fn a_bad_value_in_a_row_refuses_that_limit_alone_in_the_checks_own_words() {
    let size = LimitId::ProfileSize.limit();
    for (bad, typed) in [
        (json!(0), "0"),
        (json!(1025), "1025"),
        (json!("128"), "x"),
        (json!(1.5), "1.5"),
        (json!(-1), "-1"),
    ] {
        let row = json!({"profileSize": bad, "profileFiles": 9000});
        let (chosen, refused) =
            Chosen::read_row(row.as_object().unwrap(), PoolKind::Cluster, "team");
        assert_eq!(chosen.get(LimitId::ProfileSize), None, "{bad}");
        assert_eq!(chosen.in_force(LimitId::ProfileSize), size.default);
        assert_eq!(chosen.get(LimitId::ProfileFiles), Some(9000), "{bad}");
        assert_eq!(refused.len(), 1, "{bad}");
        assert_eq!(refused[0].held, bad);
        assert_eq!(Err(refused[0].why.clone()), size.check_typed(typed, None));
        assert!(refused[0].said().contains("follows the default"));
    }
}

#[test]
fn a_docker_pools_row_refuses_only_the_limit_only_a_cluster_pool_has() {
    let row = json!({"vouchWait": 10, "answerWait": 45});
    let row = row.as_object().unwrap();
    let (chosen, refused) = Chosen::read_row(row, PoolKind::Docker, "builds");
    assert_eq!(chosen.get(LimitId::VouchWait), None);
    assert_eq!(chosen.get(LimitId::AnswerWait), Some(45));
    assert_eq!(
        Some(refused[0].why.clone()),
        LimitId::VouchWait
            .limit()
            .not_on(PoolKind::Docker, "builds")
    );
    let (on_a_cluster, none) = Chosen::read_row(row, PoolKind::Cluster, "team");
    assert_eq!(on_a_cluster.get(LimitId::VouchWait), Some(10));
    assert!(none.is_empty());
}

/// **A profile may send a Docker pool's runner at most half its memory** (#4396): the runner
/// holds it in memory as it keeps it. Every surface reads the one highest, so a value the
/// runner couldn't hold is refused as it is typed, and one kept from before holds to it.
#[test]
fn a_profile_may_send_a_docker_runner_at_most_half_its_memory() {
    let small = Chosen::default()
        .with(LimitId::Memory, Some(1024))
        .on_a_runner_of(1024);
    assert_eq!(small.highest(LimitId::ProfileSize), Some(512));
    assert_eq!(small.check(LimitId::ProfileSize, 512), Ok(()));
    let refused = small.check(LimitId::ProfileSize, 513).unwrap_err();
    assert!(refused.contains("at most 512 MiB"), "{refused}");
    assert!(refused.contains("1024 MiB of memory"), "{refused}");
    assert!(refused.contains("Raise Memory"), "{refused}");
    assert!(small.check_typed(LimitId::ProfileSize, "600").is_err());

    let kept_from_before = small.with(LimitId::ProfileSize, Some(1000));
    assert_eq!(kept_from_before.in_force(LimitId::ProfileSize), 512);
    let said = kept_from_before
        .over_highest_said(LimitId::ProfileSize)
        .unwrap();
    assert!(said.contains("half of it"), "{said}");
    assert_eq!(small.over_highest_said(LimitId::ProfileSize), None);

    // Only what a profile sends is held to it, and a default runner holds the most it can be.
    assert_eq!(small.highest(LimitId::ProfileFiles), None);
    assert_eq!(small.highest(LimitId::CodeSize), None);
    let default = Chosen::default().on_a_runner_of(LimitId::Memory.limit().default);
    assert_eq!(default.highest(LimitId::ProfileSize), None);
    // The least memory a runner can have still holds what a profile sends by default.
    let least = Chosen::default().on_a_runner_of(LimitId::Memory.limit().least);
    assert!(least.in_force(LimitId::ProfileSize) >= LimitId::ProfileSize.limit().default);
    // A cluster pool's runner is shaped in its cluster: this machine holds it to nothing.
    assert_eq!(Chosen::default().highest(LimitId::ProfileSize), None);
}

/// **A profile over what its runner's memory holds says what Memory to set** (#4396), and
/// offers no size the runner couldn't hold; within it, the offer is a size as before.
#[test]
fn a_profile_over_what_its_runner_holds_says_what_memory_to_set() {
    let small = Chosen::default()
        .with(LimitId::Memory, Some(1024))
        .on_a_runner_of(1024);
    let over = small.hit(LimitId::ProfileSize, 512, 700, None);
    assert_eq!(over.suggested, None);
    assert_eq!(over.runner_memory, Some(1024));
    assert!(!over.by_team);
    let said = over.said();
    assert!(
        said.contains("raise this pool's Memory to 1536 MiB and replace its runner"),
        "{said}"
    );

    let within = small.hit(LimitId::ProfileSize, 128, 300, None);
    assert_eq!(within.suggested, Some(384));
    assert!(
        within.said().ends_with("raise it to 384 MiB"),
        "{}",
        within.said()
    );

    // A team's highest below it is the team's to say.
    let team = small.under_team(Some(&json!({"profileSize": {"highest": 160}})));
    let over_team = team.hit(LimitId::ProfileSize, 160, 300, None);
    assert!(over_team.by_team);
    assert_eq!(over_team.runner_memory, None);

    // Past what the limit can be at all, no Memory would hold it.
    let past = small.hit(LimitId::ProfileSize, 512, 1500, None);
    assert_eq!(past.runner_memory, None);
    assert!(!past.said().contains("Memory"), "{}", past.said());
}

/// **Where Memory is raised and the runner waits to be replaced** (#4396), every word says to
/// replace it, never to raise Memory again.
#[test]
fn a_runner_made_with_less_memory_than_its_pool_says_to_replace_it() {
    let waiting = Chosen::default()
        .with(LimitId::Memory, Some(4096))
        .on_a_runner_of(1024);
    assert_eq!(waiting.highest(LimitId::ProfileSize), Some(512));
    let refused = waiting.check(LimitId::ProfileSize, 600).unwrap_err();
    assert!(refused.contains("Replace the runner"), "{refused}");
    assert!(!refused.contains("Raise Memory"), "{refused}");
    let page = waiting.highest_said(LimitId::ProfileSize).unwrap();
    assert!(page.contains("4096 MiB of Memory applies then"), "{page}");

    let said = waiting.hit(LimitId::ProfileSize, 512, 700, None).said();
    assert!(
        said.contains("replace its runner, which then has this pool's 4096 MiB of Memory"),
        "{said}"
    );
    // Where the pool's Memory would not hold it either, raising it is still the way.
    let short = Chosen::default()
        .with(LimitId::Memory, Some(1200))
        .on_a_runner_of(1024);
    let said = short.hit(LimitId::ProfileSize, 512, 700, None).said();
    assert!(
        said.contains("raise this pool's Memory to 1536 MiB"),
        "{said}"
    );
}
