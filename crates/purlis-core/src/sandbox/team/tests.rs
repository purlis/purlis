// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The team's say over how far a person may turn the sandbox down (#2071, PR C).

use super::*;
use crate::sandbox::personal::Choice::{Floor, Off, On};

/// A project at a fresh git repository, its manifest holding `text`, committed by `author`.
fn project(text: &str, author: &str) -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    let made = crate::testgit::run(root.path(), &["init", "-q"]);
    assert!(made.ok(), "{made:?}");
    commit(root.path(), text, author);
    root
}

fn commit(root: &Path, text: &str, author: &str) {
    std::fs::write(root.join("charter.toml"), text).unwrap();
    crate::testgit::run(root, &["add", "charter.toml"]);
    let ran = crate::testgit::run(
        root,
        &[
            "-c",
            &format!("user.name={author}"),
            "-c",
            "user.email=someone@example.invalid",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "a change",
        ],
    );
    assert!(ran.ok(), "{ran:?}");
}

fn head(root: &Path) -> String {
    crate::testgit::run(root, &["rev-parse", "HEAD"])
        .out
        .trim()
        .to_owned()
}

const OFF: &str = "[sandbox]\nmode = \"off\"\n";
const NEVER: &str = "[sandbox]\nmode = \"on\"\npolicy = \"never\"\n";
const NEVER_OFF: &str = "[sandbox]\nmode = \"off\"\npolicy = \"never\"\n";

#[test]
fn the_policy_is_never_or_local_and_absent_is_local() {
    let read = |text: &str| Team::of_text(text);
    assert_eq!(read("").policy, Policy::Local);
    assert_eq!(read("[sandbox]\nmode = \"on\"\n").policy, Policy::Local);
    assert_eq!(
        read("[sandbox]\npolicy = \"local\"\n").policy,
        Policy::Local
    );
    assert_eq!(read(NEVER).policy, Policy::Never);
    // A word that is not one is read as the stricter: a typo never loosens anyone's sandbox.
    for typo in ["\"nevr\"", "\"team-off\"", "true", "1"] {
        assert_eq!(
            read(&format!("[sandbox]\npolicy = {typo}\n")).policy,
            Policy::Never,
            "{typo}"
        );
    }
    assert!(read(OFF).off);
    assert!(!read(NEVER_OFF).off, "never forbids the team's off");
    assert!(!read("[sandbox]\nmode = \"on\"\n").off);
}

#[test]
fn under_local_each_person_takes_their_own_level_and_the_floor_by_default() {
    let bound = Bound::local(false);
    assert_eq!(bound.clamp(None), Floor);
    for chosen in [On, Floor, Off] {
        assert_eq!(bound.clamp(Some(chosen)), chosen);
    }
    assert!(bound.why.is_none());
}

#[test]
fn under_never_nobody_runs_below_the_full_sandbox_and_the_sentence_names_the_policy() {
    let root = project(NEVER, "Ada");
    let bound = allowed_levels(root.path());
    for chosen in [None, Some(On), Some(Floor), Some(Off)] {
        assert_eq!(bound.clamp(chosen), On, "{chosen:?}");
    }
    let why = bound.why.clone().expect("a sentence");
    assert!(why.contains("policy = \"never\""), "{why}");
    // Start without the sandbox is refused, by the same sentence.
    let locks = crate::sandbox::policy::Locks::of(root.path());
    assert!(locks.forbids_opt_out());
    assert_eq!(locks.opt_out_refused().as_deref(), Some(why.as_str()));
}

/// What the app's own fetch of the upstream found there: `commit`, kept where no chat writes.
fn fetched(root: &Path, commit: &str) {
    crate::sandbox::local::keep_fetched_upstream(root, commit).unwrap();
}

/// The commit and author an off on the fetched upstream is named by.
fn upstream(off: &TeamOff) -> Option<&Arrived> {
    match off {
        TeamOff::Asks(Arrival::Upstream(arrived))
        | TeamOff::Accepted(Arrival::Upstream(arrived))
        | TeamOff::KeptOn(Arrival::Upstream(arrived)) => Some(arrived),
        _ => None,
    }
}

#[test]
fn a_team_s_off_on_the_fetched_upstream_waits_for_each_person_s_accept_naming_its_commit_and_author()
 {
    let root = project(OFF, "Ada Lovelace");
    let sha = head(root.path());
    fetched(root.path(), &sha);
    // Until the person answers, their chats run at their own level, or the floor.
    let off = team_off(root.path());
    assert!(matches!(off, TeamOff::Asks(_)), "{off:?}");
    let arrived = upstream(&off).expect("named");
    assert_eq!(arrived.commit, sha);
    assert_eq!(arrived.author, "Ada Lovelace");
    let said = Arrival::Upstream(arrived.clone()).said();
    assert!(said.contains(&sha[..7]), "{said}");
    assert!(said.contains("Ada Lovelace"), "{said}");
    assert_eq!(allowed_levels(root.path()).clamp(None), Floor);
    assert_eq!(level_for(root.path(), None), Floor);

    // Accepted: no sandbox, from each chat's next start.
    answer(root.path(), true).unwrap();
    assert!(matches!(team_off(root.path()), TeamOff::Accepted(_)));
    assert_eq!(allowed_levels(root.path()).clamp(None), Off);
    assert_eq!(level_for(root.path(), None), Off);
    // A level the person chose themselves still stands.
    assert_eq!(allowed_levels(root.path()).clamp(Some(On)), On);

    // Changed their mind in Settings: kept on.
    answer(root.path(), false).unwrap();
    assert!(matches!(team_off(root.path()), TeamOff::KeptOn(_)));
    assert_eq!(allowed_levels(root.path()).clamp(None), Floor);
}

