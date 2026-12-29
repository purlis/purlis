// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;
use std::cell::RefCell;

fn work() -> onrunner::Kept {
    onrunner::Kept {
        name: "work".to_owned(),
        harness: "claude".to_owned(),
        sandbox_only: false,
        pinned: None,
        settings_in: None,
        limits: Default::default(),
        highest: Default::default(),
        mcp_state: None,
    }
}

/// **A wait let go everywhere tells each project whose wait went** (#4228), and nothing is told
/// where none did.
#[test]
fn a_wait_let_go_everywhere_tells_each_project_it_went_from() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config");
    let store = profilestore::Homes::at(&config, &dir.path().join("data"));
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let env = |_: &str| -> Option<String> { None };
    profilestore::create(
        &store,
        "work",
        "claude",
        &profilestore::MachineSettings {
            home: &home,
            env: &env,
        },
        1,
    )
    .expect("made");
    let (one, two) = (dir.path().join("one"), dir.path().join("two"));
    for root in [&one, &two] {
        onrunner::ready_on(&config, root, "tells", "work", &|_| {
            Ok(Some(Standing::SignedOut))
        })
        .unwrap_err();
    }

    let told = RefCell::new(Vec::new());
    let_go_telling("tells", "work", |went| told.borrow_mut().extend(went));
    let mut told = told.into_inner();
    told.sort();
    assert_eq!(told, [one, two]);

    let_go_telling("tells", "work", |_| panic!("none was left to tell"));
}

/// **A pool not shown to be the person's own is sent nothing** (#2049, D-2049-5): keeping a
/// profile there answers that the runner is its own to say, and reads nothing of the pool, so a
/// config home that holds none is never asked.
#[test]
fn a_pool_not_shown_to_be_owned_is_sent_nothing_and_is_its_own_to_say() {
    let config = tempfile::tempdir().unwrap();

    let said = keep_on_as(
        Err("DOCKER_HOST names tcp://builds:2375".to_owned()),
        &config.path().join("nowhere"),
        "builds",
        &work(),
        Waking::No,
    );

    assert_eq!(said, Ok(None));
}

/// **A pool not shown to be owned is sent no setting, and none is read** (#3448): a profile
/// whose settings could not be read at all (larger than a link carries) is the runner's own to
/// say there, so nothing of its folder was read.
#[test]
fn a_pool_not_shown_to_be_owned_is_sent_no_setting_and_none_is_read() {
    let config = tempfile::tempdir().unwrap();
    let settings = tempfile::tempdir().unwrap();
    std::fs::write(
        settings.path().join("settings.json"),
        vec![b' '; onrunner::MOST_SETTINGS_BYTES + 1],
    )
    .unwrap();
    let kept = onrunner::Kept {
        settings_in: Some(settings.path().to_path_buf()),
        ..work()
    };
    assert!(onrunner::to_send(&kept).is_err(), "reading it would refuse");

    let said = keep_on_as(
        Err("DOCKER_HOST names tcp://builds:2375".to_owned()),
        &config.path().join("nowhere"),
        "builds",
        &kept,
        Waking::Yes,
    );

    assert_eq!(said, Ok(None));
}

/// The same keep on a pool shown to be the person's own goes on to the pool, and is refused
/// where this machine keeps no such pool.
#[test]
fn on_an_owned_pool_it_goes_on_to_the_pool() {
    let config = tempfile::tempdir().unwrap();

    let said = keep_on_as(
        Ok(Yours::Docker(PathBuf::from("/var/run/docker.sock"))),
        config.path(),
        "builds",
        &work(),
        Waking::No,
    );

    assert!(said.is_err(), "{said:?}");
}

/// **Only signed in counts for a watcher** (#4009): every other answer keeps the Ask.
#[test]
fn only_a_signed_in_answer_says_signed_in() {
    assert!(says_signed_in(&Ok(Some(Standing::SignedIn))));
    for said in [
        Ok(Some(Standing::SignedOut)),
        Ok(Some(Standing::CannotTell)),
        Ok(Some(Standing::Fetching)),
        Ok(None),
        Err("the runner did not answer".to_owned()),
    ] {
        assert!(!says_signed_in(&said), "{said:?}");
    }
}

/// **A profile off this machine or off the pool, or a pool removed, is gone for a watcher**; a
/// pool naming none keeps every profile, and what cannot be read is not gone.
#[test]
fn a_watched_profile_is_there_until_it_is_taken_away() {
    let none = || -> Result<Vec<profilestore::MachineProfile>, String> { Ok(Vec::new()) };
    let unread = || -> Result<Vec<profilestore::MachineProfile>, String> { Err("no".to_owned()) };
    type Named = Result<Option<Option<Vec<String>>>, String>;
    let names = |names: &[&str]| -> Named {
        Ok(Some(Some(
            names.iter().map(|one| (*one).to_owned()).collect(),
        )))
    };
    let every: Named = Ok(Some(None));
    let no_pool: Named = Ok(None);
    let cannot_read: Named = Err("no".to_owned());

    assert!(!still_on_the_pool(none(), every.clone(), "work"));
    assert!(still_on_the_pool(unread(), every, "work"));
    assert!(still_on_the_pool(unread(), names(&["work"]), "work"));
    assert!(!still_on_the_pool(unread(), names(&["home"]), "work"));
    assert!(!still_on_the_pool(unread(), no_pool, "work"));
    assert!(still_on_the_pool(unread(), cannot_read, "work"));
}

/// One of this machine's made profiles, `name`, of `harness`.
fn record(name: &str, harness: &str) -> profilestore::MachineProfile {
    profilestore::MachineProfile {
        name: name.to_owned(),
        harness: harness.to_owned(),
        title: format!("{name} (this Mac)"),
        folders: profilestore::Folders {
            config: PathBuf::from("/profiles").join(name).join("config"),
            data: None,
        },
        adopted: None,
        imported: None,
        sign_in: None,
        pinned: None,
        sandbox_only: false,
        kept_for: None,
        rest: serde_json::Map::default(),
    }
}

/// **A sign-out in the window ends the Notice that asks to sign in again** (#10438), and only of
/// that profile, whatever its runner then answers: here its pool went since it was judged.
#[test]
fn a_sign_out_in_the_window_ends_the_notice_to_sign_in_again() {
    let config = tempfile::tempdir().unwrap();
    let pool = "sign-out-in-the-window";
    let judged = Yours::Native(Box::new(crate::nativehosts::kept_for_a_test(config.path())));
    let work = record("work", "claude");
    profilestore::update(config.path(), |store| store.profiles.push(work)).unwrap();
    for name in ["spare", "work"] {
        crate::signinsended::refused_on(pool, name);
    }

    let why = signed_out_on(config.path(), &judged, pool, "work").unwrap_err();

    assert!(why.contains("no longer on this machine"), "{why}");
    let named = crate::signinsended::on([(pool, None)]).remove(pool);
    assert_eq!(named.unwrap(), ["spare"]);
}

/// **A pool offers only the profiles chosen for it** (#4047), in their order, and Add a
/// profile… offers this machine's others that go to a runner: never one already on it, nor one
/// no runner keeps.
#[test]
fn a_pool_offers_its_chosen_profiles_and_add_offers_the_rest() {
    let records = vec![
        record("work", "claude"),
        record("home", "codex"),
        record("tests", "claude"),
        record("local", "made-up-harness"),
    ];

    let (on_pool, addable) = chosen(&records, &["tests".to_owned(), "work".to_owned()]);

    assert_eq!(
        on_pool
            .iter()
            .map(|one| one.as_ref().map(|r| r.name.as_str()))
            .collect::<Vec<_>>(),
        vec![Ok("tests"), Ok("work")]
    );
    assert_eq!(
        addable.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
        vec!["home"]
    );
}

