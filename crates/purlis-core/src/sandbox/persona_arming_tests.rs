// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What a persona's chat is armed with here** (#10137, spec #10133): the one core function
//! the local start, the runner start and the arrival Notice and Settings all ask
//! ([`super::persona::arming`]). Each case gives the committed lines, a policy and what this
//! machine keeps, and asserts the hosts and tool lines a chat as the persona is armed with.

use super::hosts::{Host, Locks};
use super::persona::{HostsHeld, Standing, arming, digest, digest_of};
use super::{Plane, Policy};

/// A persona with one host and two named tools for one program (#6966).
const SENTRY: &str = "[sandbox]\nmode = \"on\"\negress = []\n\n[sandbox.personas.devops]\n\
                      hosts = [\"10.0.0.5:6443\"]\n\
                      tools = { sentry-read = { program = \"sentry-cli\", vault = \"devops\", \
                      as = \"SENTRY_TOKEN env\", key = \"read\" }, sentry-write = { program = \
                      \"sentry-cli\", vault = \"devops\", as = \"SENTRY_TOKEN env\", key = \
                      \"write\" } }\n";

fn policy(text: &str) -> Policy {
    Plane::of(Some(text)).said().policy.expect("on")
}

fn forbidding_tools() -> Locks {
    Locks::parse(
        r#"{"sandbox": {"persona-tools": false}}"#,
        std::path::Path::new("/etc/purlis/policy.json"),
    )
}

