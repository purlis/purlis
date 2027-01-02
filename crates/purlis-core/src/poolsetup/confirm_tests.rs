// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! How the cluster operator key is confirmed before it is pinned (#4495).

use super::*;
use crate::clusterpool::{Confirmed, OperatorKey, PoolPin};

/// The cluster a test's Pools are in, by its `kube-system` namespace's uid.
const CLUSTER: &str = "5f0c1d2e-3a4b-4c5d-8e6f-7a8b9c0d1e2f";

fn a_key(byte: u8) -> OperatorKey {
    OperatorKey::of_public([byte; 32])
}

/// What a Pool in `cluster` naming `key` is pinned as.
fn a_pin(key: &OperatorKey, cluster: &str) -> PoolPin {
    PoolPin {
        key: key.clone(),
        cluster: cluster.to_owned(),
    }
}

/// As a purlis before [`keysmade`] kept the one key its setup made.
fn made_on(config: &Path, context: &str, cluster: &str, key: &OperatorKey) {
    let _locked = runners::lock(config);
    let mut choices = read_choices(config).unwrap();
    choices.made = Some(MadeKey {
        context: context.to_owned(),
        cluster: cluster.to_owned(),
        key: key.spelled(),
        replaced: false,
    });
    write_choices(config, choices).unwrap();
}

/// **The paste is asked for on every path** but where this machine made the signing key: a key
/// pasted must be the Pool's, however it was copied, and with none pasted only the key made here,
/// on the same context, is pinned.
#[test]
fn the_key_is_confirmed_by_a_paste_unless_this_setup_made_it() {
    let config = tempfile::tempdir().unwrap();
    let key = a_key(0xab);
    let named = a_pin(&key, CLUSTER);
    let pasted = key.spelled().trim_start_matches("ed25519:").to_uppercase();
    let wrapped = format!("{}\n{}", &pasted[..32], &pasted[32..]);
    assert_eq!(
        confirm_key(config.path(), "team", &named, Some(&wrapped)).unwrap(),
        Confirmed::Pasted
    );
    let why = confirm_key(config.path(), "team", &named, Some(&a_key(1).spelled())).unwrap_err();
    assert!(why.to_string().contains("isn't the one"), "{why}");
    for nothing in [None, Some(""), Some("  \n")] {
        let why = confirm_key(config.path(), "team", &named, nothing).unwrap_err();
        assert!(why.to_string().contains("paste the key"), "{why}");
    }

    // A key made here confirms only itself, only on the context it was made on, and only in the
    // cluster it was made in: a context renamed or pointed at another cluster confirms nothing.
    made_on(config.path(), "team", CLUSTER, &a_key(2));
    assert!(confirm_key(config.path(), "team", &named, None).is_err());
    made_on(config.path(), "other", CLUSTER, &key);
    assert!(confirm_key(config.path(), "team", &named, None).is_err());
    made_on(config.path(), "team", "another-cluster-uid", &key);
    assert!(confirm_key(config.path(), "team", &named, None).is_err());
    made_on(config.path(), "team", "", &key);
    assert!(confirm_key(config.path(), "team", &named, None).is_err());
    made_on(config.path(), "team", CLUSTER, &key);
    assert_eq!(
        confirm_key(config.path(), "team", &named, None).unwrap(),
        Confirmed::MadeHere
    );
    // A paste still wins, and still must match.
    assert!(confirm_key(config.path(), "team", &named, Some(&a_key(1).spelled())).is_err());
}

/// The key of `byte`, made here on context `team`.
fn the_key(byte: u8) -> MadeKey {
    MadeKey {
        context: "team".to_owned(),
        cluster: CLUSTER.to_owned(),
        key: a_key(byte).spelled(),
        replaced: false,
    }
}

/// A draft an older purlis kept the key of `byte` on, as it made it.
fn a_draft_with(config: &Path, byte: u8) -> drafts::Draft {
    drafts::start(config, |draft| {
        draft.made = Some(the_key(byte));
        Ok(())
    })
    .unwrap()
}

/// Whether the key of `byte` is pinned without a paste.
fn counts(config: &Path, byte: u8) -> bool {
    made_here(config, "team", &a_pin(&a_key(byte), CLUSTER))
}

/// Keeps the key of `byte` as made here, on context `team`.
fn kept_as_made(config: &Path, byte: u8) {
    keysmade::keep(config, the_key(byte)).unwrap();
}