/// A profile chosen for a pool that this machine no longer has is still listed, so it can be
/// removed, and says so.
#[test]
fn a_chosen_profile_this_machine_no_longer_has_is_listed_to_be_removed() {
    let records = vec![record("work", "claude")];

    let (on_pool, addable) = chosen(&records, &["gone".to_owned()]);

    assert_eq!(on_pool.len(), 1);
    let missing = on_pool[0].as_ref().unwrap_err();
    assert!(missing.contains("no profile named 'gone'"), "{missing}");
    assert_eq!(addable.len(), 1);
}

/// **A project's default that this machine keeps no record of is the runner's own** (#4047): a
/// built-in such as `claude`, never adopted here, is not one of this machine's to keep there,
/// so a pool that names none keeps nothing of this machine's rather than a missing row.
#[test]
fn a_default_this_machine_keeps_no_record_of_is_the_runners_own() {
    let records = vec![record("work", "claude")];

    assert_eq!(
        of_this_machine(Some("work".to_owned()), &records),
        Some("work".to_owned())
    );
    assert_eq!(of_this_machine(Some("claude".to_owned()), &records), None);
    assert_eq!(of_this_machine(None, &records), None);
}

/// A config home that keeps the Docker pool `builds`, naming `profiles` (`None`: none).
fn a_pool_naming(profiles: Option<&[&str]>) -> tempfile::TempDir {
    let config = tempfile::tempdir().unwrap();
    let image = purlis_core::dockerpool::Image::pinned(
        "ghcr.io/purlis/purlis-runner@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
    )
    .unwrap();
    let pool =
        purlis_core::runners::Pool::new("builds", image, purlis_core::runners::Set::default())
            .unwrap()
            .keeping_profiles(profiles.map(|names| names.iter().map(|&n| n.to_owned()).collect()));
    purlis_core::runners::record_pool(config.path(), &pool).unwrap();
    config
}

/// The profiles the pool `builds` under `config` names now.
fn named(config: &Path) -> Option<Vec<String>> {
    purlis_core::runners::pools(config).unwrap()[0]
        .profiles()
        .map(<[String]>::to_vec)
}

fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|&n| n.to_owned()).collect()
}

/// A runner of 1.57 that keeps `kept` for this machine and refuses to forget `busy`, under a
/// chat running on it: what `forget_all_but` answers, by the predicate it is given.
fn a_runner_keeping(
    kept: &[&str],
    busy: &[&str],
) -> impl FnOnce(Keep) -> Result<Option<crate::runnerlinks::Listed>, String> {
    let (kept, busy) = (names(kept), names(busy));
    move |keep| {
        let mut listed = crate::runnerlinks::Listed::default();
        for name in kept {
            if keep(&name) {
                listed.kept.push(name);
            } else {
                let said = if busy.contains(&name) {
                    Err("a chat on that profile runs".to_owned())
                } else {
                    Ok(())
                };
                listed.forgot.push((name, said));
            }
        }
        Ok(Some(listed))
    }
}

/// **A runner keeps only the profiles chosen for its pool** (#4060, #3849): of a pool that
/// names its own, one not chosen is forgotten, and one chosen that this machine no longer has is
/// forgotten and leaves the record. One the runner would not forget, under a running chat, is
/// left to ask again.
#[test]
fn a_runner_forgets_what_is_no_longer_chosen_and_a_removed_profile_leaves_the_record() {
    let config = a_pool_naming(Some(&["work", "gone"]));
    let records = vec![
        record("work", "claude"),
        record("home", "claude"),
        record("busy", "claude"),
    ];

    let tidied = tidy(
        config.path(),
        "builds",
        &records,
        Some("home"),
        a_runner_keeping(&["work", "home", "gone", "busy"], &["busy"]),
    )
    .unwrap();

    assert_eq!(
        tidied,
        Tidied::Done {
            forgotten: names(&["home", "gone"]),
            refused: true
        }
    );
    assert_eq!(named(config.path()), Some(names(&["work"])));
}

/// **A pool made before #4047, which names none, forgets only what this machine no longer
/// has** (#4060): what its runner keeps of this machine's is named on the pool beside the open
/// project's default, so its row shows each one, and no project opened next has the runner
/// forget another's.
#[test]
fn a_pool_that_names_none_names_what_its_runner_keeps_and_forgets_only_what_is_gone() {
    let config = a_pool_naming(None);
    let records = vec![record("work", "claude"), record("home", "claude")];

    let tidied = tidy(
        config.path(),
        "builds",
        &records,
        Some("work"),
        a_runner_keeping(&["home", "work", "gone"], &[]),
    )
    .unwrap();

    assert_eq!(
        tidied,
        Tidied::Done {
            forgotten: names(&["gone"]),
            refused: false
        }
    );
    assert_eq!(named(config.path()), Some(names(&["work", "home"])));
}

/// A runner that keeps only the default leaves a pool that names none as it is.
#[test]
fn a_runner_that_keeps_only_the_default_leaves_the_pools_record_as_it_is() {
    let config = a_pool_naming(None);
    let records = vec![record("work", "claude")];

    tidy(
        config.path(),
        "builds",
        &records,
        Some("work"),
        a_runner_keeping(&["work"], &[]),
    )
    .unwrap();

    assert_eq!(named(config.path()), None);
}

/// **No tidy forgets this machine's adopted folder or a profile a chat's start readies**: the
/// harness's own folder on the runner is used by a chat with no profile there too, and a
/// readied profile is about to start a chat, which names it on the pool. The adopted folder is
/// not named back on a pool the person took it off.
#[test]
fn an_adopted_folder_and_a_profile_being_readied_are_never_forgotten_by_a_tidy() {
    let config = a_pool_naming(Some(&["work"]));
    let mut adopted = record("claude", "claude");
    adopted.adopted = Some(profilestore::Adopted {
        at: 1,
        variables: Vec::new(),
    });
    let records = vec![record("work", "claude"), record("next", "claude"), adopted];
    let _readying = Readying::of("builds", "next");

    let tidied = tidy(
        config.path(),
        "builds",
        &records,
        None,
        a_runner_keeping(&["work", "claude", "next"], &[]),
    )
    .unwrap();

    assert_eq!(
        tidied,
        Tidied::Done {
            forgotten: Vec::new(),
            refused: false
        }
    );
    assert_eq!(named(config.path()), Some(names(&["work", "next"])));
}

/// **Nothing is forgotten where nothing can be judged**: a pool that names none with no project
/// open asks the runner nothing, and a runner before 1.57, which cannot say what it keeps, is
/// left as it is.
#[test]
fn nothing_is_forgotten_with_no_default_to_judge_by_or_on_a_runner_before_1_57() {
    let config = a_pool_naming(None);
    let records = vec![record("work", "claude")];

    let asked = tidy(config.path(), "builds", &records, None, |_| {
        panic!("a pool that names none, with no default, asks its runner nothing")
    })
    .unwrap();
    assert_eq!(asked, Tidied::NothingToJudge);

    let config = a_pool_naming(Some(&["gone"]));
    let older = tidy(config.path(), "builds", &records, None, |_| Ok(None)).unwrap();
    assert_eq!(older, Tidied::Older);
    assert_eq!(
        named(config.path()),
        Some(names(&["gone"])),
        "kept to remove by hand"
    );
}

/// The pools whose runner keeps a removed profile are named in one sentence, and none is said
/// where there is none.
#[test]
fn the_pools_whose_runner_keeps_a_removed_profile_are_named_in_one_sentence() {
    assert_eq!(older_note(&[], "work"), None);
    assert_eq!(
        older_note(&names(&["builds"]), "work").unwrap(),
        "Pool builds keeps the profile 'work' and its sign-in on its runner, which runs a \
         purlis before 1.52, until the runner is made again."
    );
    assert!(
        older_note(&names(&["builds", "tests", "gpu"]), "work")
            .unwrap()
            .starts_with("Pools builds, tests and gpu keep the profile 'work'")
    );
}

/// The cluster pool `team` and its runner, kept under `config`, as this machine reads them.
#[cfg(unix)]
fn a_cluster_pool(
    config: &Path,
) -> (
    purlis_core::runners::ClusterPool,
    purlis_core::runners::ClusterKept,
) {
    crate::clusterpools::tests::a_cluster_pool_kept(config);
    purlis_core::runners::cluster_runner_for(config, "team")
        .unwrap()
        .unwrap()
}