/// What a chat as `persona` at `root` is armed with, judged as a start judges it: its hosts and
/// its tools' names.
fn armed(root: &std::path::Path, text: &str, persona: &str, locks: &Locks) -> Armed {
    match arming(root, &policy(text).personas, persona, locks, true) {
        Some(shown) => Armed {
            hosts: shown
                .armed_hosts()
                .iter()
                .map(ToString::to_string)
                .collect(),
            tools: shown.armed_tools().into_iter().map(|t| t.name).collect(),
        },
        None => Armed::default(),
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Armed {
    hosts: Vec<String>,
    tools: Vec<String>,
}

fn arms(hosts: &[&str], tools: &[&str]) -> Armed {
    Armed {
        hosts: hosts.iter().map(|h| (*h).to_owned()).collect(),
        tools: tools.iter().map(|t| (*t).to_owned()).collect(),
    }
}

/// The person here pressed the whole Allow of `persona` as `text` lists it, `default` or not.
fn allow_whole(root: &std::path::Path, text: &str, persona: &str, default: bool) {
    let grants = &policy(text).personas[persona];
    super::local::allow_persona_hosts(
        root,
        persona,
        &digest_of(&grants.hosts, &grants.tools, default),
    )
    .expect("kept");
}

#[test]
fn with_no_allow_kept_a_persona_s_chat_is_armed_with_nothing() {
    let root = tempfile::tempdir().expect("a project");
    assert_eq!(
        armed(root.path(), SENTRY, "devops", &Locks::none()),
        Armed::default()
    );
    let shown = arming(
        root.path(),
        &policy(SENTRY).personas,
        "devops",
        &Locks::none(),
        true,
    )
    .expect("declared");
    assert_eq!(shown.standing, Standing::NotAllowed);
    assert_eq!(
        shown.tools.len(),
        2,
        "both lines are shown, to be asked about"
    );
}

#[test]
fn a_whole_allow_that_matches_arms_every_host_and_line() {
    let root = tempfile::tempdir().expect("a project");
    allow_whole(root.path(), SENTRY, "devops", false);
    assert_eq!(
        armed(root.path(), SENTRY, "devops", &Locks::none()),
        arms(&["10.0.0.5:6443"], &["sentry-read", "sentry-write"])
    );
}

#[test]
fn a_whole_allow_of_another_list_arms_nothing_and_waits() {
    let root = tempfile::tempdir().expect("a project");
    let other = SENTRY.replace("key = \"write\"", "key = \"admin\"");
    allow_whole(root.path(), &other, "devops", false);
    assert_eq!(
        armed(root.path(), SENTRY, "devops", &Locks::none()),
        Armed::default()
    );
    let shown = arming(
        root.path(),
        &policy(SENTRY).personas,
        "devops",
        &Locks::none(),
        true,
    )
    .expect("declared");
    assert_eq!(shown.standing, Standing::Waiting);
}

#[test]
fn an_allow_made_before_the_persona_became_the_default_arms_nothing() {
    let root = tempfile::tempdir().expect("a project");
    allow_whole(root.path(), SENTRY, "devops", false);
    std::fs::write(
        crate::names::manifest(root.path()),
        "[persona]\ndefault = \"devops\"\n",
    )
    .expect("the project file");
    assert_eq!(
        armed(root.path(), SENTRY, "devops", &Locks::none()),
        Armed::default()
    );
    allow_whole(root.path(), SENTRY, "devops", true);
    assert_eq!(
        armed(root.path(), SENTRY, "devops", &Locks::none()),
        arms(&["10.0.0.5:6443"], &["sentry-read", "sentry-write"])
    );
}

#[test]
fn a_policy_lock_on_persona_tools_arms_no_line_and_keeps_the_hosts() {
    let root = tempfile::tempdir().expect("a project");
    // The Allow of what a chat under the lock would get: the hosts alone.
    let hosts = [Host::parse("10.0.0.5:6443").unwrap()];
    super::local::allow_persona_hosts(root.path(), "devops", &digest_of(&hosts, &[], false))
        .expect("kept");
    assert_eq!(
        armed(root.path(), SENTRY, "devops", &forbidding_tools()),
        arms(&["10.0.0.5:6443"], &[])
    );
}

#[test]
fn a_chat_on_a_persona_the_project_declares_nothing_for_is_armed_with_nothing() {
    let root = tempfile::tempdir().expect("a project");
    allow_whole(root.path(), SENTRY, "devops", false);
    assert!(
        arming(
            root.path(),
            &policy(SENTRY).personas,
            "qa",
            &Locks::none(),
            true
        )
        .is_none()
    );
    assert_eq!(
        armed(root.path(), SENTRY, "qa", &Locks::none()),
        Armed::default()
    );
}

// ---- a kept state per tool line (#10138) ----------------------------------------------------

use super::persona::{LineState, Press, keep_line, line_waits};

/// The person presses the one Allow of all that waits in `seen`.
fn allow_all(root: &std::path::Path, seen: &super::persona::Shown) -> std::io::Result<()> {
    super::persona::allow_all(root, seen, &seen.waits())
}

/// What a chat as devops at `root` is armed with under no lock, as a start judges it.
fn here(root: &std::path::Path, text: &str) -> Armed {
    armed(root, text, "devops", &Locks::none())
}

/// devops as the window shows it now at `root`, judged.
fn shown(root: &std::path::Path, text: &str) -> super::persona::Shown {
    arming(root, &policy(text).personas, "devops", &Locks::none(), true).expect("declared")
}

/// The person presses `press` on `tool`'s line as the window shows it now.
fn press(root: &std::path::Path, text: &str, tool: &str, press: Press) {
    let now = shown(root, text);
    let digest = now
        .lines
        .iter()
        .find(|line| line.tool.name == tool)
        .map(|line| line.digest.clone())
        .unwrap_or_default();
    keep_line(root, &now, tool, &digest, press).expect("kept");
}

fn state_of(root: &std::path::Path, text: &str, tool: &str) -> LineState {
    shown(root, text)
        .lines
        .into_iter()
        .find(|line| line.tool.name == tool)
        .map(|line| line.state)
        .expect("a line")
}

#[test]
fn read_allowed_with_write_waiting_arms_only_read() {
    let root = tempfile::tempdir().expect("a project");
    press(root.path(), SENTRY, "sentry-read", Press::Allow);
    assert_eq!(here(root.path(), SENTRY), arms(&[], &["sentry-read"]));
    assert_eq!(
        state_of(root.path(), SENTRY, "sentry-write"),
        LineState::Waiting
    );
    assert!(
        !shown(root.path(), SENTRY).allowed(),
        "the write line and the hosts still wait, so the Notice stays"
    );
}

#[test]
fn a_refused_line_is_not_armed_and_asks_nothing_more() {
    let root = tempfile::tempdir().expect("a project");
    allow_all(root.path(), &shown(root.path(), SENTRY)).expect("kept");
    press(root.path(), SENTRY, "sentry-write", Press::Refuse);
    assert_eq!(
        here(root.path(), SENTRY),
        arms(&["10.0.0.5:6443"], &["sentry-read"])
    );
    let now = shown(root.path(), SENTRY);
    assert!(now.allowed(), "nothing waits: the Notice goes");
    assert!(!now.wholly_allowed(), "but not every line is allowed");
}

#[test]
fn revoking_one_line_makes_it_wait_and_leaves_the_rest_armed() {
    let root = tempfile::tempdir().expect("a project");
    allow_all(root.path(), &shown(root.path(), SENTRY)).expect("kept");
    press(root.path(), SENTRY, "sentry-write", Press::Revoke);
    assert_eq!(
        here(root.path(), SENTRY),
        arms(&["10.0.0.5:6443"], &["sentry-read"])
    );
    assert_eq!(
        state_of(root.path(), SENTRY, "sentry-write"),
        LineState::Waiting
    );
}

#[test]
fn editing_one_line_voids_that_line_alone() {
    let root = tempfile::tempdir().expect("a project");
    allow_all(root.path(), &shown(root.path(), SENTRY)).expect("kept");
    let edited = SENTRY.replace("key = \"write\"", "key = \"admin\"");
    assert_eq!(
        here(root.path(), &edited),
        arms(&["10.0.0.5:6443"], &["sentry-read"])
    );
    assert_eq!(
        state_of(root.path(), &edited, "sentry-write"),
        LineState::Waiting
    );
    // Back as it was allowed: the state went with the change, so it still waits.
    assert_eq!(
        here(root.path(), SENTRY),
        arms(&["10.0.0.5:6443"], &["sentry-read"])
    );
}

#[test]
fn a_line_added_comes_in_waiting() {
    let root = tempfile::tempdir().expect("a project");
    allow_all(root.path(), &shown(root.path(), SENTRY)).expect("kept");
    let added = SENTRY.replace(
        "tools = { ",
        "tools = { sentry-admin = { program = \"sentry-cli\", vault = \"devops\", as = \
         \"SENTRY_TOKEN env\", key = \"admin\" }, ",
    );
    assert_eq!(
        here(root.path(), &added),
        arms(&["10.0.0.5:6443"], &["sentry-read", "sentry-write"])
    );
    assert_eq!(
        state_of(root.path(), &added, "sentry-admin"),
        LineState::Waiting
    );
}

#[test]
fn a_line_removed_drops_its_state_so_putting_it_back_asks_again() {
    let root = tempfile::tempdir().expect("a project");
    allow_all(root.path(), &shown(root.path(), SENTRY)).expect("kept");
    let removed = SENTRY.replace(
        ", sentry-write = { program = \"sentry-cli\", vault = \"devops\", as = \"SENTRY_TOKEN \
         env\", key = \"write\" }",
        "",
    );
    assert_ne!(removed, SENTRY, "the write line is taken out");
    assert_eq!(
        here(root.path(), &removed),
        arms(&["10.0.0.5:6443"], &["sentry-read"])
    );
    assert_eq!(
        here(root.path(), SENTRY),
        arms(&["10.0.0.5:6443"], &["sentry-read"])
    );
    assert_eq!(
        state_of(root.path(), SENTRY, "sentry-write"),
        LineState::Waiting
    );
}

/// A Refuse is of the line as it was, so it stands whenever that very line is listed.
#[test]
fn a_refusal_is_kept_while_its_line_is_not_listed_as_it_was() {
    let root = tempfile::tempdir().expect("a project");
    let desktop = tempfile::tempdir().expect("a desktop");
    allow_all(desktop.path(), &shown(desktop.path(), SENTRY)).expect("kept");
    let said = said_by(desktop.path(), SENTRY);
    press(root.path(), SENTRY, "sentry-write", Press::Refuse);
    let is_refused = |when: &str| {
        assert_eq!(
            state_of(root.path(), SENTRY, "sentry-write"),
            LineState::Refused,
            "{when}"
        );
        assert_eq!(
            on_the_runner(root.path(), SENTRY, &said),
            ["sentry-read"],
            "{when}"
        );
    };
    is_refused("as pressed");

    let removed = SENTRY.replace(
        ", sentry-write = { program = \"sentry-cli\", vault = \"devops\", as = \"SENTRY_TOKEN \
         env\", key = \"write\" }",
        "",
    );
    assert_eq!(shown(root.path(), &removed).lines.len(), 1);
    is_refused("taken out, and put back");

    let edited = SENTRY.replace("key = \"write\"", "key = \"admin\"");
    assert_eq!(
        state_of(root.path(), &edited, "sentry-write"),
        LineState::Waiting,
        "another line, not answered"
    );
    press(root.path(), &edited, "sentry-write", Press::Allow);
    is_refused("changed, the changed one allowed, and changed back");

    let manifest = crate::names::manifest(root.path());
    std::fs::write(&manifest, "[persona]\ndefault = \"devops\"\n").expect("the project file");
    assert!(shown(root.path(), SENTRY).default);
    std::fs::write(&manifest, "").expect("the project file");
    is_refused("the default persona, and not any more");
}

#[test]
fn a_desktop_s_word_is_taken_only_where_the_answers_kept_here_read() {
    let root = tempfile::tempdir().expect("a project");
    let desktop = tempfile::tempdir().expect("a desktop");
    allow_all(desktop.path(), &shown(desktop.path(), SENTRY)).expect("kept");
    let said = said_by(desktop.path(), SENTRY);
    assert_eq!(
        on_the_runner(root.path(), SENTRY, &said),
        ["sentry-read", "sentry-write"],
        "no answers kept yet"
    );
    press(root.path(), SENTRY, "sentry-write", Press::Refuse);
    std::fs::write(
        super::local::path(root.path()),
        "{ \"persona_hosts_mine\": [",
    )
    .expect("cut");
    assert_eq!(
        on_the_runner(root.path(), SENTRY, &said),
        Vec::<String>::new()
    );
}

/// The files set aside beside this machine's file for the project at `root`, each as its bytes.
fn set_aside(root: &std::path::Path) -> Vec<Vec<u8>> {
    let file = super::local::path(root);
    let name = file.file_name().expect("a name").to_string_lossy();
    let beside = format!("{name}.unread-");
    std::fs::read_dir(file.parent().expect("a folder"))
        .expect("read")
        .map(|one| one.expect("an entry"))
        .filter(|one| one.file_name().to_string_lossy().starts_with(&beside))
        .map(|one| std::fs::read(one.path()).expect("kept"))
        .collect()
}

/// #10239: the write after the kept answers stop reading sets their file aside as it was. Every
/// line, the refused one too, waits until it is answered here again, and no desktop's word arms
/// one meanwhile.
#[test]
fn answers_that_cannot_be_read_are_set_aside_and_every_line_waits_to_be_answered_again() {
    let not_text: &[u8] = b"{ \"persona_hosts_mine\": [\xff";
    let off_its_shape: &[u8] = b"{ \"persona_hosts_mine\": 5 }";
    for damaged in [
        b"{ \"persona_hosts_mine\": [".as_slice(),
        b"",
        not_text,
        off_its_shape,
    ] {
        let root = tempfile::tempdir().expect("a project");
        let desktop = tempfile::tempdir().expect("a desktop");
        allow_all(desktop.path(), &shown(desktop.path(), SENTRY)).expect("kept");
        let said = said_by(desktop.path(), SENTRY);
        let none = Vec::<String>::new();
        press(root.path(), SENTRY, "sentry-read", Press::Allow);
        press(root.path(), SENTRY, "sentry-write", Press::Refuse);
        std::fs::write(super::local::path(root.path()), damaged).expect("damaged");

        // A chat start's own write, which answers nothing.
        super::local::count(root.path(), super::local::Started::Sandboxed).expect("counted");
        assert_eq!(set_aside(root.path()), [damaged.to_vec()], "kept as it was");
        for tool in ["sentry-read", "sentry-write"] {
            assert_eq!(state_of(root.path(), SENTRY, tool), LineState::Waiting);
        }
        assert_eq!(here(root.path(), SENTRY), Armed::default());
        assert_eq!(on_the_runner(root.path(), SENTRY, &said), none);

        // One line answered again is as answered, and the other still waits.
        press(root.path(), SENTRY, "sentry-read", Press::Allow);
        assert_eq!(here(root.path(), SENTRY), arms(&[], &["sentry-read"]));
        assert_eq!(
            on_the_runner(root.path(), SENTRY, &said),
            ["sentry-read"],
            "the line refused before is not armed by a desktop's word"
        );
        assert_eq!(set_aside(root.path()).len(), 1, "set aside once");
    }
}

/// #10239: a second damaged file is set aside beside the first, never over it.
#[test]
fn a_file_set_aside_is_never_written_over() {
    let root = tempfile::tempdir().expect("a project");
    press(root.path(), SENTRY, "sentry-write", Press::Refuse);
    for damaged in ["first", "second", "third"] {
        std::fs::write(super::local::path(root.path()), damaged).expect("damaged");
        press(root.path(), SENTRY, "sentry-write", Press::Refuse);
    }
    let mut kept = set_aside(root.path());
    kept.sort();
    assert_eq!(
        kept,
        [b"first".to_vec(), b"second".to_vec(), b"third".to_vec()]
    );
}

/// A runner where the person refused sentry-write and whose file is damaged since, with the word of
/// a desktop that allowed every line.
fn refused_then_damaged() -> (tempfile::TempDir, super::persona::DesktopAllowed) {
    let desktop = tempfile::tempdir().expect("a desktop");
    allow_all(desktop.path(), &shown(desktop.path(), SENTRY)).expect("kept");
    let said = said_by(desktop.path(), SENTRY);
    let root = tempfile::tempdir().expect("a project");
    press(root.path(), SENTRY, "sentry-write", Press::Refuse);
    std::fs::write(super::local::path(root.path()), "damaged").expect("damaged");
    (root, said)
}

/// #10239: where a file can have no second name, the new file is whole before it takes the damaged
/// one's place, in one step: at no moment is there no file.
#[test]
fn a_file_is_set_aside_without_ever_being_missing_where_it_can_have_no_second_name() {
    let (root, said) = refused_then_damaged();
    let file = super::local::path(root.path());
    let seen = std::rc::Rc::new(std::cell::Cell::new(0));
    let (at, count) = (file.clone(), std::rc::Rc::clone(&seen));
    let _hook = crate::rewrite::hook::set(move |_, _| {
        assert_eq!(std::fs::read(&at).expect("still there"), b"damaged");
        count.set(count.get() + 1);
        Ok(())
    });
    super::local::lacking(super::local::Lacks::Links, || {
        super::local::count(root.path(), super::local::Started::Sandboxed).expect("counted");
    });
    assert_eq!(seen.get(), 1, "the new file was written once");
    assert_eq!(set_aside(root.path()), [b"damaged".to_vec()]);
    let none = Vec::<String>::new();
    assert_eq!(on_the_runner(root.path(), SENTRY, &said), none);
}

/// #10239: where two names cannot be swapped either, there is no file for a moment. A start then
/// takes no desktop's word.
#[test]
fn no_desktop_s_word_is_taken_while_the_file_is_being_moved_aside() {
    let (root, said) = refused_then_damaged();
    let file = super::local::path(root.path());
    let seen = std::rc::Rc::new(std::cell::Cell::new(0));
    let (at, count, project) = (
        file.clone(),
        std::rc::Rc::clone(&seen),
        root.path().to_path_buf(),
    );
    let word = said.clone();
    let _hook = crate::rewrite::hook::set(move |target, _| {
        if target == at {
            assert!(!at.exists(), "moved aside already");
            assert_eq!(on_the_runner(&project, SENTRY, &word), Vec::<String>::new());
            count.set(count.get() + 1);
        }
        Ok(())
    });
    super::local::lacking(super::local::Lacks::LinksAndSwaps, || {
        super::local::count(root.path(), super::local::Started::Sandboxed).expect("counted");
    });
    assert_eq!(seen.get(), 1, "the moment was seen");
    assert_eq!(set_aside(root.path()), [b"damaged".to_vec()]);
    let none = Vec::<String>::new();
    assert_eq!(on_the_runner(root.path(), SENTRY, &said), none);
}

/// #10239: purlis killed after it moved the file aside and before it wrote the new one leaves no
/// file and no mark. The one set aside still says answers were lost, and the next write marks it.
#[test]
fn a_missing_file_beside_one_set_aside_is_not_read_as_no_answers() {
    let (root, said) = refused_then_damaged();
    let file = super::local::path(root.path());
    let name = file.file_name().expect("a name").to_string_lossy();
    let aside = file.with_file_name(format!("{name}.unread-1766400000"));
    std::fs::rename(&file, &aside).expect("moved, and killed");
    let none = Vec::<String>::new();
    assert_eq!(on_the_runner(root.path(), SENTRY, &said), none);
    super::local::count(root.path(), super::local::Started::Sandboxed).expect("counted");
    std::fs::remove_file(&aside).expect("removed");
    assert_eq!(
        on_the_runner(root.path(), SENTRY, &said),
        none,
        "the new file says so itself"
    );
    // The person's way out: neither the file nor one set aside is left.
    std::fs::remove_file(&file).expect("removed");
    assert_eq!(
        on_the_runner(root.path(), SENTRY, &said),
        ["sentry-read", "sentry-write"]
    );
}

/// #10239: a new file that cannot be written leaves the damaged one as it was, and nothing aside,
/// whichever way the file system lets it be set aside.
#[test]
fn a_write_that_fails_leaves_the_unreadable_file_where_it_was() {
    use super::local::Lacks;
    for lacks in [Lacks::Nothing, Lacks::Links, Lacks::LinksAndSwaps] {
        let (root, _) = refused_then_damaged();
        let file = super::local::path(root.path());
        let at = file.clone();
        let _hook = crate::rewrite::hook::set(move |target, _| {
            // Where the names cannot be swapped, the write that fails is the one after the move.
            if lacks == Lacks::LinksAndSwaps && target != at {
                return Ok(());
            }
            Err(std::io::Error::other("the disk is full"))
        });
        super::local::lacking(lacks, || {
            super::local::count(root.path(), super::local::Started::Sandboxed)
                .expect_err("not written");
        });
        assert_eq!(
            std::fs::read(&file).expect("there"),
            b"damaged",
            "{lacks:?}"
        );
        assert_eq!(set_aside(root.path()), Vec::<Vec<u8>>::new(), "{lacks:?}");
    }
}

/// #10239: a file this user may not read is set aside like a damaged one.
#[cfg(unix)]
#[test]
fn a_file_this_user_may_not_read_is_set_aside_and_every_line_waits() {
    use std::os::unix::fs::PermissionsExt;
    if rustix::process::geteuid().is_root() {
        return; // Root reads it whatever its mode.
    }
    let (root, said) = refused_then_damaged();
    let file = super::local::path(root.path());
    let closed = std::fs::Permissions::from_mode(0o000);
    std::fs::set_permissions(&file, closed).expect("closed");
    let none = Vec::<String>::new();
    assert_eq!(on_the_runner(root.path(), SENTRY, &said), none);
    super::local::count(root.path(), super::local::Started::Sandboxed).expect("counted");
    assert!(std::fs::read(&file).is_ok(), "the new file can be read");
    assert_eq!(on_the_runner(root.path(), SENTRY, &said), none);
    for one in std::fs::read_dir(file.parent().expect("a folder")).expect("read") {
        let one = one.expect("an entry").path();
        if one.to_string_lossy().contains(".unread-") {
            let open = std::fs::Permissions::from_mode(0o600);
            std::fs::set_permissions(&one, open).expect("opened");
        }
    }
    assert_eq!(set_aside(root.path()), [b"damaged".to_vec()]);
}

/// #10239: only the newest few files set aside are kept, the oldest dropped first.
#[test]
fn only_the_newest_few_files_set_aside_are_kept() {
    let root = tempfile::tempdir().expect("a project");
    press(root.path(), SENTRY, "sentry-write", Press::Refuse);
    for nth in 1..=8 {
        std::fs::write(super::local::path(root.path()), format!("damage {nth}")).expect("damaged");
        press(root.path(), SENTRY, "sentry-write", Press::Refuse);
    }
    let mut kept = set_aside(root.path());
    kept.sort();
    let newest: Vec<Vec<u8>> = (4..=8).map(|nth| format!("damage {nth}").into()).collect();
    assert_eq!(kept, newest);
}

/// #10239: the person is asked to answer again until everything that waited was answered once. A
/// line listed later is new, not lost, so they are not told so again; but no desktop's word arms it,
/// since a refusal of it may be what was lost. Damaged again, they are.
#[test]
fn answers_are_asked_for_again_until_each_is_given_once_and_the_word_is_not_taken_after() {
    let with = |more: &str| SENTRY.replace(" } }\n", &format!(" }}{more} }}\n"));
    let longer = with(
        ", sentry-admin = { program = \"sentry-cli\", vault = \"devops\", as = \"SENTRY_TOKEN \
         env\", key = \"admin\" }",
    );
    assert_eq!(policy(&longer).personas["devops"].tools.len(), 3);
    let (root, _) = refused_then_damaged();
    let project = root.path();
    let to_give = || super::local::answers_to_give_again(project);
    std::fs::write(crate::names::manifest(project), SENTRY).expect("the project file");
    assert!(to_give(), "as it was found");
    press(project, SENTRY, "sentry-read", Press::Allow);
    press(project, SENTRY, "sentry-write", Press::Refuse);
    assert!(to_give(), "its hosts still wait");
    let now = shown(project, SENTRY);
    let hosts = digest(&now.hosts, now.default);
    super::persona::keep_hosts(project, &now, &hosts, true).expect("kept");
    assert!(!to_give(), "each was answered");

    std::fs::write(crate::names::manifest(project), &longer).expect("the project file");
    assert_eq!(
        state_of(project, &longer, "sentry-admin"),
        LineState::Waiting
    );
    assert!(!to_give(), "a new line is not a lost answer");
    let desktop = tempfile::tempdir().expect("a desktop");
    allow_all(desktop.path(), &shown(desktop.path(), &longer)).expect("kept");
    assert_eq!(
        on_the_runner(project, &longer, &said_by(desktop.path(), &longer)),
        ["sentry-read"],
        "neither the refused line nor the new one"
    );

    std::fs::write(super::local::path(project), "damaged again").expect("damaged");
    super::local::count(project, super::local::Started::Sandboxed).expect("counted");
    assert!(to_give(), "lost again");
}

#[test]
fn the_persona_becoming_the_default_has_every_line_wait_again() {
    let root = tempfile::tempdir().expect("a project");
    allow_all(root.path(), &shown(root.path(), SENTRY)).expect("kept");
    std::fs::write(
        crate::names::manifest(root.path()),
        "[persona]\ndefault = \"devops\"\n",
    )
    .expect("the project file");
    assert_eq!(here(root.path(), SENTRY), Armed::default());
    for tool in ["sentry-read", "sentry-write"] {
        assert_eq!(state_of(root.path(), SENTRY, tool), LineState::Waiting);
    }
}

#[test]
fn a_press_on_one_line_drops_what_a_newer_build_wrote_on_that_line_alone() {
    let root = tempfile::tempdir().expect("a project");
    allow_all(root.path(), &shown(root.path(), SENTRY)).expect("kept");
    let file = super::local::path(root.path());
    let stored = || -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string(&file).expect("the file")).expect("JSON")
    };
    let mut newer = stored();
    let allow = &mut newer["persona_hosts_mine"][0];
    allow["until"] = 9.into();
    for line in allow["lines"].as_array_mut().expect("the lines") {
        line["until"] = 9.into();
    }
    std::fs::write(&file, newer.to_string()).expect("the file");

    press(root.path(), SENTRY, "sentry-write", Press::Refuse);

    let now = stored();
    let allow = &now["persona_hosts_mine"][0];
    assert_eq!(allow["until"], 9, "its hosts were not pressed: {now}");
    for line in allow["lines"].as_array().expect("the lines") {
        let kept = line["tool"] == "sentry-read";
        assert_eq!(line.get("until").is_some(), kept, "{line}");
    }
}