/// Keeps the pool `name` here, pinning `key`, as an add does once the key is confirmed.
fn kept_pinning(config: &Path, name: &str, key: &OperatorKey) {
    let file = Path::new("/nowhere/kubeconfig");
    let pin = a_pin(key, CLUSTER);
    let pool = runners::ClusterPool::new(name, file, "team", "team", "ada", pin).unwrap();
    runners::record_cluster_pool_locked(config, &pool, &runners::lock(config)).unwrap();
}

/// A key made here counts only until another is pinned for its cluster, by an add, by a paste or
/// by a roll, and never again after that, whether the pool stays or goes.
#[test]
fn a_key_made_here_asks_for_the_paste_once_another_is_pinned_for_its_cluster() {
    let named = |byte| a_pin(&a_key(byte), CLUSTER);
    // Pinning it, in any pool, leaves it counting.
    let config = tempfile::tempdir().unwrap();
    kept_as_made(config.path(), 3);
    kept_pinning(config.path(), "one", &a_key(3));
    assert!(made_here(config.path(), "team", &named(3)));
    let another: [&dyn Fn(&Path); 3] = [
        &|config| kept_pinning(config, "two", &a_key(4)),
        &|config| {
            kept_pinning(config, "two", &a_key(3));
            let pin = a_pin(&a_key(4), CLUSTER);
            runners::keep_cluster_pin_confirmed(config, "two", &pin, Confirmed::Pasted).unwrap();
        },
        &|config| {
            kept_pinning(config, "two", &a_key(3));
            runners::keep_cluster_pin(config, "two", &a_pin(&a_key(4), CLUSTER)).unwrap();
        },
    ];
    for pins in another {
        // As this purlis keeps it, and as an older one did.
        for older in [false, true] {
            let config = tempfile::tempdir().unwrap();
            if older {
                made_on(config.path(), "team", CLUSTER, &a_key(3));
            } else {
                kept_as_made(config.path(), 3);
            }
            assert!(made_here(config.path(), "team", &named(3)));
            pins(config.path());
            assert!(confirm_key(config.path(), "team", &named(3), None).is_err());
            runners::forget_pool_locked(config.path(), "two", &runners::lock(config.path()))
                .unwrap();
            assert!(confirm_key(config.path(), "team", &named(3), None).is_err());
            // The one pinned was not made here.
            assert!(confirm_key(config.path(), "team", &named(4), None).is_err());
        }
    }
}

/// Each draft is marked, not only the one Pool setup is on, and no other answer of it moves.
#[test]
fn a_key_on_any_draft_is_marked_once_another_is_pinned_for_its_cluster() {
    let config = tempfile::tempdir().unwrap();
    let of_another_cluster = drafts::start(config.path(), |draft| {
        draft.made = Some(MadeKey {
            cluster: "another-cluster-uid".to_owned(),
            ..the_key(3)
        });
        Ok(())
    })
    .unwrap();
    let [first, second] = [3, 5].map(|byte| a_draft_with(config.path(), byte));
    let pinned = a_draft_with(config.path(), 4);
    let blank = drafts::start(config.path(), |_| Ok(())).unwrap();

    kept_pinning(config.path(), "two", &a_key(4));

    let replaced = |mut draft: drafts::Draft| {
        draft.made.as_mut().unwrap().replaced = true;
        draft
    };
    assert_eq!(
        drafts::all(config.path()).drafts,
        [
            of_another_cluster,
            replaced(first),
            replaced(second),
            pinned,
            blank
        ]
    );
}

/// Two that differ don't say which is newer. One key counts on whichever draft it is.
#[test]
fn two_drafts_with_different_keys_ask_for_the_paste_until_the_list_says_which_is_newest() {
    let config = tempfile::tempdir().unwrap();
    a_draft_with(config.path(), 3);
    drafts::start(config.path(), |_| Ok(())).unwrap();
    assert!(counts(config.path(), 3), "on a draft Pool setup isn't on");
    a_draft_with(config.path(), 4);
    assert!(!counts(config.path(), 3) && !counts(config.path(), 4));

    kept_as_made(config.path(), 5);
    assert!(counts(config.path(), 5));
    assert!(!counts(config.path(), 3) && !counts(config.path(), 4));
}