/// **A runner a chat may have run on without the sandbox is signed in on by neither kind of
/// pool**: a record that cannot be read counts as one, and the words say what to do.
#[test]
fn a_pool_whose_chats_ran_without_the_sandbox_is_not_signed_in_on() {
    let config = tempfile::tempdir().unwrap();
    assert_eq!(may_sign_in_on(config.path(), "builds"), Ok(()));

    let machine = purlis_core::machine::dir(config.path());
    std::fs::create_dir_all(&machine).unwrap();
    std::fs::write(machine.join(purlis_core::runnertaint::FILE), "not this").unwrap();

    // Not to remove the pool: a new runner would count as one too.
    let refused = may_sign_in_on(config.path(), "builds").unwrap_err();
    assert!(
        refused.contains(purlis_core::runnertaint::FILE),
        "{refused}"
    );
    assert!(!refused.contains("Remove the pool"), "{refused}");
}

/// **A forget refused asks a pool's runner again, whichever claim it was made by**.
#[test]
fn a_pool_untidied_is_asked_again_by_any_of_its_claims() {
    let remembered = ["forgets/uid-1", "forgets", "forgets-not/uid-1"];
    TIDIED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .extend(remembered.map(str::to_owned));
    untidied_on("forgets");
    let left = TIDIED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    assert!(left.iter().any(|one| one == "forgets-not/uid-1"));
    assert!(
        !left
            .iter()
            .any(|one| one == "forgets" || one == "forgets/uid-1")
    );
}

/// **A claim made again is a runner not yet tidied**: a tidy is remembered by the claim, and a
/// Docker pool's by its name.
#[cfg(unix)]
#[test]
fn a_tidy_is_remembered_by_the_claim_a_runner_was_made_by() {
    let config = tempfile::tempdir().unwrap();
    let (_, kept) = a_cluster_pool(config.path());
    let mut remade = kept.clone();
    remade.claimed.uid = format!("{}-again", kept.claimed.uid);
    assert_ne!(
        tidied_as("team", &Yours::Cluster(Box::new(kept))),
        tidied_as("team", &Yours::Cluster(Box::new(remade)))
    );
    assert_eq!(tidied_as("team", &Yours::Docker("/s".into())), "team");
}

/// **A cluster pool's runner keeps a profile only where the person marked the pool and its
/// claim is vouched for now** (#3819, the gate of #4071): unmarked, nothing asks its cluster and
/// nothing is sent; marked, the cluster is asked, and a refusal there sends nothing and tells
/// none of the cluster's words.
#[cfg(unix)]
#[test]
fn a_cluster_pool_keeps_a_profile_only_marked_and_vouched_for_now() {
    let config = tempfile::tempdir().unwrap();
    let (cluster, kept) = a_cluster_pool(config.path());
    let asked = std::cell::Cell::new(0);
    let vouches = |_: &Path, _: &str| {
        asked.set(asked.get() + 1);
        Ok("pod-uid-1".to_owned())
    };

    let unmarked = yours_on_a_cluster(config.path(), "team", &cluster, &kept, &vouches);
    let why = unmarked.clone().unwrap_err();
    assert!(why.contains("This is my own"), "{why}");
    assert_eq!(asked.get(), 0, "an unmarked pool's cluster is never asked");
    assert_eq!(
        keep_on_as(unmarked, config.path(), "team", &work(), Waking::No,),
        Ok(None),
        "nothing is sent"
    );

    purlis_core::runners::set_cluster_owned(config.path(), "team", true).unwrap();
    let (cluster, kept) = purlis_core::runners::cluster_runner_for(config.path(), "team")
        .unwrap()
        .unwrap();
    let judged = yours_on_a_cluster(config.path(), "team", &cluster, &kept, &vouches).unwrap();
    assert_eq!(judged, Yours::Cluster(Box::new(kept.clone())));
    assert_eq!(asked.get(), 1);
    assert!(still_yours(config.path(), "team", &kept).is_ok());

    let refused = yours_on_a_cluster(config.path(), "team", &cluster, &kept, &|_, _| {
        Err(purlis_core::clusterpool::Refused::Other(
            "kubectl said secret-host:6443".into(),
        ))
    })
    .unwrap_err();
    assert!(refused.contains("could not confirm"), "{refused}");
    assert!(!refused.contains("secret-host"), "{refused}");

    // The mark taken back while its cluster was asked: nothing is kept there.
    let taken_back = yours_on_a_cluster(config.path(), "team", &cluster, &kept, &|config, pool| {
        purlis_core::runners::set_cluster_owned(config, pool, false).unwrap();
        Ok("pod-uid-1".to_owned())
    });
    assert!(taken_back.is_err(), "{taken_back:?}");
    // Taken back after the gate: nothing reaches the runner it judged, by link or sign-in.
    let refused = still_yours(config.path(), "team", &kept).unwrap_err();
    assert!(
        refused.contains("changed since purlis confirmed it"),
        "{refused}"
    );
    let to = to_a_runner(config.path(), "team", Waking::No, &judged);
    assert!(to.is_err());
}

/// **A cluster pool's profiles are its own record's** (#3819): the same `profiles` a Docker pool
/// keeps, so its row lists what was chosen for it.
#[cfg(unix)]
#[test]
fn a_cluster_pools_profiles_are_the_ones_chosen_for_it() {
    let config = tempfile::tempdir().unwrap();
    a_cluster_pool(config.path());
    assert_eq!(
        kept_on(config.path(), "team", Some("work")),
        Ok(vec!["work".to_owned()])
    );
    purlis_core::runners::add_pool_profile(config.path(), "team", "home", Some("work")).unwrap();
    assert_eq!(
        kept_on(config.path(), "team", None),
        Ok(vec!["work".to_owned(), "home".to_owned()])
    );
    assert!(changeable(config.path(), "team", None).is_ok());
    assert!(kept_on(config.path(), "nowhere", None).is_err());
}

/// **A sign-out says which draining runners it reached** (#4121).
#[test]
fn a_sign_out_names_the_draining_runners_it_reached_and_the_ones_it_did_not() {
    let (a, b, c) = ("old-a".to_owned(), "old-b".to_owned(), "old-c".to_owned());
    assert_eq!(draining_said("work", &[]), None);
    assert_eq!(
        draining_said(
            "work",
            &[(a, Ok(())), (b, Err("stopped".to_owned())), (c, Ok(()))]
        )
        .unwrap(),
        "Also signed out on draining runners old-a and old-c: its chats there sign in again. \
         Not reached on draining runner old-b: its sign-in stays there until the runner is \
         removed, and is not carried."
    );
}

/// **A sign-out is done only once the runner's status check says signed out**: every other
/// answer keeps the person from relying on it.
#[test]
fn a_sign_out_is_done_only_where_the_harness_says_signed_out() {
    let said = |asked| signed_out_by_its_harness("work", "builds", asked);

    assert_eq!(said(Ok(Some(Standing::SignedOut))), Ok(()));

    let still = said(Ok(Some(Standing::SignedIn))).expect_err("still signed in");
    assert!(
        still.contains("work is still signed in on pool builds"),
        "{still}"
    );

    for asked in [
        Ok(Some(Standing::CannotTell)),
        Ok(Some(Standing::Fetching)),
        Ok(None),
        Err("the runner did not answer".to_owned()),
    ] {
        let why = said(asked.clone()).expect_err("not confirmed");
        assert!(why.contains("could not confirm"), "{asked:?}: {why}");
    }
}