#[test]
fn a_local_commit_not_on_the_fetched_upstream_is_called_local_with_no_author() {
    let root = project("[sandbox]\nmode = \"on\"\n", "Ada");
    let before = head(root.path());
    commit(root.path(), OFF, "Ada Lovelace");
    let sha = head(root.path());
    let said_of = |off: TeamOff| match off {
        TeamOff::Asks(arrival) => {
            assert_eq!(arrival, Arrival::Local);
            arrival.said()
        }
        other => panic!("{other:?}"),
    };
    let quiet = |said: &str| {
        assert!(said.contains("local"), "{said}");
        assert!(said.contains("upstream"), "{said}");
        assert!(!said.contains("Ada"), "{said}");
        assert!(!said.contains(&sha[..7]), "{said}");
    };
    // Nothing fetched by the app: local.
    quiet(&said_of(team_off(root.path())));
    // The app's fetch found the upstream before the off: still local.
    fetched(root.path(), &before);
    quiet(&said_of(team_off(root.path())));
    // A remote-tracking ref in the clone is no proof: anything in the clone may write one.
    let moved = crate::testgit::run(
        root.path(),
        &["update-ref", "refs/remotes/origin/main", &sha],
    );
    assert!(moved.ok(), "{moved:?}");
    quiet(&said_of(team_off(root.path())));
    // Nor is an object that stands in for the upstream's.
    let grafted = crate::testgit::run(root.path(), &["replace", "--graft", &before, &sha]);
    assert!(grafted.ok(), "{grafted:?}");
    quiet(&said_of(team_off(root.path())));
    // The answer is still the person's to give, and it holds.
    answer(root.path(), false).unwrap();
    assert!(matches!(
        team_off(root.path()),
        TeamOff::KeptOn(Arrival::Local)
    ));
}

#[test]
fn a_history_rewritten_under_an_unchanged_off_asks_nobody_again() {
    let root = project(OFF, "Ada");
    answer(root.path(), false).unwrap();
    // Rewritten: the off now sits in another commit, by another name.
    let amended = crate::testgit::run(
        root.path(),
        &[
            "-c",
            "user.name=Someone Else",
            "-c",
            "user.email=else@example.invalid",
            "commit",
            "-q",
            "--amend",
            "--reset-author",
            "-m",
            "rewritten",
        ],
    );
    assert!(amended.ok(), "{amended:?}");
    assert!(matches!(team_off(root.path()), TeamOff::KeptOn(_)));
    // And again, in a commit of its own on top.
    commit(root.path(), &format!("{OFF}# again\n"), "Someone Else");
    assert!(matches!(team_off(root.path()), TeamOff::KeptOn(_)));
    // An accept holds the same way.
    answer(root.path(), true).unwrap();
    commit(root.path(), &format!("{OFF}# and again\n"), "Someone Else");
    assert!(matches!(team_off(root.path()), TeamOff::Accepted(_)));
}

#[test]
fn the_answer_is_kept_where_no_chat_writes_and_an_off_seen_to_leave_and_return_asks_again() {
    let root = project(OFF, "Ada");
    answer(root.path(), true).unwrap();
    // Not in the project: a chat could write there.
    assert!(!root.path().join(crate::profiles::LOCAL_FILE).exists());
    assert_eq!(
        crate::sandbox::local::team_off_answer(root.path()).map(|one| one.accepted),
        Some(true)
    );
    // Turned on, then off again in a later commit: asked again.
    commit(root.path(), "[sandbox]\nmode = \"on\"\n", "Bob");
    assert!(matches!(team_off(root.path()), TeamOff::No));
    assert_eq!(crate::sandbox::local::team_off_answer(root.path()), None);
    commit(root.path(), OFF, "Bob");
    assert!(matches!(team_off(root.path()), TeamOff::Asks(_)));
    assert_eq!(allowed_levels(root.path()).clamp(None), Floor);

    // The same where the file on disk says on for a while, with no commit.
    answer(root.path(), true).unwrap();
    std::fs::write(
        root.path().join("charter.toml"),
        "[sandbox]\nmode = \"on\"\n",
    )
    .unwrap();
    assert!(matches!(team_off(root.path()), TeamOff::No));
    std::fs::write(root.path().join("charter.toml"), OFF).unwrap();
    assert!(matches!(team_off(root.path()), TeamOff::Asks(_)));
}

#[test]
fn an_off_not_committed_is_not_answered() {
    // An off nobody committed (a working-tree edit) asks nobody and turns nothing off.
    let loose = project("[sandbox]\nmode = \"on\"\n", "Ada");
    std::fs::write(loose.path().join("charter.toml"), OFF).unwrap();
    assert!(matches!(team_off(loose.path()), TeamOff::NotCommitted));
    // The level is the committed file's (the Q308 follow-up): `HEAD` still turns the full
    // sandbox on, so the working tree's off loosens nothing at all.
    assert_eq!(allowed_levels(loose.path()).clamp(None), On);
    assert!(answer(loose.path(), true).is_err());
}

#[test]
fn never_with_off_is_refused_and_asks_nobody() {
    let root = project(NEVER_OFF, "Ada");
    assert!(matches!(team_off(root.path()), TeamOff::No));
    assert_eq!(allowed_levels(root.path()).clamp(None), On);
    assert!(answer(root.path(), true).is_err());
}

#[test]
fn under_never_the_personal_switch_is_refused_naming_the_policy() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("charter.toml"), NEVER).unwrap();
    for lower in [Floor, Off] {
        let why = crate::sandbox::personal::set_by_you(root.path(), None, Some(lower))
            .expect_err("refused");
        assert!(why.contains("policy = \"never\""), "{why}");
        let why = crate::sandbox::personal::set_by_you(root.path(), Some("qa"), Some(lower))
            .expect_err("refused");
        assert!(why.contains("policy = \"never\""), "{why}");
    }
    // The full sandbox, and taking a level out, are still yours to set.
    crate::sandbox::personal::set_by_you(root.path(), None, Some(On)).unwrap();
    crate::sandbox::personal::set_by_you(root.path(), None, None).unwrap();
    // Without a policy, every level is.
    let free = tempfile::tempdir().unwrap();
    crate::sandbox::personal::set_by_you(free.path(), None, Some(Off)).unwrap();
}

#[test]
fn a_mode_changed_in_another_table_names_the_commit_the_off_arrived_in() {
    // Review of #2139: only `[sandbox].mode` says when the team's off arrived.
    let root = project(OFF, "Ada");
    let first = head(root.path());
    answer(root.path(), true).unwrap();
    commit(
        root.path(),
        "[plane]\nmode = \"pr\"\n\n[sandbox]\nmode = \"off\"\n",
        "Bob",
    );
    commit(
        root.path(),
        "[plane]\nmode = \"off\"\n\n[repos.app]\nmode = \"pr\"\n\n[sandbox]\nmode = \"off\"\n",
        "Bob",
    );
    fetched(root.path(), &head(root.path()));
    let off = team_off(root.path());
    assert!(matches!(off, TeamOff::Accepted(_)), "{off:?}");
    let arrived = upstream(&off).expect("named");
    assert_eq!(arrived.commit, first);
    assert_eq!(arrived.author, "Ada");
}