#[test]
fn a_policy_lock_still_wins_over_an_allowed_line_and_shows_it_locked() {
    let root = tempfile::tempdir().expect("a project");
    allow_all(root.path(), &shown(root.path(), SENTRY)).expect("kept");
    let locked = arming(
        root.path(),
        &policy(SENTRY).personas,
        "devops",
        &forbidding_tools(),
        true,
    )
    .expect("declared");
    assert!(locked.armed_tools().is_empty());
    assert!(
        locked
            .lines
            .iter()
            .all(|line| line.state == LineState::Locked)
    );
    let now = shown(root.path(), SENTRY);
    let refused = keep_line(
        root.path(),
        &locked,
        "sentry-read",
        &now.lines[0].digest,
        Press::Allow,
    );
    assert!(refused.is_err(), "no Allow of a locked line");
    // The policy, not the line, changed: lifted, the lines are armed again.
    assert_eq!(
        here(root.path(), SENTRY),
        arms(&["10.0.0.5:6443"], &["sentry-read", "sentry-write"])
    );
}

#[test]
fn a_press_on_a_line_that_changed_after_it_was_shown_keeps_nothing() {
    let root = tempfile::tempdir().expect("a project");
    let before = shown(root.path(), SENTRY);
    let edited = SENTRY.replace("key = \"read\"", "key = \"admin\"");
    let now = shown(root.path(), &edited);
    let refused = keep_line(
        root.path(),
        &now,
        "sentry-read",
        &before.lines[0].digest,
        Press::Allow,
    );
    assert!(
        refused
            .expect_err("changed")
            .contains("changed after it was shown")
    );
    assert_eq!(here(root.path(), &edited), Armed::default());
}