/// The list's newest row for a cluster decides alone, also where it was replaced.
#[test]
fn a_draft_never_makes_a_cluster_of_the_list_count_again() {
    let config = tempfile::tempdir().unwrap();
    kept_as_made(config.path(), 3);
    kept_pinning(config.path(), "two", &a_key(4));
    a_draft_with(config.path(), 3);
    assert!(!counts(config.path(), 3));
}

/// The drafts' folder, and the file of `draft` in it.
fn file_of(config: &Path, draft: &drafts::Draft) -> (PathBuf, String) {
    let folder = crate::machine::dir(config).join(drafts::FOLDER);
    (folder, format!("{}.json", draft.id()))
}

/// Does `meanwhile` while the file of `draft` can't be read, then puts it back as it was.
fn with_it_unreadable(config: &Path, draft: &drafts::Draft, meanwhile: impl FnOnce()) {
    let (folder, file) = file_of(config, draft);
    let whole = std::fs::read(folder.join(&file)).unwrap();
    let write = |holds: &[u8]| {
        purlis_same_user::PrivateDirectory::open(&folder)
            .and_then(|folder| folder.replace_file(&file, holds))
            .unwrap();
    };
    write(b"{");
    meanwhile();
    write(&whole);
}

/// It may hold an older key, which nothing can mark while it can't be read.
#[test]
fn a_draft_that_cant_be_read_as_another_key_is_pinned_never_confirms_its_own_after() {
    let config = tempfile::tempdir().unwrap();
    let draft = a_draft_with(config.path(), 3);
    with_it_unreadable(config.path(), &draft, || {
        kept_pinning(config.path(), "two", &a_key(4));
        kept_pinning(config.path(), "three", &a_key(4));
    });
    assert_eq!(drafts::all(config.path()).drafts, [draft]);
    assert!(!counts(config.path(), 3) && !counts(config.path(), 4));
    let pinned = MadeKey {
        context: String::new(),
        replaced: true,
        ..the_key(4)
    };
    assert_eq!(keysmade::read(config.path()).unwrap(), [pinned], "one row");
    // A key made after it counts.
    kept_as_made(config.path(), 5);
    assert!(counts(config.path(), 5));
}

/// The newest row decides already, so none is added: one would stop the key just pinned.
#[test]
fn a_draft_that_cant_be_read_costs_the_key_just_pinned_nothing_where_the_list_has_it() {
    let config = tempfile::tempdir().unwrap();
    let draft = a_draft_with(config.path(), 2);
    kept_as_made(config.path(), 3);
    kept_as_made(config.path(), 4);
    with_it_unreadable(config.path(), &draft, || {
        kept_pinning(config.path(), "two", &a_key(4));
    });
    assert!(counts(config.path(), 4));
    assert!(!counts(config.path(), 3) && !counts(config.path(), 2));
    let older = MadeKey {
        replaced: true,
        ..the_key(3)
    };
    assert_eq!(keysmade::read(config.path()).unwrap(), [older, the_key(4)]);
}

/// A key an older purlis kept in `pool-setup.json`, and this one marked there, keeps its mark as
/// the setup is moved into a draft.
#[test]
fn a_key_marked_before_its_setup_was_moved_still_asks_for_the_paste() {
    for replaced in [false, true] {
        let config = tempfile::tempdir().unwrap();
        let made = MadeKey {
            replaced,
            ..the_key(3)
        };
        let held =
            serde_json::json!({"version": 1, "kind": "cluster", "context": "team", "made": made});
        purlis_same_user::PrivateDirectory::open(&crate::machine::dir(config.path()))
            .and_then(|folder| folder.replace_file(CHOICES_FILE, held.to_string().as_bytes()))
            .unwrap();
        assert_eq!(counts(config.path(), 3), !replaced);
        let moved = drafts::all(config.path()).drafts.remove(0);
        assert_eq!(moved.made, Some(made));
    }
}

/// A list that can't be read may say that the older record's key was replaced.
#[test]
fn a_list_that_cant_be_read_confirms_no_key() {
    let config = tempfile::tempdir().unwrap();
    made_on(config.path(), "team", CLUSTER, &a_key(3));
    let named = a_pin(&a_key(3), CLUSTER);
    assert!(made_here(config.path(), "team", &named));
    purlis_same_user::PrivateDirectory::open(&crate::machine::dir(config.path()))
        .and_then(|folder| folder.replace_file(keysmade::FILE, b"{"))
        .unwrap();
    assert!(!made_here(config.path(), "team", &named));
}