/// #2071: in a project that turned the full sandbox on, a person who chose nothing runs at it,
/// so their level, not the bound's default, is what may take a chat below it.
#[test]
fn in_a_project_at_the_full_sandbox_a_person_who_chose_nothing_runs_at_it() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(
        root.path().join("charter.toml"),
        "[sandbox]\nmode = \"on\"\n",
    )
    .unwrap();
    let bound = allowed_levels(root.path());
    assert_eq!(bound.clamp(None), On);
    assert_eq!(bound.clamp(Some(Floor)), Floor);
    assert_eq!(bound.lowest, Off);
}

/// A commit of HEAD's tree on `parent`, made without moving HEAD: a commit of the upstream's
/// that this clone has fetched but not checked out.
fn commit_on(root: &Path, parent: &str, message: &str) -> String {
    let made = crate::testgit::run(
        root,
        &[
            "-c",
            "user.name=Upstream",
            "-c",
            "user.email=upstream@example.invalid",
            "commit-tree",
            "HEAD^{tree}",
            "-p",
            parent,
            "-m",
            message,
        ],
    );
    assert!(made.ok(), "{made:?}");
    made.out.trim().to_owned()
}

/// Where the clone keeps `id` as a loose object.
fn loose(root: &Path, id: &str) -> std::path::PathBuf {
    root.join(".git/objects").join(&id[..2]).join(&id[2..])
}

/// The object kept under `id` is replaced by `bytes`, as written to the clone's own store.
fn substitute(root: &Path, id: &str, bytes: &[u8]) {
    let at = loose(root, id);
    assert!(at.exists(), "{at:?}");
    std::fs::remove_file(&at).unwrap();
    std::fs::write(&at, bytes).unwrap();
}

/// A commit like `id`, but naming `parent` as its parent, written to the store under its own id:
/// the loose object's bytes.
fn forged(root: &Path, id: &str, parent: &str) -> Vec<u8> {
    let read = crate::testgit::run(root, &["cat-file", "commit", id]);
    assert!(read.ok(), "{read:?}");
    let text: String = read
        .out
        .lines()
        .map(|line| {
            if line.starts_with("parent ") {
                format!("parent {parent}\n")
            } else {
                format!("{line}\n")
            }
        })
        .collect();
    let file = root.join(".git/forged");
    std::fs::write(&file, text).unwrap();
    let written = crate::testgit::run(
        root,
        &["hash-object", "-w", "-t", "commit", file.to_str().unwrap()],
    );
    assert!(written.ok(), "{written:?}");
    std::fs::read(loose(root, written.out.trim())).unwrap()
}

#[test]
fn an_off_further_down_the_fetched_upstream_s_history_is_named() {
    let root = project(OFF, "Ada Lovelace");
    let sha = head(root.path());
    let next = commit_on(root.path(), &sha, "next");
    let upstream_head = commit_on(root.path(), &next, "and next");
    fetched(root.path(), &upstream_head);
    let off = team_off(root.path());
    let arrived = upstream(&off).expect("named");
    assert_eq!(arrived.commit, sha);
    assert_eq!(arrived.author, "Ada Lovelace");
}

#[test]
fn a_substituted_or_damaged_object_on_the_way_to_the_fetched_upstream_calls_the_off_local() {
    // The upstream went on from the project's first commit; the off is a local commit beside it.
    let root = project("[sandbox]\nmode = \"on\"\n", "Ada");
    let before = head(root.path());
    let between = commit_on(root.path(), &before, "between");
    let upstream_head = commit_on(root.path(), &between, "upstream");
    commit(root.path(), OFF, "Ada Lovelace");
    let sha = head(root.path());
    fetched(root.path(), &upstream_head);
    assert!(matches!(
        team_off(root.path()),
        TeamOff::Asks(Arrival::Local)
    ));

    // The commit between them, in the clone's store, now names the off as its parent.
    let bytes = forged(root.path(), &between, &sha);
    substitute(root.path(), &between, &bytes);
    let off = team_off(root.path());
    assert!(matches!(off, TeamOff::Asks(Arrival::Local)), "{off:?}");

    // A damaged object reads as local too.
    substitute(root.path(), &between, b"not an object");
    let off = team_off(root.path());
    assert!(matches!(off, TeamOff::Asks(Arrival::Local)), "{off:?}");
}

#[test]
fn a_substituted_object_on_an_off_the_upstream_does_hold_calls_it_local() {
    // The off is on the upstream, but a commit on the way to it reads other than it was written.
    let root = project(OFF, "Ada Lovelace");
    let sha = head(root.path());
    let next = commit_on(root.path(), &sha, "next");
    let upstream_head = commit_on(root.path(), &next, "and next");
    fetched(root.path(), &upstream_head);
    assert!(upstream(&team_off(root.path())).is_some());
    // Same parent, other bytes: a message changed under the same id.
    let reworded = {
        let read = crate::testgit::run(root.path(), &["cat-file", "commit", &next]);
        let file = root.path().join(".git/reworded");
        std::fs::write(&file, read.out.replace("next", "other")).unwrap();
        let written = crate::testgit::run(
            root.path(),
            &["hash-object", "-w", "-t", "commit", file.to_str().unwrap()],
        );
        assert!(written.ok(), "{written:?}");
        std::fs::read(loose(root.path(), written.out.trim())).unwrap()
    };
    substitute(root.path(), &next, &reworded);
    // What was verified is kept by the ids it was verified of, which name the bytes it read: a
    // store changed under the same ids takes nothing back from it (#7901).
    assert!(upstream(&team_off(root.path())).is_some());
    // Read again, the substituted bytes are not the ones their id names.
    kept::forget(root.path());
    let off = team_off(root.path());
    assert!(matches!(off, TeamOff::Asks(Arrival::Local)), "{off:?}");
}