#[test]
fn an_old_whole_allow_that_matches_carries_over_as_every_line_allowed_written_by_line() {
    let root = tempfile::tempdir().expect("a project");
    allow_whole(root.path(), SENTRY, "devops", false);
    assert_eq!(
        here(root.path(), SENTRY),
        arms(&["10.0.0.5:6443"], &["sentry-read", "sentry-write"])
    );
    let kept = super::local::allowed_persona_hosts(root.path());
    let lines = kept[0]
        .lines
        .as_ref()
        .expect("written back in the shape of lines");
    assert_eq!(lines.len(), 2);
    assert!(lines.iter().all(|line| !line.refused));
    // Now in the shape of lines, a change to one line voids that line alone.
    let edited = SENTRY.replace("key = \"write\"", "key = \"admin\"");
    assert_eq!(
        here(root.path(), &edited),
        arms(&["10.0.0.5:6443"], &["sentry-read"])
    );
}

#[test]
fn an_old_whole_allow_that_does_not_match_has_every_line_wait() {
    let root = tempfile::tempdir().expect("a project");
    let other = SENTRY.replace("key = \"write\"", "key = \"admin\"");
    allow_whole(root.path(), &other, "devops", false);
    assert_eq!(here(root.path(), SENTRY), Armed::default());
    for tool in ["sentry-read", "sentry-write"] {
        assert_eq!(state_of(root.path(), SENTRY, tool), LineState::Waiting);
    }
}