/// A Docker runner of pool `builds`, in container `container`, answering as `device`.
fn a_runner_in(container: char, device: &str) -> purlis_core::runners::Kept {
    purlis_core::runners::Kept {
        made: purlis_core::dockerpool::Made {
            container: purlis_core::dockerpool::ContainerId::new(&container.to_string().repeat(64))
                .unwrap(),
            runner: purlis_core::dockerpool::Runner::new(
                "builds",
                purlis_core::dockerpool::Image::pinned(
                    "ghcr.io/purlis/purlis-runner@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
                )
                .unwrap(),
                purlis_core::dockerpool::User::new(10001, 10001).unwrap(),
                "/home/purlis",
            )
            .unwrap(),
        },
        pinned: purlis_session_protocol::hostlink::Pinned {
            device: device.into(),
            key: purlis_session_protocol::hostlink::PublicKey::from_bytes([7; 32]),
        },
        paired: 0,
        of: None,
        draining: false,
        carried: false,
        carry_failed: false,
        unpaired: false,
        signed_out: Vec::new(),
        sign_in_again: Vec::new(),
        last_stop: None,
        held: false,
        engine: None,
        home_created: None,
    }
}

/// **A sign-in's redirect goes only to the Docker runner it started on**: one made again since,
/// or answering as another device, holds no login of it.
#[test]
fn a_runner_made_again_is_not_the_one_a_sign_in_started_on() {
    let started = a_runner_in('a', "01JB0RUNNER0000000000000000");

    let mut paired_again = started.clone();
    paired_again.paired = 9;
    assert!(the_same_runner(&paired_again, &started));

    assert!(!the_same_runner(
        &a_runner_in('b', "01JB0RUNNER0000000000000000"),
        &started
    ));
    assert!(!the_same_runner(
        &a_runner_in('a', "01JB0RUNNER0000000000000001"),
        &started
    ));
}

/// **The carry refuses a Docker runner made again since the sign-in started**, by what this
/// machine keeps of its pool's runner.
#[test]
fn a_carry_goes_on_only_while_the_kept_runner_is_the_one_it_started_on() {
    let config = a_pool_naming(None);
    let ours = purlis_session_protocol::hostlink::Pinned {
        device: "01JA0DESKT0P00000000000000".into(),
        key: purlis_session_protocol::hostlink::PublicKey::from_bytes([1; 32]),
    };
    let runner = a_runner_in('a', "01JB0RUNNER0000000000000000");
    let locked = purlis_core::runners::lock(config.path());
    let kept = purlis_core::runners::keep_for_its_pool(
        config.path(),
        runner.made.runner.name(),
        &runner.made,
        &runner.pinned,
        &ours,
        &locked,
    )
    .unwrap();
    drop(locked);

    assert_eq!(
        still_the_runner(config.path(), "builds", &kept).as_ref(),
        Ok(&kept)
    );
    let other = a_runner_in('b', "01JB0RUNNER0000000000000000");
    let why = still_the_runner(config.path(), "builds", &other).unwrap_err();
    assert!(why.contains("made again"), "{why}");
}

/// **A cluster runner keeps only what is chosen for its pool** (#4183): what it keeps beyond the
/// pool's choice is forgotten, as on a Docker pool.
#[cfg(unix)]
#[test]
fn a_cluster_runner_forgets_what_is_no_longer_chosen() {
    let config = tempfile::tempdir().unwrap();
    a_cluster_pool(config.path());
    purlis_core::runners::add_pool_profile(config.path(), "team", "work", None).unwrap();
    let records = vec![record("work", "claude"), record("home", "claude")];

    let tidied = tidy(
        config.path(),
        "team",
        &records,
        Some("work"),
        a_runner_keeping(&["work", "home", "gone"], &[]),
    )
    .unwrap();

    assert_eq!(
        tidied,
        Tidied::Done {
            forgotten: names(&["home", "gone"]),
            refused: false
        }
    );
    assert_eq!(
        purlis_core::runners::profiles_of(config.path(), "team").unwrap(),
        Some(names(&["work"]))
    );
}

/// **A cluster runner's word never widens what goes to it** (#4183): a pool that names none comes
/// to name the project's default, not what its runner says it keeps, and the rest is forgotten.
#[cfg(unix)]
#[test]
fn a_cluster_pool_that_names_none_names_its_default_and_not_what_its_runner_says_it_keeps() {
    let config = tempfile::tempdir().unwrap();
    a_cluster_pool(config.path());
    let records = vec![record("work", "claude"), record("private", "claude")];

    let tidied = tidy(
        config.path(),
        "team",
        &records,
        Some("work"),
        a_runner_keeping(&["work", "private"], &[]),
    )
    .unwrap();

    assert_eq!(
        tidied,
        Tidied::Done {
            forgotten: names(&["private"]),
            refused: false
        }
    );
    assert_eq!(
        purlis_core::runners::profiles_of(config.path(), "team").unwrap(),
        Some(names(&["work"]))
    );
}

/// **An unmarked cluster pool is asked nothing** (#4183): not by a chat's start's tidy, nor when
/// a profile is removed on this Mac, and neither reaches for its cluster.
#[cfg(unix)]
#[test]
fn an_unmarked_cluster_pool_is_asked_nothing_by_a_tidy_or_a_removal() {
    let config = tempfile::tempdir().unwrap();
    a_cluster_pool(config.path());

    let refused = forget_on(config.path(), "team", "work").unwrap_err();
    assert!(refused.contains("not marked as your own"), "{refused}");

    let not_yours = yours(config.path(), "team");
    assert!(not_yours.is_err());
    tidy_once(&not_yours, config.path(), Path::new("/nowhere"), "team");
    assert!(
        !TIDIED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .any(|one| one == "team"),
        "a tidy that asked nothing is not counted as done"
    );
}

/// **A profile removed on this Mac goes off each pool whose runner forgot it, of either kind**
/// (#4183); a pool whose runner was not shown to be yours keeps its name, to be asked again.
#[cfg(unix)]
#[test]
fn a_removed_profile_leaves_a_cluster_pool_only_where_its_runner_forgot_it() {
    let config = tempfile::tempdir().unwrap();
    a_cluster_pool(config.path());
    purlis_core::runners::add_pool_profile(config.path(), "team", "work", None).unwrap();
    let pools = names(&["team"]);

    let note = forget_off(config.path(), &pools, "work", &|_| {
        Err("not vouched for now".to_owned())
    });
    assert_eq!(note, None);
    assert_eq!(
        purlis_core::runners::profiles_of(config.path(), "team").unwrap(),
        Some(names(&["work"]))
    );

    let asked = std::sync::Mutex::new(Vec::new());
    let note = forget_off(config.path(), &pools, "work", &|pool| {
        asked.lock().unwrap().push(pool.to_owned());
        Ok(Some(()))
    });
    assert_eq!(note, None);
    assert_eq!(*asked.lock().unwrap(), names(&["team"]));
    assert_eq!(
        purlis_core::runners::profiles_of(config.path(), "team").unwrap(),
        Some(Vec::new())
    );
}

/// #4381: a value the file holds that its limit can't be is said on that limit's row alone.
#[test]
fn a_pools_page_says_which_limit_the_file_got_wrong() {
    use purlis_core::poollimits::{Chosen, LimitId, RefusedValue};
    let refused = [RefusedValue {
        limit: LimitId::ProfileSize,
        held: serde_json::json!("lots"),
        why: "Most a profile may send: size is a whole number".to_owned(),
    }];
    let shown = limits_shown(&Chosen::default(), &refused, true, &[], None, &[]);
    let rows: Vec<&PoolLimitRow> = shown
        .groups
        .iter()
        .flat_map(|group| &group.limits)
        .collect();
    for row in rows {
        assert_eq!(
            row.refused.is_some(),
            row.key == "profileSize",
            "{}",
            row.key
        );
    }
}