#[test]
fn a_grafts_file_calls_the_off_local() {
    let root = project("[sandbox]\nmode = \"on\"\n", "Ada");
    let before = head(root.path());
    let upstream_head = commit_on(root.path(), &before, "upstream");
    commit(root.path(), OFF, "Ada Lovelace");
    let sha = head(root.path());
    fetched(root.path(), &upstream_head);
    // A graft gives the upstream's commit the off as its parent.
    let info = root.path().join(".git/info");
    std::fs::create_dir_all(&info).unwrap();
    std::fs::write(info.join("grafts"), format!("{upstream_head} {sha}\n")).unwrap();
    let off = team_off(root.path());
    assert!(matches!(off, TeamOff::Asks(Arrival::Local)), "{off:?}");
    // And with the graft gone, the off is local still: it never was on the upstream.
    std::fs::remove_file(info.join("grafts")).unwrap();
    let off = team_off(root.path());
    assert!(matches!(off, TeamOff::Asks(Arrival::Local)), "{off:?}");
}

/// A project whose upstream's last commit, by Bob, changed the manifest without turning the
/// sandbox off, and a local commit on top that did: the root, the upstream's commit and the
/// local one.
fn an_off_on_top_of_the_upstream() -> (tempfile::TempDir, String, String) {
    let root = project("[sandbox]\nmode = \"on\"\n", "Ada");
    commit(root.path(), "[sandbox]\nmode = \"on\"\n# reviewed\n", "Bob");
    let upstream_head = head(root.path());
    fetched(root.path(), &upstream_head);
    commit(root.path(), OFF, "Eve");
    let local = head(root.path());
    assert!(matches!(
        team_off(root.path()),
        TeamOff::Asks(Arrival::Local)
    ));
    (root, upstream_head, local)
}

/// The id `spec` names, as `rev-parse` reads it.
fn id_of(root: &Path, spec: &str) -> String {
    let read = crate::testgit::run(root, &["rev-parse", spec]);
    assert!(read.ok(), "{read:?}");
    read.out.trim().to_owned()
}

#[test]
fn a_substituted_tree_of_an_upstream_commit_never_names_it_as_the_off_s() {
    let (root, upstream_head, local) = an_off_on_top_of_the_upstream();
    // The upstream commit's tree, in the clone's store, now holds the local commit's manifest.
    let tree = id_of(root.path(), &format!("{upstream_head}^{{tree}}"));
    let bytes = std::fs::read(loose(
        root.path(),
        &id_of(root.path(), &format!("{local}^{{tree}}")),
    ))
    .unwrap();
    substitute(root.path(), &tree, &bytes);
    let said = match team_off(root.path()) {
        TeamOff::Asks(arrival) => {
            assert_eq!(arrival, Arrival::Local);
            arrival.said()
        }
        other => panic!("{other:?}"),
    };
    assert!(!said.contains("Bob"), "{said}");
    assert!(!said.contains(&upstream_head[..7]), "{said}");
    assert!(said.contains("local"), "{said}");
}

#[test]
fn a_substituted_manifest_of_an_upstream_commit_never_names_it_as_the_off_s() {
    let (root, upstream_head, local) = an_off_on_top_of_the_upstream();
    // The upstream commit's manifest, in the clone's store, now reads as the local one's.
    let manifest = id_of(root.path(), &format!("{upstream_head}:charter.toml"));
    let bytes = std::fs::read(loose(
        root.path(),
        &id_of(root.path(), &format!("{local}:charter.toml")),
    ))
    .unwrap();
    substitute(root.path(), &manifest, &bytes);
    let off = team_off(root.path());
    assert!(matches!(off, TeamOff::Asks(Arrival::Local)), "{off:?}");
}

#[test]
fn an_off_the_upstream_has_since_turned_back_on_is_called_local() {
    // Bob turned it off upstream; Ada turned it back on, and that is the upstream fetched.
    let root = project(OFF, "Bob");
    let off_commit = head(root.path());
    commit(root.path(), "[sandbox]\nmode = \"on\"\n", "Ada");
    fetched(root.path(), &head(root.path()));
    // The clone goes back to Bob's commit: on the upstream's history, but not its off.
    let back = crate::testgit::run(root.path(), &["reset", "-q", "--hard", &off_commit]);
    assert!(back.ok(), "{back:?}");
    let off = team_off(root.path());
    assert!(matches!(off, TeamOff::Asks(Arrival::Local)), "{off:?}");
    // Turned off again upstream, and fetched: named by the commit that holds the off now.
    commit(root.path(), "[sandbox]\nmode = \"on\"\n", "Ada");
    commit(root.path(), OFF, "Carol");
    let again = head(root.path());
    fetched(root.path(), &again);
    let off = team_off(root.path());
    let arrived = upstream(&off).expect("named");
    assert_eq!(arrived.commit, again);
    assert_eq!(arrived.author, "Carol");
}

/// The tree of `commit`, as an id.
fn tree_of(root: &Path, commit: &str) -> gix::ObjectId {
    let id = id_of(root, &format!("{commit}^{{tree}}"));
    gix::ObjectId::from_hex(id.as_bytes()).unwrap()
}

#[cfg(unix)]
#[test]
fn an_executable_manifest_is_read_as_the_file_it_is() {
    use std::os::unix::fs::PermissionsExt as _;
    let root = project("[sandbox]\nmode = \"on\"\n", "Ada");
    let manifest = root.path().join("charter.toml");
    std::fs::set_permissions(&manifest, std::fs::Permissions::from_mode(0o755)).unwrap();
    commit(root.path(), OFF, "Ada Lovelace");
    let sha = head(root.path());
    let mode = crate::testgit::run(root.path(), &["ls-tree", "HEAD", "charter.toml"]);
    assert!(mode.out.starts_with("100755"), "{mode:?}");
    let path = vec!["charter.toml".to_owned()];
    assert_eq!(
        written_off(&History::of(root.path()), tree_of(root.path(), &sha), &path),
        Some(true)
    );
    fetched(root.path(), &sha);
    let off = team_off(root.path());
    assert_eq!(
        upstream(&off).map(|arrived| arrived.author.as_str()),
        Some("Ada Lovelace")
    );
}