#[test]
fn a_waiting_line_is_refused_in_fixed_words_that_name_the_line_and_settings() {
    let root = tempfile::tempdir().expect("a project");
    press(root.path(), SENTRY, "sentry-read", Press::Allow);
    let personas = policy(SENTRY).personas;
    let write = personas["devops"].tools[1].clone();
    assert_eq!(write.name, "sentry-write");
    let why = super::persona::why_tool_is_not_armed(
        root.path(),
        &personas,
        "devops",
        &write,
        &Locks::none(),
    );
    assert!(
        why.contains(&line_waits("devops", "sentry-write")),
        "{why:?}"
    );
    assert!(
        line_waits("devops", "sentry-write").contains("Settings › Sandbox"),
        "the way to the Allow"
    );
    press(root.path(), SENTRY, "sentry-write", Press::Refuse);
    let why = super::persona::why_tool_is_not_armed(
        root.path(),
        &personas,
        "devops",
        &write,
        &Locks::none(),
    );
    assert!(
        why.contains(&super::persona::line_refused("devops", "sentry-write")),
        "{why:?}"
    );
}

// ---- a press on a persona's hosts or lines in the window (#10139) ---------------------------

#[test]
fn the_one_allow_never_undoes_a_refused_line() {
    let root = tempfile::tempdir().expect("a project");
    press(root.path(), SENTRY, "sentry-write", Press::Refuse);
    allow_all(root.path(), &shown(root.path(), SENTRY)).expect("kept");
    assert_eq!(
        here(root.path(), SENTRY),
        arms(&["10.0.0.5:6443"], &["sentry-read"])
    );
    assert_eq!(
        state_of(root.path(), SENTRY, "sentry-write"),
        LineState::Refused
    );
}

#[test]
fn allowing_the_hosts_alone_arms_the_hosts_and_leaves_every_line_as_it_stood() {
    use super::persona::{digest, keep_hosts};
    let root = tempfile::tempdir().expect("a project");
    press(root.path(), SENTRY, "sentry-read", Press::Allow);
    let now = shown(root.path(), SENTRY);
    let hosts = digest(&now.hosts, false);
    assert!(
        keep_hosts(root.path(), &now, "another", true).is_err(),
        "hosts changed after they were shown"
    );
    keep_hosts(root.path(), &now, &hosts, true).expect("kept");
    assert_eq!(
        here(root.path(), SENTRY),
        arms(&["10.0.0.5:6443"], &["sentry-read"])
    );
    // Revoked, the hosts go and the read line stays armed.
    keep_hosts(root.path(), &shown(root.path(), SENTRY), "", false).expect("kept");
    assert_eq!(here(root.path(), SENTRY), arms(&[], &["sentry-read"]));
}