/// #4287: the page shows the team's default and highest, and says a value kept above it holds to it.
#[test]
fn a_pools_page_shows_what_the_team_set() {
    use purlis_core::poollimits::{Chosen, LimitId};
    let team = serde_json::json!({
        "signInWait": {"default": 10, "highest": 40},
        "codeSize": {"default": 4096},
    });
    let chosen = Chosen::default()
        .under_team(Some(&team))
        .with(LimitId::SignInWait, Some(100));
    let shown = limits_shown(&chosen, &[], false, &[], None, &[]);
    let rows: Vec<&PoolLimitRow> = shown
        .groups
        .iter()
        .flat_map(|group| &group.limits)
        .collect();
    let row = rows.iter().find(|row| row.key == "signInWait").unwrap();
    assert_eq!(row.default, 10);
    assert_eq!(row.suggested, None);
    assert_eq!(
        row.highest_said.as_deref(),
        Some("The team allows up to 40 minutes.")
    );
    assert!(
        row.refused
            .as_deref()
            .unwrap_or("")
            .contains("at most 40 minutes")
    );
    let code = rows.iter().find(|row| row.key == "codeSize").unwrap();
    assert_eq!(code.default, 2048, "a higher default raises nothing");
    assert_eq!(code.suggested, Some(4096));
    let other = rows.iter().find(|row| row.key == "profileSize").unwrap();
    assert_eq!(other.highest_said, None);
}

/// #4396: on a Docker pool whose runner has little memory, the page says how much of a profile it
/// holds and why, and a size kept from before says it holds to that.
#[test]
fn a_pools_page_says_what_its_runners_memory_holds_of_a_profile() {
    use purlis_core::poollimits::{Chosen, LimitId};
    let chosen = Chosen::default()
        .with(LimitId::Memory, Some(1024))
        .on_a_runner_of(1024)
        .with(LimitId::ProfileSize, Some(1000));
    let shown = limits_shown(&chosen, &[], true, &[], None, &[]);
    let rows: Vec<&PoolLimitRow> = shown
        .groups
        .iter()
        .flat_map(|group| &group.limits)
        .collect();
    let size = rows.iter().find(|row| row.key == "profileSize").unwrap();
    let says = size.highest_said.as_deref().unwrap_or("");
    assert!(says.starts_with("Up to 512 MiB"), "{says}");
    assert!(says.contains("half of the runner's memory"), "{says}");
    assert!(says.ends_with("Raise Memory to allow more."), "{says}");
    let refused = size.refused.as_deref().unwrap_or("");
    assert!(refused.contains("holds at 512 MiB"), "{refused}");
    let files = rows.iter().find(|row| row.key == "profileFiles").unwrap();
    assert_eq!(files.highest_said, None);

    let roomy = limits_shown(
        &Chosen::default().on_a_runner_of(4096),
        &[],
        true,
        &[],
        None,
        &[],
    );
    assert!(
        roomy
            .groups
            .iter()
            .flat_map(|group| &group.limits)
            .all(|row| row.highest_said.is_none())
    );
}

/// Q15: the window's check and the file's refusal are one, word for word.
#[test]
fn the_windows_check_refuses_as_the_file_does() {
    use purlis_core::poollimits::{Chosen, of_key};
    for (key, typed, held) in [
        ("profileSize", "0", serde_json::json!(0)),
        ("signInWait", "121", serde_json::json!(121)),
        ("codeSize", "lots", serde_json::json!("lots")),
    ] {
        let config = tempfile::tempdir().unwrap();
        let by_window = limit_checked_on(config.path(), "builds", key, typed).unwrap_err();
        let row = serde_json::json!({ key: held });
        let (_, refused) = Chosen::read_row(
            row.as_object().unwrap(),
            purlis_core::poollimits::PoolKind::Cluster,
            "team",
        );
        assert_eq!(by_window, refused[0].why);
        assert_eq!(
            Err(by_window),
            of_key(key).unwrap().check_typed(typed, None)
        );
    }
}

/// The page draws whatever the core's list holds, so a limit added there reaches it (#4285).
#[test]
fn a_pools_page_lists_every_limit_once_with_what_the_person_set() {
    use purlis_core::poollimits::{Chosen, LimitId, all};
    let chosen = Chosen::default().with(LimitId::ProfileFiles, Some(9000));
    let shown = limits_shown(&chosen, &[], true, &[], None, &[]);
    let rows: Vec<&PoolLimitRow> = shown
        .groups
        .iter()
        .flat_map(|group| &group.limits)
        .chain(&shown.advanced)
        .collect();
    // All but what an add alone waits on, which would change nothing here.
    let listed: Vec<_> = all().iter().filter(|limit| !limit.clusters_only).collect();
    assert_eq!(rows.len(), listed.len());
    for limit in listed {
        let row = rows.iter().find(|row| row.key == limit.key).unwrap();
        assert_eq!(row.plain, limit.plain);
        assert_eq!(u64::from(row.default), limit.default);
        assert_eq!(row.default_said, limit.unit.said(limit.default));
        assert_eq!(row.set.map(u64::from), chosen.get(limit.id));
    }
    for group in &shown.groups {
        assert!(!group.limits.is_empty(), "{} is empty", group.label);
        // Said once for the group, or on each of its rows.
        for row in &group.limits {
            assert_ne!(
                group.applies.is_some(),
                row.applies.is_some(),
                "{}",
                row.key
            );
        }
    }
    assert!(shown.advanced.iter().all(|row| row.applies.is_some()));
}

/// **A sign-in out of its wait offers double it, on its pool** (spec #4275), and the page never
/// lists a value that would change nothing.
#[test]
fn a_sign_in_that_ran_out_offers_double_and_the_page_leaves_out_the_vouch_wait() {
    use purlis_core::poollimits::{Chosen, LimitId, attempt};
    let (said, refused) = attempt(|| {
        sign_in_ran_out(
            "ran-out-signing-in",
            15,
            &purlis_core::poollimits::Chosen::default(),
        )
    });
    assert!(said.starts_with(driven::TOOK_TOO_LONG), "{said}");
    assert!(said.contains("raise it to 30 minutes"), "{said}");
    let refused = refused.expect("the wait it ran out of");
    assert_eq!(refused.pool, "ran-out-signing-in");
    assert_eq!(refused.hits[0].limit, LimitId::SignInWait);

    let page = limits_shown(&Chosen::default(), &[], true, &[], None, &[]);
    let keys: Vec<&str> = page
        .groups
        .iter()
        .flat_map(|group| &group.limits)
        .chain(&page.advanced)
        .map(|row| row.key.as_str())
        .collect();
    assert!(keys.contains(&"signInWait"), "{keys:?}");
    assert!(keys.contains(&"answerWait"), "{keys:?}");
    assert!(!keys.contains(&"vouchWait"), "{keys:?}");
    assert_eq!(page.advanced.len(), 1);
}

/// **A keep the command asks passes the strip's gate first** (#4112): a pool not shown to be the
/// person's own, and one that names no profiles, change nothing and send nothing. One that names
/// its own names this one too before its runner is asked, so no tidy forgets it.
#[cfg(unix)]
#[test]
fn a_keep_the_command_asks_is_held_to_the_strips_gate_and_named_on_the_pool() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config");
    let store = profilestore::Homes::at(&config, &dir.path().join("data"));
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let env = |_: &str| -> Option<String> { None };
    profilestore::create(
        &store,
        "work",
        "claude",
        &profilestore::MachineSettings {
            home: &home,
            env: &env,
        },
        1,
    )
    .expect("made");
    a_cluster_pool(&config);
    let an_owned = || Ok(Yours::Docker(PathBuf::from("/var/run/docker.sock")));
    let never = |_: Yours, _: &onrunner::Kept| -> Result<Option<Standing>, String> {
        panic!("no runner is asked")
    };
    let chosen = || purlis_core::runners::profiles_of(&config, "team").unwrap();

    let not_yours = keep_for_the_command(Err("not yours".into()), &config, "team", "work", &never);
    assert_eq!(not_yours, Err("not yours".to_owned()));
    let names_none = keep_for_the_command(an_owned(), &config, "team", "work", &never);
    assert!(names_none.unwrap_err().contains("Add a profile"));
    assert_eq!(chosen(), None, "nothing was named");

    purlis_core::runners::add_pool_profile(&config, "team", "home", None).unwrap();
    let kept = keep_for_the_command(an_owned(), &config, "team", "work", &|_, kept| {
        assert_eq!(kept.name, "work");
        assert_eq!(chosen(), Some(names(&["home", "work"])), "named first");
        Ok(Some(Standing::SignedOut))
    });
    assert_eq!(kept, Ok(None));

    let older = keep_for_the_command(an_owned(), &config, "team", "work", &|_, _| Ok(None));
    assert!(older.unwrap_err().contains("before 1.43"));
    assert_eq!(chosen(), Some(names(&["home", "work"])), "named before");

    purlis_core::runners::remove_pool_profile(&config, "team", "work", None).unwrap();
    let failed = keep_for_the_command(an_owned(), &config, "team", "work", &|_, _| {
        Err("the runner did not answer".to_owned())
    });
    assert_eq!(failed, Err("the runner did not answer".to_owned()));
    assert_eq!(chosen(), Some(names(&["home"])), "named only by this try");
}