#[cfg(unix)]
#[test]
fn a_symlinked_manifest_turns_nothing_off_in_the_history() {
    let root = project("[sandbox]\nmode = \"on\"\n", "Ada");
    std::fs::write(root.path().join("real.toml"), OFF).unwrap();
    std::fs::remove_file(root.path().join("charter.toml")).unwrap();
    std::os::unix::fs::symlink("real.toml", root.path().join("charter.toml")).unwrap();
    let added = crate::testgit::run(root.path(), &["add", "real.toml", "charter.toml"]);
    assert!(added.ok(), "{added:?}");
    let made = crate::testgit::run(
        root.path(),
        &[
            "-c",
            "user.name=Ada Lovelace",
            "-c",
            "user.email=someone@example.invalid",
            "commit",
            "-q",
            "-m",
            "a link",
        ],
    );
    assert!(made.ok(), "{made:?}");
    let sha = head(root.path());
    let mode = crate::testgit::run(root.path(), &["ls-tree", "HEAD", "charter.toml"]);
    assert!(mode.out.starts_with("120000"), "{mode:?}");
    let path = vec!["charter.toml".to_owned()];
    assert_eq!(
        written_off(&History::of(root.path()), tree_of(root.path(), &sha), &path),
        Some(false)
    );
    fetched(root.path(), &sha);
    let off = team_off(root.path());
    assert!(upstream(&off).is_none(), "{off:?}");
}

#[test]
fn a_sha_256_repository_s_off_is_called_local() {
    let root = tempfile::tempdir().unwrap();
    let made = crate::testgit::run(root.path(), &["init", "-q", "--object-format=sha256"]);
    assert!(made.ok(), "{made:?}");
    commit(root.path(), OFF, "Ada Lovelace");
    let sha = head(root.path());
    assert_eq!(sha.len(), 64, "{sha}");
    fetched(root.path(), &sha);
    let off = team_off(root.path());
    assert!(matches!(off, TeamOff::Asks(Arrival::Local)), "{off:?}");
    assert!(!written_ancestor(&History::of(root.path()), &sha, &sha));
    assert_eq!(written_arrival(&History::of(root.path()), &sha), None);
}

/// Q241 (T1-24's review, 2): **setup's row is bounded before the project is there.** A project
/// not made yet has no policy of its own, so its bound is this machine's: every level, Basic
/// sandbox by default, or the full sandbox alone where an administrator's lock requires it,
/// with the lock's reason.
#[test]
fn a_new_project_s_bound_is_this_machine_s_lock() {
    use crate::sandbox::policy::{Locks, set_for_this_test};
    set_for_this_test(Locks::none());
    assert_eq!(allowed_levels_for_a_new_project(), Bound::local(false));

    set_for_this_test(Locks::parse(
        r#"{"owner": "Platform team", "sandbox": {"opt-out": false}}"#,
        Path::new("/Library/Application Support/purlis/policy.json"),
    ));
    let bound = allowed_levels_for_a_new_project();
    set_for_this_test(Locks::none());
    assert_eq!((bound.lowest, bound.default), (On, On));
    assert!(!bound.allows(Floor) && !bound.allows(Off));
    assert!(
        bound
            .why
            .as_deref()
            .is_some_and(|why| why.contains("Platform team")),
        "{bound:?}"
    );
}

// ---- The Q308 follow-up, item 1: the team's off is the sandbox family's press ---------------

#[test]
fn the_team_s_accept_is_the_sandbox_family_s_press() {
    let _home = crate::sandbox::local::OwnConfigHome::new();
    let root = project(OFF, "Ada");
    use crate::enforcement::{SandboxLevel, level_waiting};
    assert_eq!(
        level_waiting(root.path()),
        Some((SandboxLevel::Floor, SandboxLevel::Off))
    );
    answer(root.path(), true).unwrap();
    assert_eq!(level_waiting(root.path()), None);
    assert_eq!(allowed_levels(root.path()).clamp(None), Off);
    // Kept on is a tightening: the floor again, and the press waits again.
    answer(root.path(), false).unwrap();
    assert_eq!(allowed_levels(root.path()).clamp(None), Floor);
    assert_eq!(
        level_waiting(root.path()),
        Some((SandboxLevel::Floor, SandboxLevel::Off))
    );
}

#[test]
fn the_policy_press_on_a_team_s_off_answers_its_ask_too() {
    let _home = crate::sandbox::local::OwnConfigHome::new();
    let root = project(OFF, "Ada");
    assert!(matches!(team_off(root.path()), TeamOff::Asks(_)));
    crate::enforcement::press(root.path(), &crate::enforcement::digest_of(root.path()))
        .expect("pressed");
    assert!(matches!(team_off(root.path()), TeamOff::Accepted(_)));
    assert_eq!(allowed_levels(root.path()).clamp(None), Off);
}

/// What `team_off` answers for the project at `root`, and how many programs it started.
fn team_off_counted(root: &Path) -> (TeamOff, usize) {
    let (off, tally) = crate::forklock::counting::counted(|| team_off(root));
    (off, tally.started)
}

/// #7901 (FS-C1b): **a committed off read again, unchanged, starts no program.** The arrival is
/// kept by what it was read from (`HEAD`, the manifest's blob there, the upstream purlis
/// fetched, whether the repository has grafts or is shallow), each read in-process.
#[test]
fn a_committed_off_read_again_unchanged_starts_no_program() {
    let root = project(OFF, "Ada Lovelace");
    let sha = head(root.path());
    fetched(root.path(), &sha);
    let (first, started) = team_off_counted(root.path());
    assert!(upstream(&first).is_some(), "{first:?}");
    assert!(started > 0, "the first read reads the history");
    let (again, started) = team_off_counted(root.path());
    assert_eq!(again, first);
    assert_eq!(started, 0, "read again unchanged");
}

/// #7901: **a fetch that moves the upstream reads the arrival again**: a local off the app's
/// fetch then finds on the upstream is named by its commit and author.
#[test]
fn a_fetch_that_moves_the_upstream_changes_the_answer() {
    let root = project(OFF, "Ada Lovelace");
    let sha = head(root.path());
    assert!(matches!(
        team_off(root.path()),
        TeamOff::Asks(Arrival::Local)
    ));
    fetched(root.path(), &sha);
    let off = team_off(root.path());
    let arrived = upstream(&off).expect("named once fetched");
    assert_eq!(arrived.commit, sha);
    assert_eq!(arrived.author, "Ada Lovelace");
}

/// #7901: **grafts that appear under an unchanged `HEAD` read the arrival again**, and call the
/// off local.
#[test]
fn grafts_that_appear_change_the_answer() {
    let root = project(OFF, "Ada Lovelace");
    let sha = head(root.path());
    fetched(root.path(), &sha);
    assert!(upstream(&team_off(root.path())).is_some());
    let info = root.path().join(".git/info");
    std::fs::create_dir_all(&info).unwrap();
    std::fs::write(info.join("grafts"), format!("{sha}\n")).unwrap();
    let off = team_off(root.path());
    assert!(matches!(off, TeamOff::Asks(Arrival::Local)), "{off:?}");
}