// ---- each write is one read-modify-write of the entry as it stands --------------------------

/// The digest `seen` showed for `tool`'s line.
fn line_digest_in(seen: &super::persona::Shown, tool: &str) -> String {
    seen.lines
        .iter()
        .find(|line| line.tool.name == tool)
        .map(|line| line.digest.clone())
        .expect("a line")
}

#[test]
fn a_carry_over_worked_out_before_a_refuse_never_brings_the_refused_line_back() {
    let root = tempfile::tempdir().expect("a project");
    allow_whole(root.path(), SENTRY, "devops", false);
    // A start reads the old whole Allow and works out every line allowed ...
    let personas = policy(SENTRY).personas;
    let grants = &personas["devops"];
    let whole = digest_of(&grants.hosts, &grants.tools, false);
    // ... the person refuses the write line in the window meanwhile ...
    press(root.path(), SENTRY, "sentry-write", Press::Refuse);
    // ... and the start's carry-over lands last.
    let written = super::persona::carry_over(
        root.path(),
        "devops",
        &whole,
        &grants.hosts,
        &grants.tools,
        false,
    )
    .expect("no error");
    assert!(!written, "the entry is no longer the whole Allow it read");
    assert_eq!(
        state_of(root.path(), SENTRY, "sentry-write"),
        LineState::Refused
    );
    assert_eq!(
        here(root.path(), SENTRY),
        arms(&["10.0.0.5:6443"], &["sentry-read"])
    );
}

#[test]
fn two_presses_from_one_view_never_bring_back_a_line_the_first_revoked() {
    let root = tempfile::tempdir().expect("a project");
    allow_all(root.path(), &shown(root.path(), SENTRY)).expect("kept");
    // Settings and the Notice both show devops with every line allowed.
    let seen = shown(root.path(), SENTRY);
    let write = line_digest_in(&seen, "sentry-write");
    let read = line_digest_in(&seen, "sentry-read");
    keep_line(root.path(), &seen, "sentry-write", &write, Press::Revoke).expect("kept");
    keep_line(root.path(), &seen, "sentry-read", &read, Press::Refuse).expect("kept");
    assert_eq!(
        state_of(root.path(), SENTRY, "sentry-write"),
        LineState::Waiting,
        "the second press leaves the first one's line as it stands"
    );
    assert_eq!(
        state_of(root.path(), SENTRY, "sentry-read"),
        LineState::Refused
    );
    assert_eq!(here(root.path(), SENTRY), arms(&["10.0.0.5:6443"], &[]));
}

#[test]
fn the_one_allow_from_a_view_taken_before_a_refuse_keeps_the_refuse() {
    let root = tempfile::tempdir().expect("a project");
    // The Notice shows devops with every line waiting ...
    let seen = shown(root.path(), SENTRY);
    // ... the person refuses the write line in Settings ...
    press(root.path(), SENTRY, "sentry-write", Press::Refuse);
    // ... and then presses the Notice's one Allow.
    allow_all(root.path(), &seen).expect("kept");
    assert_eq!(
        state_of(root.path(), SENTRY, "sentry-write"),
        LineState::Refused
    );
    assert_eq!(
        here(root.path(), SENTRY),
        arms(&["10.0.0.5:6443"], &["sentry-read"])
    );
}

#[test]
fn the_one_allow_is_of_the_lines_that_waited_when_it_was_shown() {
    let root = tempfile::tempdir().expect("a project");
    press(root.path(), SENTRY, "sentry-write", Press::Refuse);
    let asked = shown(root.path(), SENTRY).waits();
    assert_eq!(asked.len(), 2);
    press(root.path(), SENTRY, "sentry-write", Press::Revoke);
    super::persona::allow_all(root.path(), &shown(root.path(), SENTRY), &asked).expect("kept");
    assert_eq!(
        here(root.path(), SENTRY),
        arms(&["10.0.0.5:6443"], &["sentry-read"])
    );
    assert_eq!(
        state_of(root.path(), SENTRY, "sentry-write"),
        LineState::Waiting
    );
}

#[test]
fn the_one_allow_leaves_hosts_that_did_not_wait_when_it_was_shown_as_they_stand() {
    use super::persona::{digest, keep_hosts};
    let root = tempfile::tempdir().expect("a project");
    let first = shown(root.path(), SENTRY);
    let hosts = digest(&first.hosts, false);
    keep_hosts(root.path(), &first, &hosts, true).expect("kept");
    let asked = shown(root.path(), SENTRY).waits();
    assert_eq!(asked.len(), 2);
    keep_hosts(root.path(), &shown(root.path(), SENTRY), "", false).expect("kept");
    super::persona::allow_all(root.path(), &shown(root.path(), SENTRY), &asked).expect("kept");
    assert_eq!(
        here(root.path(), SENTRY),
        arms(&[], &["sentry-read", "sentry-write"])
    );
}

// ---- a runner arms the same lines (#10140) ---------------------------------------------------

/// What a runner at `runner` arms of devops as `text` lists it there, told `said` by the start.
fn on_the_runner(
    runner: &std::path::Path,
    text: &str,
    said: &super::persona::DesktopAllowed,
) -> Vec<String> {
    super::persona::tools_its_desktop_allowed(
        runner,
        &policy(text).personas,
        "devops",
        &Locks::none(),
        said,
    )
    .into_iter()
    .map(|tool| tool.name)
    .collect()
}

/// What a start of devops from `desktop` says its person allowed there.
fn said_by(desktop: &std::path::Path, text: &str) -> super::persona::DesktopAllowed {
    super::persona::desktop_allowed_here(desktop, &policy(text).personas, "devops", &Locks::none())
}

#[test]
fn a_runner_arms_the_lines_its_desktop_allowed_and_no_other() {
    let desktop = tempfile::tempdir().expect("a project");
    let runner = tempfile::tempdir().expect("the same project there");
    press(desktop.path(), SENTRY, "sentry-read", Press::Allow);
    press(desktop.path(), SENTRY, "sentry-write", Press::Refuse);
    let said = said_by(desktop.path(), SENTRY);
    assert_eq!(said.whole, None, "not all of it is allowed");
    assert_eq!(said.lines.as_ref().map(Vec::len), Some(1));
    // The runner and the desktop arm the same lines.
    assert_eq!(on_the_runner(runner.path(), SENTRY, &said), ["sentry-read"]);
    assert_eq!(here(desktop.path(), SENTRY).tools, ["sentry-read"]);
}