/// **A row kept off a runner by the answer wait offers to raise it, on its pool** (#4397); any
/// other reason offers nothing.
#[test]
fn a_profile_row_late_by_the_pools_wait_offers_double_and_no_other_does() {
    use purlis_core::poollimits::{LimitId, attempt};
    let (said, refused) = attempt(|| {
        late_said(
            "late-on-a-row",
            &purlis_core::poollimits::Chosen::default(),
            crate::runnerlinks::ANSWER_LATE.into(),
        )
    });
    assert!(said.contains("raise it to 60 seconds"), "{said}");
    let refused = refused.expect("the wait it ran out of");
    assert_eq!(refused.pool, "late-on-a-row");
    assert_eq!(refused.hits[0].limit, LimitId::AnswerWait);
    let (other, refused) = attempt(|| {
        late_said(
            "other-on-a-row",
            &purlis_core::poollimits::Chosen::default(),
            "the runner said: no".into(),
        )
    });
    assert_eq!(other, "the runner said: no");
    assert_eq!(refused, None);
}

/// **Only what purlis measured offers anything** (spec #4275), whatever a refusal's words are.
#[test]
fn a_refusal_in_a_limits_words_with_no_hit_offers_nothing() {
    use purlis_core::poollimits::{LimitId, attempt};
    let said_alike = LimitId::ProfileSize.limit().hit(128, 151, None).said();
    let (said, refused) = attempt(|| {
        late_said(
            "alike-on-a-row",
            &purlis_core::poollimits::Chosen::default(),
            said_alike.clone().into(),
        )
    });
    assert_eq!(said, said_alike);
    assert_eq!(refused, None);
}

/// **A limit of the profile's settings offers on the pool it was kept for** (#4397): the hits come
/// with the refusal, however long ago a sentence like it was said.
#[test]
fn a_profile_over_its_pools_limit_offers_what_it_hit_on_that_pool() {
    use purlis_core::poollimits::{LimitId, attempt};
    let hit = LimitId::ProfileSize.limit().hit(128, 151, None);
    let (said, refused) = attempt(|| {
        late_said(
            "over-on-a-row",
            &purlis_core::poollimits::Chosen::default(),
            onrunner::NotSent {
                said: hit.said(),
                hits: vec![hit],
            },
        )
    });
    assert_eq!(said, hit.said());
    let offer = offer_of(refused.expect("the limit it hit"));
    assert_eq!(offer.pool, "over-on-a-row");
    assert_eq!(offer.hits[0].suggested, hit.suggested.map(|n| n as u32));
}

/// **A cluster pool's runner is its team's** (#4286): its page has no limit shaping one, and what
/// waits is named only where something does.
#[test]
fn only_a_docker_pools_page_lists_the_limits_shaping_its_runner_and_what_waits() {
    use purlis_core::poollimits::{Chosen, LimitId};
    let keys = |page: &PoolLimitsPage| -> Vec<String> {
        page.groups
            .iter()
            .flat_map(|group| &group.limits)
            .map(|row| row.key.clone())
            .collect()
    };
    let cluster = limits_shown(&Chosen::default(), &[], false, &[], None, &[]);
    assert!(!keys(&cluster).contains(&"memory".to_owned()));
    assert!(cluster.waiting.is_empty());
    let docker = limits_shown(&Chosen::default(), &[], true, &[LimitId::Memory], None, &[]);
    assert!(keys(&docker).contains(&"memory".to_owned()));
    assert_eq!(docker.waiting, vec!["Memory".to_owned()]);
    let runner = docker
        .groups
        .iter()
        .find(|group| group.label == "Runner")
        .unwrap();
    assert_eq!(
        runner.applies.as_deref(),
        Some("Applies when this runner is next replaced.")
    );
}

/// **A stop heard between two asks says its reason** (#4367): the strip's next ask finds the
/// sign-in let go, and reads why rather than that it is over.
#[cfg(unix)]
#[test]
fn a_stop_between_two_asks_says_its_reason() {
    let pool = "a-stop-between-two-asks";
    let flow = a_sign_in_held_on(pool);

    cancel_sign_ins_on(pool);

    let said = still_driving(flow).map(|_| ()).unwrap_err();
    assert!(said.contains("no longer marked yours"), "{said}");
    assert_eq!(
        still_driving(u32::MAX).map(|_| ()).unwrap_err(),
        "that sign-in is over"
    );
}

/// **A pool not reached is offered beside its own refusal alone** (#4536): a step the attempt got
/// past marks nothing on a later refusal, and an attempt outside [`offering_limits`] keeps none.
#[test]
fn a_pool_not_reached_is_offered_only_beside_the_refusal_it_made() {
    let refused = offering_limits(|| -> Result<(), String> {
        Err(unavailable(
            "builds",
            "pool builds is not reached".to_owned(),
        ))
    })
    .unwrap_err();
    assert_eq!(refused.pool_unavailable.as_deref(), Some("builds"));

    let got_past = offering_limits(|| -> Result<(), String> {
        let _ = unavailable("builds", "pool builds is not reached".to_owned());
        Err("its profile is signed out".to_owned())
    })
    .unwrap_err();
    assert_eq!(got_past.pool_unavailable, None);

    let _ = unavailable("builds", "outside any attempt".to_owned());
    let later = offering_limits(|| -> Result<(), String> { Err("outside any attempt".to_owned()) })
        .unwrap_err();
    assert_eq!(
        later.pool_unavailable, None,
        "nothing kept outside an attempt"
    );
}

/// **A sign-in refused because its runner runs an older purlis names the pool** (#8650), so the
/// strip offers to update the runner: beside its own refusal alone, as a pool not reached is,
/// and never as a pool not reached.
#[test]
fn an_older_runner_is_named_only_beside_the_refusal_it_made() {
    let refused = offering_limits(|| -> Result<(), String> {
        Err(runner_behind(
            "builds",
            "runner builds-1 runs purlis 0.1.0, and this desktop runs 0.2.0".to_owned(),
        ))
    })
    .unwrap_err();
    assert_eq!(
        refused.runner_behind.map(|behind| behind.pool).as_deref(),
        Some("builds")
    );
    assert_eq!(refused.pool_unavailable, None);

    let got_past = offering_limits(|| -> Result<(), String> {
        let _ = runner_behind("builds", "runner builds-1 runs purlis 0.1.0".to_owned());
        Err("its profile is signed out".to_owned())
    })
    .unwrap_err();
    assert_eq!(got_past.runner_behind, None);

    let not_reached = offering_limits(|| -> Result<(), String> {
        Err(unavailable(
            "builds",
            "pool builds is not reached".to_owned(),
        ))
    })
    .unwrap_err();
    assert_eq!(not_reached.runner_behind, None);
}