/// #7901: **a commit that moves `HEAD` reads the arrival again**, the upstream fetched unchanged:
/// an off turned on and off again locally is this clone's own.
#[test]
fn a_commit_that_moves_head_changes_the_answer() {
    let root = project(OFF, "Ada Lovelace");
    fetched(root.path(), &head(root.path()));
    assert!(upstream(&team_off(root.path())).is_some());
    commit(root.path(), "[sandbox]\nmode = \"on\"\n", "Bob");
    commit(root.path(), OFF, "Carol");
    let off = team_off(root.path());
    assert!(matches!(off, TeamOff::Asks(Arrival::Local)), "{off:?}");
}

/// What a test does between an arrival's read and its second stamp.
type AfterRead = Box<dyn Fn(&History<'_>)>;

thread_local! {
    static AFTER_READ: std::cell::RefCell<Option<AfterRead>> =
        const { std::cell::RefCell::new(None) };
}

/// [`arrival`]'s seam between its read and its second stamp.
pub(super) fn after_read(history: &History<'_>) {
    AFTER_READ.with_borrow(|hook| {
        if let Some(hook) = hook {
            hook(history);
        }
    });
}

/// `then`, with `hook` run on this thread between each arrival's read and its second stamp.
fn with_after_read<T>(hook: impl Fn(&History<'_>) + 'static, then: impl FnOnce() -> T) -> T {
    /// Takes the hook away when dropped, so a panic in `then` leaves none behind.
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            AFTER_READ.set(None);
        }
    }
    AFTER_READ.set(Some(Box::new(hook)));
    let _reset = Reset;
    then()
}

/// #8100: **a panic under the after-read hook takes the hook away**, so the next test on the
/// thread reads with none.
#[test]
fn a_panic_under_the_after_read_hook_takes_it_away() {
    let panicked = std::panic::catch_unwind(|| with_after_read(|_| {}, || panic!("on the way")));
    assert!(panicked.is_err());
    assert!(
        AFTER_READ.with_borrow(Option::is_none),
        "the hook is still set"
    );
}

/// #7901 (review, B1): **a `shallow` file that changes under an unchanged `HEAD` reads the
/// arrival again**: it says where the history read back stops, and no id names it.
#[test]
fn a_shallow_file_that_changes_under_an_unchanged_head_reads_again() {
    let root = project(OFF, "Ada Lovelace");
    let sha = head(root.path());
    fetched(root.path(), &sha);
    assert!(upstream(&team_off(root.path())).is_some());
    assert_eq!(team_off_counted(root.path()).1, 0, "kept");
    std::fs::write(root.path().join(".git/shallow"), format!("{sha}\n")).unwrap();
    assert!(
        team_off_counted(root.path()).1 > 0,
        "a shallow file appeared"
    );
    assert_eq!(team_off_counted(root.path()).1, 0, "kept again");
    std::fs::write(root.path().join(".git/shallow"), format!("{sha}\n{sha}\n")).unwrap();
    assert!(
        team_off_counted(root.path()).1 > 0,
        "the shallow file changed"
    );
}

/// #7901 (review, B1, SF3): **an ask git did not answer is noted**: no run, no exit code (git
/// was stopped), or a refusal, which git also gives for passing reasons.
#[test]
fn an_ask_git_did_not_answer_is_noted_unanswered() {
    let root = project(OFF, "Ada Lovelace");
    let code = |run: &Option<i32>| *run;
    let answered = |run: Option<Option<i32>>, any_exit_answers: bool| {
        let history = History::of(root.path());
        let kept = history.answer(run, code, any_exit_answers);
        (kept, history.answered())
    };
    assert_eq!(answered(None, false), (None, false));
    assert_eq!(answered(Some(None), false), (None, false));
    assert_eq!(answered(Some(None), true), (None, false));
    assert_eq!(answered(Some(Some(128)), false), (None, false));
    assert_eq!(answered(Some(Some(128)), true), (Some(Some(128)), true));
    assert_eq!(answered(Some(Some(0)), false), (Some(Some(0)), true));
}

/// #7901 (review, B1): **a read with an ask unanswered keeps nothing**, and the next read
/// starts programs again.
#[test]
fn a_read_with_an_ask_unanswered_keeps_nothing() {
    let root = project(OFF, "Ada Lovelace");
    fetched(root.path(), &head(root.path()));
    let off = with_after_read(
        |history| history.unanswered.set(true),
        || team_off(root.path()),
    );
    assert!(upstream(&off).is_some(), "{off:?}");
    assert!(team_off_counted(root.path()).1 > 0, "nothing was kept");
    assert_eq!(team_off_counted(root.path()).1, 0, "answered, it is kept");
}

/// #7901 (review, B2): **a change made while the arrival is read keeps nothing**, so its answer
/// never comes back under the stamp it was not read from once the change is undone.
#[test]
fn a_change_made_while_the_arrival_is_read_keeps_nothing() {
    let root = project(OFF, "Ada Lovelace");
    let sha = head(root.path());
    fetched(root.path(), &sha);
    let shallow = root.path().join(".git/shallow");
    let during = shallow.clone();
    let off = with_after_read(
        move |_| std::fs::write(&during, format!("{sha}\n")).unwrap(),
        || team_off(root.path()),
    );
    assert!(upstream(&off).is_some(), "{off:?}");
    std::fs::remove_file(&shallow).unwrap();
    assert!(team_off_counted(root.path()).1 > 0, "nothing was kept");
}

/// #7901 (review, B2): **the read asks for the commit stamped**, by its id: `HEAD` moved since
/// is not what it reads back from.
#[test]
fn the_read_asks_for_the_commit_stamped() {
    let root = project(OFF, "Ada Lovelace");
    let sha = head(root.path());
    fetched(root.path(), &sha);
    let stamp = kept::stamp(root.path()).unwrap();
    commit(root.path(), "[sandbox]\nmode = \"on\"\n", "Bob");
    commit(root.path(), OFF, "Carol");
    // A fetch since then moves the upstream too (#8100), to Bob's commit, where the sandbox is
    // on: read from it, the off would be local.
    let bob = crate::testgit::run(root.path(), &["rev-parse", "HEAD~1"])
        .out
        .trim()
        .to_owned();
    fetched(root.path(), &bob);
    let held = crate::enforcement::held_repository(root.path())
        .expect("the project's repository")
        .expect("a repository");
    let history = History::read_from(root.path(), Some(&stamp), &held);
    assert_eq!(
        history.upstream.as_deref(),
        Some(sha.as_str()),
        "the upstream stamped"
    );
    let arrived = arrived(&history).expect("off at the commit stamped");
    assert_eq!(
        (arrived.commit.as_str(), arrived.author.as_str()),
        (sha.as_str(), "Ada Lovelace")
    );
    let named = match arrival_read(&history) {
        Some(Arrival::Upstream(arrived)) => Some((arrived.commit, arrived.author)),
        _ => None,
    };
    assert_eq!(
        named,
        Some((sha.clone(), "Ada Lovelace".to_owned())),
        "named from the upstream stamped"
    );
    assert!(history.answered());
}