#[test]
fn a_runner_before_the_lines_arms_nothing_of_a_persona_allowed_in_part() {
    // It reads the whole digest alone, which the desktop does not send here.
    let desktop = tempfile::tempdir().expect("a project");
    let runner = tempfile::tempdir().expect("the same project there");
    press(desktop.path(), SENTRY, "sentry-read", Press::Allow);
    let said = said_by(desktop.path(), SENTRY);
    let old = super::persona::DesktopAllowed {
        whole: said.whole,
        lines: None,
    };
    assert!(old.says_nothing());
    assert_eq!(
        on_the_runner(runner.path(), SENTRY, &old),
        Vec::<String>::new()
    );
}

#[test]
fn a_desktop_that_allowed_all_of_it_says_the_whole_digest_too_and_either_arms_every_line() {
    let desktop = tempfile::tempdir().expect("a project");
    let runner = tempfile::tempdir().expect("the same project there");
    allow_all(desktop.path(), &shown(desktop.path(), SENTRY)).expect("kept");
    let said = said_by(desktop.path(), SENTRY);
    let whole = said.whole.clone().expect("all of it allowed");
    let both = ["sentry-read", "sentry-write"];
    assert_eq!(on_the_runner(runner.path(), SENTRY, &said), both);
    // A runner before 1.122 reads the whole digest alone.
    assert_eq!(
        on_the_runner(
            runner.path(),
            SENTRY,
            &super::persona::DesktopAllowed::whole(&whole)
        ),
        both
    );
}

#[test]
fn a_desktop_before_the_lines_is_held_to_the_whole_list_as_before() {
    let runner = tempfile::tempdir().expect("a project there");
    let grants = &policy(SENTRY).personas["devops"];
    let whole = digest_of(&grants.hosts, &grants.tools, false);
    let old = |digest: &str| {
        on_the_runner(
            runner.path(),
            SENTRY,
            &super::persona::DesktopAllowed::whole(digest),
        )
    };
    assert_eq!(old(&whole), ["sentry-read", "sentry-write"]);
    assert_eq!(old("another list"), Vec::<String>::new());
}

#[test]
fn a_line_declared_otherwise_on_the_runner_is_not_armed_there() {
    let desktop = tempfile::tempdir().expect("a project");
    let runner = tempfile::tempdir().expect("the project there, its write line changed");
    allow_all(desktop.path(), &shown(desktop.path(), SENTRY)).expect("kept");
    let said = said_by(desktop.path(), SENTRY);
    let there = SENTRY.replace("key = \"write\"", "key = \"admin\"");
    assert_eq!(on_the_runner(runner.path(), &there, &said), ["sentry-read"]);
}

#[test]
fn both_words_a_start_carries_are_of_the_one_read_they_were_taken_from() {
    let desktop = tempfile::tempdir().expect("a project");
    allow_all(desktop.path(), &shown(desktop.path(), SENTRY)).expect("kept");
    let read = shown(desktop.path(), SENTRY);
    press(desktop.path(), SENTRY, "sentry-write", Press::Refuse);

    let said = read.said_to_a_runner();
    assert_eq!(said.whole.as_ref(), Some(&read.digest));
    assert_eq!(said.lines.map(|lines| lines.len()), Some(2));

    let after = said_by(desktop.path(), SENTRY);
    assert_eq!(after.whole, None);
    assert_eq!(after.lines.map(|lines| lines.len()), Some(1));
}

// ---- when a line was pressed, and a hosts' Allow a policy holds back (#10177) ----------------

#[test]
fn a_press_records_when_and_a_carried_over_line_has_no_time() {
    let at = |root: &std::path::Path, tool: &str| {
        super::local::allowed_persona_hosts(root)[0]
            .lines
            .as_ref()
            .and_then(|lines| lines.iter().find(|line| line.tool == tool))
            .expect("kept")
            .at
    };
    let now = || {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("after 1970")
            .as_secs()
    };
    let root = tempfile::tempdir().expect("a project");
    let before = now();
    press(root.path(), SENTRY, "sentry-read", Press::Allow);
    let pressed = at(root.path(), "sentry-read").expect("a time");
    assert!((before..=now()).contains(&pressed), "{pressed}");

    // An Allow of the whole list says nothing of when each line was allowed.
    let old = tempfile::tempdir().expect("a project");
    allow_whole(old.path(), SENTRY, "devops", false);
    assert_eq!(here(old.path(), SENTRY).tools.len(), 2);
    assert_eq!(at(old.path(), "sentry-read"), None);
}

#[test]
fn hosts_a_policy_locks_out_whole_say_their_allow_is_still_kept_and_arm_nothing() {
    let forbidding = Locks::parse(
        r#"{"sandbox": {"persona-hosts": false}}"#,
        std::path::Path::new("/etc/purlis/policy.json"),
    );
    let root = tempfile::tempdir().expect("a project");
    let under_with = |text: &str| {
        arming(
            root.path(),
            &policy(text).personas,
            "devops",
            &forbidding,
            true,
        )
        .expect("declared")
    };
    let under = || under_with(SENTRY);
    assert_eq!(under().hosts_held, None, "nothing was allowed");
    allow_all(root.path(), &shown(root.path(), SENTRY)).expect("kept");
    assert_eq!(
        shown(root.path(), SENTRY).hosts_held,
        None,
        "in force, not held back"
    );
    // The project's hosts changed under the policy: the Allow is never said to be of the new ones.
    let changed = under_with(&SENTRY.replace("10.0.0.5:6443", "10.0.0.9:6443"));
    assert_eq!(changed.hosts_held, Some(HostsHeld::OfAnotherList));
    assert!(changed.armed_hosts().is_empty());
    let held = under();
    assert_eq!(held.hosts_held, Some(HostsHeld::AsListed));
    assert!(held.armed_hosts().is_empty());
    super::persona::keep_hosts(root.path(), &held, "", false).expect("revoked");
    assert_eq!(under().hosts_held, None);
    // The policy lifted, the revoked hosts wait: nothing was armed by it.
    assert!(shown(root.path(), SENTRY).armed_hosts().is_empty());
}

#[test]
fn an_allow_of_no_hosts_is_never_said_as_kept_once_the_default_persona_changes() {
    let forbidding = Locks::parse(
        r#"{"sandbox": {"persona-hosts": false}}"#,
        std::path::Path::new("/etc/purlis/policy.json"),
    );
    let root = tempfile::tempdir().expect("a project");
    let under = || {
        arming(
            root.path(),
            &policy(SENTRY).personas,
            "devops",
            &forbidding,
            false,
        )
        .expect("declared")
    };
    // The one Allow, pressed while the policy locks the hosts, is of the tool lines alone.
    allow_all(root.path(), &under()).expect("kept");
    assert_eq!(under().hosts_held, None);
    std::fs::write(
        crate::names::manifest(root.path()),
        "[persona]\ndefault = \"devops\"\n",
    )
    .expect("the project file");
    assert_eq!(under().hosts_held, None, "no host was ever allowed");
}