/// **A sign-in on a runner of another version names its pool for what the window can offer**
/// (#8650, #8711): an older runner for Replace the runner, a newer one for Update purlis, since
/// replacing it would take it back, and one whose version could not be read for neither.
#[test]
fn a_runner_newer_than_this_desktop_is_named_ahead_and_never_behind() {
    let why = "runner builds-1 runs purlis 0.3.0, and this desktop runs 0.2.0";
    let newer = offering_limits(|| -> Result<(), String> {
        Err(another_version("builds", why, Some("0.3.0"), "0.2.0"))
    })
    .unwrap_err();
    assert_eq!(
        newer.runner_ahead.map(|ahead| ahead.pool).as_deref(),
        Some("builds")
    );
    assert_eq!(newer.runner_behind, None);
    assert!(
        newer.words.contains("The runner's purlis is the newer one")
            && newer.words.contains("Update purlis"),
        "{}",
        newer.words
    );

    let older = offering_limits(|| -> Result<(), String> {
        Err(another_version("builds", why, Some("0.1.0"), "0.2.0"))
    })
    .unwrap_err();
    assert_eq!(
        older.runner_behind.map(|behind| behind.pool).as_deref(),
        Some("builds")
    );
    assert_eq!(older.runner_ahead, None);

    let unread = offering_limits(|| -> Result<(), String> {
        Err(another_version("builds", why, None, "0.2.0"))
    })
    .unwrap_err();
    assert_eq!((unread.runner_behind, unread.runner_ahead), (None, None));
}

#[test]
fn a_newer_cluster_runner_is_named_ahead_and_an_older_one_is_offered_no_replacing() {
    let said = |theirs: &str| {
        offering_limits(|| -> Result<(), String> {
            Err(another_cluster_version("builds", "why", theirs, "0.2.0"))
        })
        .unwrap_err()
    };
    let newer = said("0.3.0");
    assert_eq!(
        newer.runner_ahead.map(|ahead| ahead.pool).as_deref(),
        Some("builds")
    );
    let older = said("0.1.0");
    assert_eq!((older.runner_behind, older.runner_ahead), (None, None));
}

/// **A start refused on its profile credential's Secret ask names that ask** (#5137), so the
/// Start dialog fills it there: beside its own refusal alone, as a pool not reached is.
#[test]
fn a_start_refused_on_its_secret_ask_names_it_beside_its_own_refusal_alone() {
    let asked = || purlis_core::profilesignin::Asked {
        variable: "ANTHROPIC_API_KEY".to_owned(),
        vault: "providers".to_owned(),
        key: "anthropic".to_owned(),
        said: "waiting on you for providers/anthropic".to_owned(),
        declined: "declined providers/anthropic, so nothing was started".to_owned(),
    };
    let refused = offering_limits(|| -> Result<(), String> {
        purlis_core::profilesignin::asked_on(asked());
        Err("it could not be read (waiting on you for providers/anthropic)".to_owned())
    })
    .unwrap_err();
    assert_eq!(
        refused.secret_ask,
        Some(Box::new(StartSecretAsk {
            variable: "ANTHROPIC_API_KEY".to_owned(),
            vault: "providers".to_owned(),
            key: "anthropic".to_owned(),
            declined: "declined providers/anthropic, so nothing was started".to_owned(),
        }))
    );

    let got_past = offering_limits(|| -> Result<(), String> {
        purlis_core::profilesignin::asked_on(asked());
        Err("its profile is signed out".to_owned())
    })
    .unwrap_err();
    assert_eq!(got_past.secret_ask, None);
}

/// **A start its runner refused as not holding its profile as kept keeps it again, and that
/// runner is kept on at every start after** (#7863): what the start named is forgotten, and no
/// skip is remembered there again until the app restarts.
#[test]
fn a_start_refused_as_changed_keeps_again_and_marks_the_runner_refused() {
    let pool = "refused-at-a-start";
    let readied = std::sync::Arc::new(Mutex::new(Vec::new()));
    let held = held_at_start("as-kept".to_owned(), pool, "work", {
        let readied = readied.clone();
        move |pool, profile| {
            readied
                .lock()
                .unwrap()
                .push((pool.to_owned(), profile.to_owned()));
            Ok(())
        }
    });
    assert_eq!(held.digest, "as-kept");
    assert!(!kept_until_restart::refused_before(pool, "work"));

    held.keep_again().expect("kept again");

    assert_eq!(
        *readied.lock().unwrap(),
        [(pool.to_owned(), "work".to_owned())]
    );
    assert!(kept_until_restart::refused_before(pool, "work"));
}

/// #9343 (R-022): the Code group says a file of code settings it cannot read, for Reset, and one
/// a newer purlis wrote, with no Reset; no other group says either, and a file read says nothing.
#[test]
fn the_code_group_says_what_became_of_the_file_of_code_settings() {
    use purlis_core::poolcode::File;
    use purlis_core::poollimits::{Chosen, Group};
    let said = |file: &File| -> Vec<(String, Option<PoolCodeFile>)> {
        let code_file = code_file_said(file);
        limits_shown(&Chosen::default(), &[], true, &[], code_file.as_ref(), &[])
            .groups
            .into_iter()
            .map(|group| (group.label, group.code_file))
            .collect()
    };
    let unreadable = File::Unreadable("pool-code.json is not as purlis writes it".to_owned());
    for (file, code) in [
        (File::Absent, None),
        (File::Read, None),
        (
            unreadable.clone(),
            Some(PoolCodeFile::Unreadable {
                why: "pool-code.json is not as purlis writes it".to_owned(),
            }),
        ),
        (File::Newer { version: 2 }, Some(PoolCodeFile::Newer)),
    ] {
        let groups = said(&file);
        assert!(
            groups.iter().any(|(label, _)| label == Group::Code.plain()),
            "the page has a Code group: {groups:?}"
        );
        for (label, shown) in groups {
            let want = if label == Group::Code.plain() {
                code.clone()
            } else {
                None
            };
            assert_eq!(shown, want, "{file:?}: {label}");
        }
    }
}