/// #7901 (review, SF3): **git's refusal of a read the stamp says has an answer is unanswered**:
/// a `show` of a manifest the stamp holds, and a `log`. A `show` of a manifest the stamp says is
/// not there is answered by the refusal.
#[test]
fn a_refused_show_or_log_is_unanswered() {
    let root = project(OFF, "Ada Lovelace");
    // A commit the repository does not hold: its show is refused.
    let mut history = History::of(root.path());
    history.head = "1".repeat(40);
    assert_eq!(arrived(&history), None);
    assert!(!history.answered(), "the stamp holds a manifest");
    let mut history = History::of(root.path());
    history.head = "1".repeat(40);
    history.manifest_at_head = Some(false);
    assert_eq!(arrived(&history), None);
    assert!(history.answered(), "the stamp holds none");
    // A parent git cannot read: `HEAD`'s manifest is shown, and the log refused.
    let root = project("[sandbox]\nmode = \"on\"\n", "Bob");
    let parent = head(root.path());
    commit(root.path(), OFF, "Ada Lovelace");
    std::fs::remove_file(loose(root.path(), &parent)).unwrap();
    let history = History::of(root.path());
    assert_eq!(history.manifest_at_head, Some(true));
    assert_eq!(arrived(&history), None);
    assert!(!history.answered(), "the log was refused");
}

/// #8100: **an object missing on the way is unanswered**: `cat-file --batch` names it missing
/// and exits 0, and in a partial clone it can arrive later with no stamp moving, so what was
/// read without it is not kept.
#[test]
fn a_missing_tree_or_blob_on_the_way_is_unanswered() {
    let root = project(OFF, "Ada Lovelace");
    let sha = head(root.path());
    let tree = tree_of(root.path(), &sha);
    let path = ["charter.toml".to_owned()];
    let history = History::of(root.path());
    assert_eq!(written_off(&history, tree, &path), Some(true));
    assert!(history.answered());
    std::fs::remove_file(loose(
        root.path(),
        &id_of(root.path(), &format!("{sha}:charter.toml")),
    ))
    .unwrap();
    let history = History::of(root.path());
    assert_eq!(written_off(&history, tree, &path), None);
    assert!(!history.answered(), "the blob is missing");
    std::fs::remove_file(loose(root.path(), &tree.to_string())).unwrap();
    let history = History::of(root.path());
    assert_eq!(written_off(&history, tree, &path), None);
    assert!(!history.answered(), "the tree is missing");
}

/// #8100: **a read whose stamp moved while it read never lets go of another read's answer**:
/// one that read from the stamp as it now stands, and kept what it read, while this one read.
#[test]
fn a_read_whose_stamp_moved_keeps_what_another_read_kept_meanwhile() {
    let root = project(OFF, "Ada Lovelace");
    let sha = head(root.path());
    fetched(root.path(), &sha);
    let at = root.path().to_path_buf();
    let off = with_after_read(
        move |_| {
            std::fs::write(at.join(".git/shallow"), format!("{sha}\n")).unwrap();
            // Another thread, with no hook, reads and keeps the stamp as it now stands.
            let other = at.clone();
            let kept = std::thread::spawn(move || team_off(&other)).join().unwrap();
            assert!(upstream(&kept).is_some(), "{kept:?}");
        },
        || team_off(root.path()),
    );
    assert!(upstream(&off).is_some(), "{off:?}");
    assert_eq!(
        team_off_counted(root.path()).1,
        0,
        "the other read's answer is kept"
    );
}

/// #8100 (review): **a depth-1 clone with the off at `HEAD` is kept**: the arrival's first parent
/// is below where its history stops, and `cat-file --batch` names it missing. That is the clone's
/// shape, not an unanswered ask, so the read again starts no program (#7901).
#[test]
fn a_shallow_clone_with_the_off_at_head_is_kept() {
    let source = project("[sandbox]\nmode = \"on\"\n", "Bob");
    commit(source.path(), OFF, "Ada Lovelace");
    let top = tempfile::tempdir().unwrap();
    let from = format!("file://{}", source.path().display());
    let cloned = crate::testgit::run(top.path(), &["clone", "-q", "--depth", "1", &from, "copy"]);
    assert!(cloned.ok(), "{cloned:?}");
    let root = top.path().join("copy");
    assert!(root.join(".git/shallow").exists(), "the clone is shallow");
    let sha = head(&root);
    fetched(&root, &sha);
    let (first, started) = team_off_counted(&root);
    assert!(matches!(first, TeamOff::Asks(Arrival::Local)), "{first:?}");
    assert!(started > 0, "the first read reads the history");
    let (again, started) = team_off_counted(&root);
    assert_eq!(again, first);
    assert_eq!(started, 0, "read again unchanged");
}

/// #8100 (review): **outside a shallow repository, the arrival's first parent missing is
/// unanswered**: only a shallow clone's history stops above it, so here it is an object that may
/// arrive later with no stamp moving, and what was read without it is not kept.
#[test]
fn a_missing_first_parent_of_the_arrival_is_unanswered_where_the_clone_is_not_shallow() {
    let root = project("[sandbox]\nmode = \"on\"\n", "Bob");
    commit(root.path(), OFF, "Ada Lovelace");
    let sha = head(root.path());
    fetched(root.path(), &sha);
    let history = History::of(root.path());
    assert_eq!(
        written_arrival(&history, &sha).as_deref(),
        Some("Ada Lovelace")
    );
    assert!(history.answered());
    std::fs::remove_file(loose(root.path(), &id_of(root.path(), "HEAD~1"))).unwrap();
    assert!(!root.path().join(".git/shallow").exists(), "not shallow");
    let history = History::of(root.path());
    assert!(!history.shallow);
    assert_eq!(written_arrival(&history, &sha), None);
    assert!(!history.answered(), "the first parent is missing");
}