/// **The newest key made here is known to every later setup** (#4495): it confirms itself alone,
/// and only in its own cluster, and the one before it no longer does.
#[test]
fn a_key_made_here_is_known_to_the_setups_after_it() {
    let config = tempfile::tempdir().unwrap();
    choose_cluster(config.path(), "team").unwrap();
    made_on(config.path(), "team", CLUSTER, &a_key(2));
    kept_as_made(config.path(), 3);
    kept_as_made(config.path(), 4);
    let here = |byte, cluster| made_here(config.path(), "team", &a_pin(&a_key(byte), cluster));
    assert!(here(4, CLUSTER) && !here(3, CLUSTER) && !here(2, CLUSTER));
    start_adding(config.path()).unwrap();
    assert!(here(4, CLUSTER) && !here(3, CLUSTER));
    assert!(!here(5, CLUSTER));
    assert!(!here(4, "another-cluster-uid"));
    assert!(
        !made_here(config.path(), "other", &a_pin(&a_key(4), CLUSTER)),
        "on another context"
    );
}

/// A stand-in kubectl where no signing key is there yet, so Install's Signing key makes one, in
/// the cluster whose `kube-system` namespace is [`CLUSTER`].
#[cfg(unix)]
fn a_cluster_without_a_key(dir: &Path) -> crate::clusterpool::Kubectl {
    use std::os::unix::fs::PermissionsExt;
    let script = dir.join("kubectl");
    let answers = format!(
        "#!/bin/sh\ncat > /dev/null\ncase \"$*\" in *kube-system*) \
         printf '{{\"metadata\":{{\"uid\":\"{CLUSTER}\"}}}}' ;; esac\nexit 0\n"
    );
    // Written while nothing forks, so no child holds it open for writing as it is run (ETXTBSY).
    crate::forklock::while_descriptors_are_made(|| {
        std::fs::write(&script, answers).unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    });
    crate::clusterpool::Kubectl::at(script)
}

/// **Install's Signing key keeps the public half of the key it made** (#4495), on the context
/// chosen, and a key that was there keeps nothing.
#[cfg(unix)]
#[test]
fn making_the_signing_key_keeps_its_public_half() {
    let (config, dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    choose_cluster(config.path(), "team").unwrap();
    install_part(
        config.path(),
        &a_cluster_without_a_key(dir.path()),
        install::PartId::SigningKey,
    )
    .unwrap();
    let made = keysmade::read(config.path()).unwrap().remove(0);
    assert_eq!(made.context, "team");
    assert_eq!(made.cluster, CLUSTER);
    let key = OperatorKey::from_spelled(&made.key).unwrap();
    assert!(made_here(config.path(), "team", &a_pin(&key, CLUSTER)));
    assert!(!made_here(
        config.path(),
        "team",
        &a_pin(&key, "another-cluster-uid")
    ));
    // Only the public half: nothing in the file is a private key.
    let text =
        std::fs::read_to_string(crate::machine::dir(config.path()).join("cluster-keys-made.json"))
            .unwrap();
    assert!(text.contains(&made.key), "{text}");
    assert!(!text.contains("PRIVATE"), "{text}");
}

/// **The public half outlives a make that didn't answer** (#4495): the cluster may have taken the
/// key all the same, and one it didn't take confirms nothing.
#[cfg(unix)]
#[test]
fn the_public_half_is_still_kept_where_making_the_key_fails() {
    let (config, dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    choose_cluster(config.path(), "team").unwrap();
    let kubectl = a_cluster_without_a_key(dir.path());
    let script = dir.path().join("kubectl");
    let answers = std::fs::read_to_string(&script).unwrap();
    let failing =
        "case \"$*\" in *\"create secret\"*) echo timed out >&2; exit 1 ;; esac\ncase \"$*\" in";
    // As in `a_cluster_without_a_key`: written while nothing forks.
    crate::forklock::while_descriptors_are_made(|| {
        std::fs::write(&script, answers.replacen("case \"$*\" in", failing, 1)).unwrap();
    });
    let why = install_part(config.path(), &kubectl, install::PartId::SigningKey).unwrap_err();
    assert!(why.to_string().contains("timed out"), "{why}");
    let made = keysmade::read(config.path()).unwrap().remove(0);
    assert_eq!(made.cluster, CLUSTER);
}