/// #9346 (R-035): the Code group shows each code setting with its value in force, every value its
/// control offers, its default, and where its value comes from: the default, the person, or a
/// value that could not be read and so acts on its safe value. Reset is offered for a value the
/// person set or one that could not be read, never where the whole file could not be.
#[cfg(unix)]
#[test]
fn the_code_group_shows_each_code_setting_with_its_choices_and_its_origin() {
    use std::os::unix::fs::PermissionsExt;
    let config = tempfile::tempdir().unwrap();
    let put = |text: &str| {
        let folder = purlis_core::machine::dir(config.path());
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o700)).unwrap();
        let path = folder.join(purlis_core::poolcode::FILE);
        std::fs::write(&path, text).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    };
    let tries = || {
        let rows = code_settings_shown(&purlis_core::poolcode::read(config.path()), "builds", true);
        assert_eq!(rows.len(), 1, "{rows:?}");
        rows.into_iter().next().unwrap()
    };
    let on_default = tries();
    assert_eq!(on_default.key, "codeTries");
    assert_eq!(on_default.plain, "Most tries of a code send");
    assert!(
        on_default.help.contains("Longest code send"),
        "{on_default:?}"
    );
    assert_eq!(
        on_default.choices,
        (1..=10).map(|n| n.to_string()).collect::<Vec<_>>()
    );
    assert_eq!(
        (
            on_default.value.as_str(),
            on_default.default_said.as_str(),
            on_default.origin
        ),
        ("3", "3", PoolCodeOrigin::Default)
    );

    put(r#"{"version": 1, "pools": {"builds": {"codeTries": 5}}}"#);
    let set = tries();
    assert_eq!((set.value.as_str(), set.origin), ("5", PoolCodeOrigin::You));

    put(r#"{"version": 1, "pools": {"builds": {"codeTries": 70}}}"#);
    let bad = tries();
    assert_eq!(
        (bad.value.as_str(), bad.origin),
        ("3", PoolCodeOrigin::Unread)
    );

    put("not json");
    let unreadable = tries();
    assert_eq!(
        (unreadable.value.as_str(), unreadable.origin),
        ("3", PoolCodeOrigin::FileUnreadable)
    );
}

/// R-116 (#9364): where history comes from is shown only where the pool's link leaves this
/// machine, picked by its words.
#[test]
fn where_history_comes_from_is_shown_only_where_the_link_leaves_this_machine() {
    let config = tempfile::tempdir().unwrap();
    let codes = purlis_core::poolcode::read(config.path());
    let keys = |local| {
        code_settings_shown(&codes, "builds", local)
            .into_iter()
            .map(|row| (row.key, row.value_said))
            .collect::<Vec<_>>()
    };
    let tries = ("codeTries".to_owned(), "3".to_owned());
    assert_eq!(keys(true), std::slice::from_ref(&tries));
    assert_eq!(
        keys(false),
        [
            tries,
            ("codeSource".to_owned(), "Always over the link".to_owned())
        ]
    );
}

/// #9346: the pool's limits page carries its code settings on the Code group, and on no other.
#[test]
fn the_pools_limits_page_carries_its_code_settings_on_the_code_group() {
    let config = tempfile::tempdir().unwrap();
    purlis_core::runners::record_pool(
        config.path(),
        &purlis_core::runners::Pool::new(
            "builds",
            purlis_core::dockerpool::Image::pinned(
                "ghcr.io/purlis/purlis-runner@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
            )
            .unwrap(),
            purlis_core::runners::Set::default(),
        )
        .unwrap(),
    )
    .unwrap();
    code_setting_set_on(config.path(), "builds", "codeTries", Some("4")).unwrap();
    let page = pool_limits_on(config.path(), "builds").unwrap();
    let code = purlis_core::poollimits::Group::Code.plain();
    for group in &page.groups {
        let keys: Vec<(&str, &str)> = group
            .settings
            .iter()
            .map(|row| (row.key.as_str(), row.value.as_str()))
            .collect();
        if group.label == code {
            assert_eq!(keys, vec![("codeTries", "4")], "{group:?}");
        } else {
            assert!(keys.is_empty(), "{group:?}");
        }
    }
}

/// #9346 (R-035): the Code group's control sets a code setting and returns it to its default, in
/// the core's words where it cannot.
#[test]
fn the_code_groups_control_sets_and_resets_a_code_setting() {
    let config = tempfile::tempdir().unwrap();
    purlis_core::runners::record_pool(
        config.path(),
        &purlis_core::runners::Pool::new(
            "builds",
            purlis_core::dockerpool::Image::pinned(
                "ghcr.io/purlis/purlis-runner@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
            )
            .unwrap(),
            purlis_core::runners::Set::default(),
        )
        .unwrap(),
    )
    .unwrap();
    let in_force = || {
        purlis_core::poolcode::read(config.path())
            .in_force("builds", "codeTries")
            .unwrap()
    };
    code_setting_set_on(config.path(), "builds", "codeTries", Some("6")).unwrap();
    assert_eq!(in_force().value, serde_json::json!(6));
    let why = code_setting_set_on(config.path(), "builds", "codeTries", Some("11")).unwrap_err();
    assert!(why.contains("from 1 to 10"), "{why}");
    assert_eq!(in_force().value, serde_json::json!(6));
    code_setting_set_on(config.path(), "builds", "codeTries", None).unwrap();
    assert_eq!(in_force().from, purlis_core::poolcode::Source::Default);
}

/// **A native SSH host is sent sign-ins as a person's own Docker pool is** (#10267): once it is
/// paired, and not after a chat ran there without the sandbox, nor through a runner paired since.
#[test]
fn a_native_ssh_host_is_sent_sign_ins_until_a_chat_runs_there_without_the_sandbox() {
    use purlis_session_protocol::hostlink::{LinkKey, Pinned};
    let config = tempfile::tempdir().unwrap();
    let kept = crate::nativehosts::kept_for_a_test(config.path());
    let judged = yours(config.path(), "box").unwrap();
    assert_eq!(judged, Yours::Native(Box::new(kept.clone())));
    let mut another = kept.clone();
    another.pinned = Pinned {
        device: "01JB0RUNNER0000000000000001".to_owned(),
        key: LinkKey::generate().unwrap().public(),
    };
    assert!(still_that_host(config.path(), "box", &another).is_err());

    purlis_core::runnertaint::mark_pool(
        config.path(),
        "box",
        &purlis_core::runnertaint::Marked::now(purlis_core::runnertaint::Cause::Ran, None),
    )
    .unwrap();

    assert!(yours(config.path(), "box").is_err());
    assert!(still_that_host(config.path(), "box", &kept).is_err());
}

/// Where each kind of pool is kept, by its name there: one machine for each.
#[cfg(unix)]
fn a_pool_of_each_kind() -> [(&'static str, tempfile::TempDir); 3] {
    let docker = tempfile::tempdir().unwrap();
    purlis_core::runners::record_pool(
        docker.path(),
        &purlis_core::runners::Pool::new(
            "builds",
            purlis_core::dockerpool::Image::pinned(
                "ghcr.io/purlis/purlis-runner@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
            )
            .unwrap(),
            purlis_core::runners::Set::default(),
        )
        .unwrap(),
    )
    .unwrap();
    let cluster = tempfile::tempdir().unwrap();
    crate::clusterpools::tests::a_cluster_pool_kept(cluster.path());
    let native = tempfile::tempdir().unwrap();
    crate::nativehosts::kept_for_a_test(native.path());
    [("builds", docker), ("team", cluster), ("box", native)]
}

/// **Every limit an error sends the person to a pool's page for is on that page** (#10847), for
/// each kind of pool, and one that kind can't have is not. What the window then draws of the page
/// is `Pools.test.tsx`'s.
#[cfg(unix)]
#[test]
fn every_limit_an_error_names_is_on_that_kind_of_pools_page() {
    use purlis_core::poollimits::{LimitId, Refused, all};
    use purlis_core::runners::{chosen_limits_of, limit_may_be_set};
    for (pool, machine) in a_pool_of_each_kind() {
        let config = machine.path();
        let page = pool_limits_on(config, pool).unwrap();
        let on_the_page: Vec<&str> = page
            .groups
            .iter()
            .flat_map(|group| &group.limits)
            .chain(&page.advanced)
            .map(|row| row.plain.as_str())
            .collect();
        for limit in all() {
            // Waited on only as a cluster pool is added, by Pool setup, which offers it itself.
            if limit.id == LimitId::VouchWait {
                continue;
            }
            let has_it = limit_may_be_set(config, pool, limit.id, Some(limit.default)).is_ok();
            assert_eq!(
                on_the_page.contains(&limit.plain),
                has_it,
                "{} on pool {pool}'s page",
                limit.plain
            );
            if !has_it {
                continue;
            }
            let chosen = chosen_limits_of(config, pool).unwrap();
            let in_force = chosen.in_force(limit.id);
            let said = crate::startnotes::stopped_said(
                None,
                "it did not start",
                Some(&Refused {
                    pool: pool.to_owned(),
                    hits: vec![limit.hit(in_force, in_force, None)],
                }),
            );
            assert!(
                said.contains(&format!("raises {} to", limit.plain)),
                "{said}"
            );
            assert!(said.contains(&format!("pool {pool}'s page")), "{said}");
        }
    }
}

/// **Every pool's page has the Code group** (#10847), which a chat that asks to change a code
/// setting is sent to: both code limits, and each code setting that does something there.
#[cfg(unix)]
#[test]
fn every_kind_of_pools_page_has_the_code_group() {
    for (pool, machine) in a_pool_of_each_kind() {
        let page = pool_limits_on(machine.path(), pool).unwrap();
        let code = page
            .groups
            .iter()
            .find(|group| group.label == "Code")
            .unwrap_or_else(|| panic!("pool {pool} has no Code group"));
        let limits: Vec<&str> = code.limits.iter().map(|row| row.key.as_str()).collect();
        assert_eq!(limits, ["codeSize", "codeSendTime"], "{pool}");
        let settings: Vec<&str> = code.settings.iter().map(|row| row.key.as_str()).collect();
        // Both values of codeSource do the same where the link stays on this machine.
        let expected: &[&str] = if pool == "builds" {
            &["codeTries"]
        } else {
            &["codeTries", "codeSource"]
        };
        assert_eq!(settings, expected, "{pool}");
    }
}