/// An Allow kept before lines had their own is of the hosts and the tools together (#10138): its
/// hosts revoked under a policy that locks both leave the tools allowed, as the Revoke says.
#[test]
fn revoking_locked_hosts_of_an_allow_kept_whole_keeps_its_tool_lines() {
    let forbidding = Locks::parse(
        r#"{"sandbox": {"persona-hosts": false, "persona-tools": false}}"#,
        std::path::Path::new("/etc/purlis/policy.json"),
    );
    let root = tempfile::tempdir().expect("a project");
    allow_whole(root.path(), SENTRY, "devops", false);
    let held = arming(
        root.path(),
        &policy(SENTRY).personas,
        "devops",
        &forbidding,
        true,
    )
    .expect("declared");
    assert_eq!(held.hosts_held, Some(HostsHeld::AsListed));
    assert!(held.armed_tools().is_empty() && held.armed_hosts().is_empty());
    super::persona::keep_hosts(root.path(), &held, "", false).expect("revoked");
    // The policy lifted: the hosts wait, and the tools the person allowed are as they were.
    assert_eq!(
        here(root.path(), SENTRY),
        arms(&[], &["sentry-read", "sentry-write"])
    );
}

#[test]
fn an_answer_kept_for_a_line_whose_program_runs_nothing_here_is_taken_back_by_name() {
    use super::persona::{check_unlisted, revoke_unlisted, unlisted};
    use std::os::unix::fs::PermissionsExt;
    let root = tempfile::tempdir().expect("a project");
    let base = tempfile::tempdir().expect("a machine");
    let system = base.path().join("system");
    std::fs::create_dir_all(&system).expect("dir");
    super::tools::SEARCH_HERE.with(|dirs| *dirs.borrow_mut() = Some(vec![system.clone()]));
    super::tools::TEMPS_HERE.with(|temps| *temps.borrow_mut() = Some(Vec::new()));
    let write = "sentry-write";
    let text = SENTRY.replace(
        "sentry-write = { program = \"sentry-cli\"",
        "sentry-write = { program = \"fetch\"",
    );
    allow_all(root.path(), &shown(root.path(), &text)).expect("kept");
    assert!(
        check_unlisted(
            root.path(),
            "devops",
            Some(&shown(root.path(), &text)),
            write
        )
        .is_err(),
        "a listed line is answered as itself"
    );

    // The program the line names comes to be a shell, which no tool may run.
    let shell = base.path().join("zsh");
    std::fs::write(&shell, "#!/bin/sh\n").expect("written");
    std::fs::set_permissions(&shell, std::fs::Permissions::from_mode(0o755)).expect("mode");
    std::os::unix::fs::symlink(&shell, system.join("fetch")).expect("link");
    let now = shown(root.path(), &text);
    assert_eq!(now.refused.len(), 1, "{:?}", now.refused);
    let kept = super::local::allowed_persona_hosts(root.path()).remove(0);
    let named: Vec<&str> = unlisted(&kept, Some(&now))
        .iter()
        .map(|line| line.tool.as_str())
        .collect();
    assert_eq!(named, [write]);
    check_unlisted(root.path(), "devops", Some(&now), write).expect("an answer is kept");
    revoke_unlisted(root.path(), "devops", write).expect("revoked");
    assert!(check_unlisted(root.path(), "devops", Some(&now), write).is_err());

    // Its program back to one a tool may be: it waits, and the rest is as it was.
    std::fs::remove_file(system.join("fetch")).expect("removed");
    assert_eq!(state_of(root.path(), &text, write), LineState::Waiting);
    assert_eq!(
        here(root.path(), &text),
        arms(&["10.0.0.5:6443"], &["sentry-read"])
    );
    super::tools::SEARCH_HERE.with(|dirs| *dirs.borrow_mut() = None);
    super::tools::TEMPS_HERE.with(|temps| *temps.borrow_mut() = None);
}

/// #10208: under a policy that locks out every host, the one Allow is of the tool lines alone,
/// and the Allow of the hosts stays as it was kept.
#[test]
fn the_one_allow_under_a_policy_that_locks_the_hosts_leaves_their_allow_as_kept() {
    let forbidding = Locks::parse(
        r#"{"sandbox": {"persona-hosts": false}}"#,
        std::path::Path::new("/etc/purlis/policy.json"),
    );
    let root = tempfile::tempdir().expect("a project");
    let under = || {
        arming(
            root.path(),
            &policy(SENTRY).personas,
            "devops",
            &forbidding,
            true,
        )
        .expect("declared")
    };
    allow_all(root.path(), &shown(root.path(), SENTRY)).expect("kept");
    press(root.path(), SENTRY, "sentry-write", Press::Revoke);
    allow_all(root.path(), &under()).expect("kept");
    assert_eq!(under().hosts_held, Some(HostsHeld::AsListed));
    // The policy lifted, the hosts are in force as they were allowed.
    assert_eq!(
        here(root.path(), SENTRY),
        arms(&["10.0.0.5:6443"], &["sentry-read", "sentry-write"])
    );
}

/// #10208: so too where the hosts were allowed before lines had answers of their own, with the
/// tools or before there were any.
#[test]
fn hosts_allowed_before_lines_stay_allowed_through_a_press_under_a_policy_that_locks_them() {
    let forbidding = Locks::parse(
        r#"{"sandbox": {"persona-hosts": false}}"#,
        std::path::Path::new("/etc/purlis/policy.json"),
    );
    let hosts_alone = "[sandbox]\nmode = \"on\"\negress = []\n\n[sandbox.personas.devops]\n\
                       hosts = [\"10.0.0.5:6443\"]\n";
    for allowed in [SENTRY, hosts_alone] {
        for one_line in [false, true] {
            let root = tempfile::tempdir().expect("a project");
            allow_whole(root.path(), allowed, "devops", false);
            let under = || {
                arming(
                    root.path(),
                    &policy(SENTRY).personas,
                    "devops",
                    &forbidding,
                    true,
                )
                .expect("declared")
            };
            let seen = under();
            assert_eq!(seen.hosts_held, Some(HostsHeld::AsListed));
            let tools: &[&str] = if one_line {
                let digest = line_digest_in(&seen, "sentry-read");
                keep_line(root.path(), &seen, "sentry-read", &digest, Press::Allow).expect("kept");
                &["sentry-read"]
            } else {
                allow_all(root.path(), &seen).expect("kept");
                &["sentry-read", "sentry-write"]
            };
            assert_eq!(under().hosts_held, Some(HostsHeld::AsListed));
            // The policy lifted, the hosts are in force as they were allowed.
            assert_eq!(here(root.path(), SENTRY), arms(&["10.0.0.5:6443"], tools));
        }
    }
}