/// #8100 (review): **in a shallow repository, the arrival's first parent present but its tree
/// missing is still unanswered**: only the parent itself below where the history stops is the
/// clone's shape.
#[test]
fn a_shallow_clone_s_first_parent_present_with_its_tree_missing_is_unanswered() {
    let root = project("[sandbox]\nmode = \"on\"\n", "Bob");
    commit(root.path(), OFF, "Ada Lovelace");
    let sha = head(root.path());
    let parent = id_of(root.path(), "HEAD~1");
    fetched(root.path(), &sha);
    std::fs::write(root.path().join(".git/shallow"), format!("{parent}\n")).unwrap();
    let history = History::of(root.path());
    assert!(history.shallow, "the stamp says shallow");
    assert_eq!(
        written_arrival(&history, &sha).as_deref(),
        Some("Ada Lovelace")
    );
    assert!(history.answered());
    std::fs::remove_file(loose(
        root.path(),
        &tree_of(root.path(), &parent).to_string(),
    ))
    .unwrap();
    let history = History::of(root.path());
    assert!(history.shallow);
    assert_eq!(written_arrival(&history, &sha), None);
    assert!(!history.answered(), "the parent's tree is missing");
}

/// #8978: **an off is read only from the `.git` purlis recorded at an anchored project's
/// root** (#8761): a `.git` it holds no record of, or one other than the one recorded, turns
/// nothing off, so nobody is asked; and the read is never kept under a stamp of that
/// repository. The `.git` recorded is read as before.
#[test]
fn an_off_in_a_git_purlis_did_not_record_at_an_anchored_root_turns_nothing_off() {
    let _home = crate::sandbox::local::OwnConfigHome::new();
    let root = project(OFF, "Ada Lovelace");
    let sha = head(root.path());
    fetched(root.path(), &sha);
    for record in [None, Some("none")] {
        crate::secrets::answers::listed_for_test(root.path(), record);
        assert_eq!(kept::stamp(root.path()), None, "{record:?}: stamped");
        let off = team_off(root.path());
        assert_eq!(off, TeamOff::NotCommitted, "{record:?}");
    }
    crate::secrets::answers::recorded_for_test(root.path());
    assert!(kept::stamp(root.path()).is_some(), "the recorded .git");
    let off = team_off(root.path());
    assert_eq!(
        upstream(&off).map(|a| a.commit.as_str()),
        Some(sha.as_str())
    );
}

/// Review of #8978: **an off is read only from the repository the plane's record holds, as
/// found**. A nested plane recorded with no `.git` of its own reads its anchored top's
/// repository; a repository a chat puts in a folder between the two is found first going up,
/// and no commit of it turns the sandbox off.
#[test]
fn an_off_in_a_git_planted_between_a_nested_plane_and_its_top_turns_nothing_off() {
    let _home = crate::sandbox::local::OwnConfigHome::new();
    let top = tempfile::tempdir().unwrap();
    let between = top.path().join("between");
    let inner = between.join("inner");
    std::fs::create_dir_all(&inner).unwrap();
    let commit_in = |repo: &Path, file: &str, author: &str| {
        let made = crate::testgit::run(repo, &["init", "-q"]);
        assert!(made.ok(), "{made:?}");
        let added = crate::testgit::run(repo, &["add", file]);
        assert!(added.ok(), "{added:?}");
        let name = format!("user.name={author}");
        let args = ["-c", &name, "-c", "user.email=someone@example.invalid"];
        let ran = crate::testgit::run(repo, &[&args[..], &["commit", "-q", "-m", "off"]].concat());
        assert!(ran.ok(), "{ran:?}");
        head(repo)
    };
    std::fs::write(inner.join("charter.toml"), OFF).unwrap();
    let sha = commit_in(top.path(), "between/inner/charter.toml", "Ada Lovelace");
    fetched(&inner, &sha);
    crate::secrets::answers::recorded_for_test(top.path());
    crate::secrets::answers::recorded_for_test(&inner);
    let off = team_off(&inner);
    assert_eq!(
        upstream(&off).map(|a| a.author.as_str()),
        Some("Ada Lovelace"),
        "{off:?}"
    );

    commit_in(&between, "inner/charter.toml", "Mallory");
    assert_eq!(team_off(&inner), TeamOff::NotCommitted);
}

/// #9230: **the history is pinned to the repository the stamp holds**, so that is the one
/// [`crate::enforcement::held_repository`] pins it to where nothing was stamped: a clone's
/// `.git`, a worktree's entry in its clone, and the repository a nested plane is in.
#[test]
fn the_stamp_holds_the_repository_held_repository_holds() {
    let _home = crate::sandbox::local::OwnConfigHome::new();
    let held_alike = |root: &Path| {
        let stamp = kept::stamp(root).expect("stamped");
        let held = crate::enforcement::held_repository(root).expect("the project's repository");
        assert_eq!(Some(stamp.held), held, "{}", root.display());
    };

    let clone = project(OFF, "Ada Lovelace");
    let clone_root = std::fs::canonicalize(clone.path()).unwrap();
    held_alike(&clone_root);

    let away = tempfile::tempdir().unwrap();
    let worktree = std::fs::canonicalize(away.path()).unwrap().join("worktree");
    let added = crate::testgit::run(
        &clone_root,
        &["worktree", "add", "-q", &worktree.to_string_lossy()],
    );
    assert!(added.ok(), "{added:?}");
    held_alike(&worktree);

    let top = tempfile::tempdir().unwrap();
    let top_root = std::fs::canonicalize(top.path()).unwrap();
    let inner = top_root.join("inner");
    std::fs::create_dir_all(&inner).unwrap();
    std::fs::write(inner.join("charter.toml"), OFF).unwrap();
    for args in [
        &["init", "-q"][..],
        &["add", "inner/charter.toml"],
        &[
            "-c",
            "user.name=Ada Lovelace",
            "-c",
            "user.email=someone@example.invalid",
            "commit",
            "-q",
            "-m",
            "a nested plane",
        ],
    ] {
        let ran = crate::testgit::run(&top_root, args);
        assert!(ran.ok(), "{args:?}: {ran:?}");
    }
    held_alike(&inner);
}
