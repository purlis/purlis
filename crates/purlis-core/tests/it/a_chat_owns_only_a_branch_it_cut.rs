// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A chat's own branch is one the app recorded it creating through the forge route**, and
//! nothing a chat can write: not the piece log (a hand-written `claimed` line, or taking a free
//! folder, is a claim on a folder and no more) and not a clone's refs (a remote ref can be deleted
//! or never fetched). The cut also refuses a name a remote has, as a courtesy.

use crate::support;
use crate::support::forge_listener::{ACME_APP_ID, Answer, PROJECT_ID, World, basic, pkt};

use std::path::Path;

use purlis_core::forge::createdbranches::{self, CreatedBranch};
use purlis_core::forge::requestvouch;
use purlis_core::piececlaim::{self, Act, Live, Writer};
use purlis_core::pieces::Who;
use purlis_core::sandbox::{self, Compiled, Level, Machine, Os, grant};
use purlis_core::worktree::{self, Located, Refusal};

const CHAT: &str = "01J9ZQ3V5N8X4T2K7M6P0R1S2A";
const OTHER: &str = "01J9ZQ3V5N8X4T2K7M6P0R1S2B";
const PROJECT: &str = PROJECT_ID;
const REPO_ID: u64 = ACME_APP_ID;
const HOST: &str = "github.com";
const REPO: &str = "acme/app";

fn who(id: &str) -> Who {
    Who {
        session: Some("7".into()),
        persona: Some("builder".into()),
        chat: Some(id.to_owned()),
        host: "box".into(),
        log: "box".into(),
    }
}

/// The clone has seen `branch` on `origin`, as a fetch leaves it.
fn remote_has(f: &support::Fixture, branch: &str) {
    support::git(
        &f.clone,
        &["remote", "add", "origin", "https://example.invalid/x.git"],
    );
    support::git(
        &f.clone,
        &[
            "update-ref",
            &format!("refs/remotes/origin/{branch}"),
            "HEAD",
        ],
    );
}

#[test]
fn a_cut_may_not_take_the_name_of_a_branch_a_remote_has() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("thing");
    remote_has(&f, "phase-1-proven");

    let refused = worktree::add(&f.plane, &f.ws, &f.repo, "mine", Some("phase-1-proven"));
    assert!(
        matches!(refused, Err(Refusal::BranchTaken { ref branch, .. }) if branch == "phase-1-proven"),
        "{refused:?}"
    );

    // The piece's own name is read the same way, and another name is cut.
    let piece = worktree::add(&f.plane, &f.ws, &f.repo, "phase-1-proven", None);
    assert!(
        matches!(piece, Err(Refusal::BranchTaken { .. })),
        "{piece:?}"
    );
    worktree::add(&f.plane, &f.ws, &f.repo, "mine", Some("task/mine")).unwrap();
}

/// A branch named `origin/x` would shadow the remote-tracking `origin/x` a piece's base can
/// record: `base_ref` reads `refs/heads` first, so the cut refuses any name a remote's prefix
/// reads as `<remote>/<branch>`, whether that remote has the branch yet or not, in any case
/// (`Origin/x`'s loose ref answers for `origin/x` where the disk folds case), and any name
/// starting with `refs/`, which git's rules for a short name read as the ref it spells (#8632).
#[test]
fn a_cut_may_not_take_a_name_that_reads_as_a_remotes_branch() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("thing");
    remote_has(&f, "elsewhere");

    for asked in [
        "refs/heads/origin/x",
        "refs/remotes/origin/x",
        "Refs/heads/origin/x",
    ] {
        let refused = worktree::add(&f.plane, &f.ws, &f.repo, "mine", Some(asked));
        assert!(
            matches!(
                refused,
                Err(Refusal::BranchNamesARef { ref branch, .. }) if branch == asked
            ),
            "{asked}: {refused:?}"
        );
    }
    for asked in ["origin/x", "origin/phase-1-proven", "Origin/x"] {
        let refused = worktree::add(&f.plane, &f.ws, &f.repo, "mine", Some(asked));
        assert!(
            matches!(
                refused,
                Err(Refusal::BranchNamesARemote { ref branch, ref remote, .. })
                    if branch == asked && remote == "origin"
            ),
            "{asked}: {refused:?}"
        );
    }
    // A prefix no remote is called is an ordinary name.
    worktree::add(&f.plane, &f.ws, &f.repo, "mine", Some("upstream/x")).unwrap();
}

fn own(config: &Path, chat: &str) -> Vec<String> {
    createdbranches::created_by(config, PROJECT, chat, HOST, REPO_ID)
}

fn made(branch: &str) -> CreatedBranch {
    CreatedBranch {
        host: HOST.to_owned(),
        repo: REPO.to_owned(),
        repo_id: Some(REPO_ID),
        branch: branch.to_owned(),
        tip: "1".repeat(40),
        fast_forward_only: false,
    }
}

fn located(f: &support::Fixture, piece: &str) -> Located {
    Located {
        workspace: f.ws.clone(),
        repo: f.repo.clone(),
        piece: piece.to_owned(),
    }
}

#[test]
fn a_hand_written_claim_line_makes_a_chat_the_folders_holder_and_no_branch_its_own() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("thing");
    let config = tempfile::tempdir().unwrap();
    worktree::add(&f.plane, &f.ws, &f.repo, "task-one", Some("phase-1-proven")).unwrap();
    // A chat writes a `claimed` line for itself with a ts far ahead, into the log it can reach.
    let log = purlis_core::pieces::log_path(&f.plane, &f.ws, "box");
    std::fs::create_dir_all(log.parent().unwrap()).unwrap();
    let line = serde_json::json!({
        "event": "claimed", "piece": "task-one", "repo": f.repo, "chat": CHAT,
        "session": "7", "persona": "builder", "ts": "2999-01-01T00:00:00Z",
    });
    std::fs::write(&log, format!("{line}\n")).unwrap();

    // The claim does what a claim does: the chat holds the folder...
    let writer = piececlaim::writer(
        &f.plane,
        &located(&f, "task-one"),
        Some(CHAT),
        None,
        Act::Commit,
    );
    assert_eq!(writer, Writer::Yours);
    // ...and that makes no branch its own: the app's record is not written from the log, and a
    // line a chat forged for itself into the one file it can reach is not read as a creation.
    assert!(!createdbranches::file_in(config.path()).exists());
    assert!(own(config.path(), CHAT).is_empty());
}

#[test]
fn taking_a_free_folder_on_an_existing_branch_makes_it_no_ones_own() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("thing");
    let config = tempfile::tempdir().unwrap();
    worktree::add(&f.plane, &f.ws, &f.repo, "task-one", Some("task/one")).unwrap();
    let live = [Live {
        id: CHAT.to_owned(),
        chat: Some(7),
        back: true,
        title: None,
    }];
    piececlaim::take(
        &f.plane,
        &located(&f, "task-one"),
        &who(CHAT),
        Some(&live),
        Act::Commit,
        jiff::Timestamp::now(),
    )
    .unwrap();

    assert!(!createdbranches::file_in(config.path()).exists());
    assert!(own(config.path(), CHAT).is_empty());
}

#[test]
fn a_remote_ref_that_is_deleted_or_never_fetched_lets_the_name_be_cut_and_still_not_be_owned() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("thing");
    let config = tempfile::tempdir().unwrap();
    remote_has(&f, "m75-policy");
    assert!(worktree::add(&f.plane, &f.ws, &f.repo, "spoof", Some("m75-policy")).is_err());

    // The chat deletes the ref the cut check reads (or it was never fetched), and cuts the name.
    support::git(
        &f.clone,
        &["update-ref", "-d", "refs/remotes/origin/m75-policy"],
    );
    worktree::add(&f.plane, &f.ws, &f.repo, "spoof", Some("m75-policy")).unwrap();

    assert!(!createdbranches::file_in(config.path()).exists());
    assert!(own(config.path(), CHAT).is_empty());
}

#[test]
fn a_branch_recorded_as_created_is_its_creating_chats_own_and_no_other_chats() {
    purlis_core::unsteered!();
    let config = tempfile::tempdir().unwrap();
    createdbranches::record(config.path(), PROJECT, CHAT, &[made("task/one")]).unwrap();

    assert_eq!(own(config.path(), CHAT), ["task/one"]);
    // A resumed chat has another id: it owns none, and may fast-forward the branch only.
    assert!(own(config.path(), OTHER).is_empty());
}

#[test]
fn another_projects_chat_with_the_same_id_and_an_old_line_with_no_project_id_own_nothing() {
    purlis_core::unsteered!();
    let config = tempfile::tempdir().unwrap();
    createdbranches::record(config.path(), PROJECT, CHAT, &[made("task/one")]).unwrap();
    let file = createdbranches::file_in(config.path());
    let mut text = std::fs::read_to_string(&file).unwrap();
    text.push_str(&format!(
        "{}\n",
        serde_json::json!({"project": "/work/project", "chat": CHAT, "host": HOST, "repo": REPO, "branch": "task/old"})
    ));
    std::fs::write(&file, text).unwrap();

    assert_eq!(own(config.path(), CHAT), ["task/one"]);
    let elsewhere = createdbranches::created_by(
        config.path(),
        "01J9ZQ3V5N8X4T2K7M6P0R1S2Q",
        CHAT,
        HOST,
        REPO_ID,
    );
    assert!(elsewhere.is_empty());
}

fn record_line(chat: &str, branch: &str) -> String {
    format!(
        "{}\n",
        serde_json::json!({"project_id": PROJECT, "chat": chat, "host": HOST, "repo": REPO, "repo_id": REPO_ID, "branch": branch, "tip": "1".repeat(40)})
    )
}

#[test]
fn a_line_forged_for_another_chats_id_is_not_own_for_this_chat() {
    purlis_core::unsteered!();
    let config = tempfile::tempdir().unwrap();
    createdbranches::record(config.path(), PROJECT, OTHER, &[made("task/theirs")]).unwrap();
    // A line a chat appended by hand, naming the other chat, in the file the route reads.
    let file = createdbranches::file_in(config.path());
    let mut text = std::fs::read_to_string(&file).unwrap();
    text.push_str(&record_line(OTHER, "task/forged"));
    std::fs::write(&file, text).unwrap();

    assert!(own(config.path(), CHAT).is_empty());
    assert_eq!(own(config.path(), OTHER), ["task/theirs", "task/forged"]);
}

/// Whether the floor denies a sandboxed chat to write `path`, with `config` the config root.
fn floor_denies_writing(config: &Path, path: std::path::PathBuf) -> bool {
    let project = tempfile::tempdir().unwrap();
    let machine = Machine {
        env: purlis_core::secrets::Env::of(&[("XDG_CONFIG_HOME", &config.display().to_string())]),
        home: Some(std::path::PathBuf::from("/nonexistent-home/op")),
        os: Os::MacOs,
    };
    let compiled = Compiled::floor(project.path(), &machine, &grant::Grants::default());
    assert_eq!(compiled.level, Level::Floor);
    sandbox::covering(&compiled.denied.paths, &[path]).is_some()
}

#[test]
fn the_record_of_vouches_is_in_a_folder_the_floor_denies_a_chat_to_write() {
    purlis_core::unsteered!();
    let config = tempfile::tempdir().unwrap();
    assert!(floor_denies_writing(
        config.path(),
        requestvouch::file_in(config.path())
    ));
    // The floor is purlis's folder and not the whole config root, so the line above is about
    // where the record is kept.
    assert!(!floor_denies_writing(
        config.path(),
        config.path().join("vouches.jsonl")
    ));
}

#[test]
fn the_record_file_is_in_a_folder_the_floor_denies_a_chat_to_write() {
    purlis_core::unsteered!();
    let config = tempfile::tempdir().unwrap();
    let denied = |path| floor_denies_writing(config.path(), path);

    // Where the record is kept, and where it was kept in the first version of this change
    // (`<config>/forge-created-branches.jsonl`, beside purlis's folder and not in it).
    assert!(denied(createdbranches::file_in(config.path())));
    assert!(!denied(config.path().join("forge-created-branches.jsonl")));
}

/// A route whose confirmed branches are written to `config`, and a push of `branch` through it.
fn push_through(w: &World, branch: &str, old: &str, answer: Answer) -> u16 {
    push_moving(w, branch, old, &"1".repeat(40), answer)
}

/// What [`push_moving`] says of a push the route refused: git is answered `200` with a
/// report-status that rejects each ref ([`refused_in_gits_words`]), which this stands for.
const REFUSED: u16 = 403;

/// The same push, from `old` to `new`: the forge's status where the route let it through, and
/// [`REFUSED`] where the route answered it itself.
fn push_moving(w: &World, branch: &str, old: &str, new: &str, answer: Answer) -> u16 {
    let reply = push_reply(w, branch, old, new, answer);
    if refused_in_gits_words(&reply, branch) {
        REFUSED
    } else {
        reply.status
    }
}

/// Whether the route answered the push itself, with a report-status that rejects `branch`.
fn refused_in_gits_words(reply: &support::forge_listener::Reply, branch: &str) -> bool {
    reply.status == 200
        && reply
            .text()
            .contains(&format!("ng refs/heads/{branch} purlis: "))
}

fn push_reply(
    w: &World,
    branch: &str,
    old: &str,
    new: &str,
    answer: Answer,
) -> support::forge_listener::Reply {
    push_reply_to(w, ("github.com", 443), "acme/app", branch, old, new, answer)
}

/// A push of `branch` from `old` to `new` to `repo` on `host` and `port`, through the route.
fn push_reply_to(
    w: &World,
    (host, port): (&str, u16),
    repo: &str,
    branch: &str,
    old: &str,
    new: &str,
    answer: Answer,
) -> support::forge_listener::Reply {
    let line = format!("{old} {new} refs/heads/{branch}\0 report-status side-band-64k agent=git/2");
    let body = format!("{}0000PACK....", pkt(&line));
    // A client names a port that is not the scheme's in its `Host`, as git does.
    let named = if port == 443 {
        host.to_owned()
    } else {
        format!("{host}:{port}")
    };
    let request = format!(
        "POST /{repo}.git/git-receive-pack HTTP/1.1\r\nHost: {named}\r\nAuthorization: {}\r\nContent-Type: application/x-git-receive-pack-request\r\nContent-Length: {}\r\n\r\n{body}",
        basic("x-access-token", w.sentinel.expose()),
        body.len()
    );
    let ca = purlis_core::forge::proxy::listener::ChatCa::new(&w.proxy.terminable_hosts(&w.chat))
        .unwrap();
    w.fake.answer(answer);
    support::forge_listener::tls(w, &ca, host, port, host, request.as_bytes()).expect("a handshake")
}

#[test]
fn a_refused_or_failed_push_leaves_no_record_on_disk_and_an_accepted_one_leaves_it() {
    purlis_core::unsteered!();
    let config = tempfile::tempdir().unwrap();
    let w = World::recording_to(config.path().to_owned());
    let zero = "0".repeat(40);
    let file = createdbranches::file_in(config.path());

    // The forge says `ng`.
    let ng = Answer::ok(&format!(
        "{}{}0000",
        pkt("unpack ok\n"),
        pkt("ng refs/heads/mine rejected\n")
    ));
    assert_eq!(push_through(&w, "mine", &zero, ng), 200);
    assert!(!file.exists(), "an ng is no creation");

    // The forge answers with an error status, even with an `ok` body.
    let ok = || {
        Answer::ok(&format!(
            "{}{}0000",
            pkt("unpack ok\n"),
            pkt("ok refs/heads/mine\n")
        ))
    };
    assert_eq!(push_through(&w, "mine", &zero, ok().status(502)), 502);
    assert!(!file.exists(), "a non-200 is no creation");
    assert!(own(config.path(), "chat-listener").is_empty());

    // The forge takes it: the record is on disk, under this chat's id only.
    assert_eq!(push_through(&w, "mine", &zero, ok()), 200);
    assert_eq!(own(config.path(), "chat-listener"), ["mine"]);
    assert!(own(config.path(), CHAT).is_empty());
}

#[test]
fn a_create_that_differs_from_a_branch_the_forge_has_only_in_case_is_refused() {
    purlis_core::unsteered!();
    let config = tempfile::tempdir().unwrap();
    let w = World::recording_to(config.path().to_owned());
    w.proxy.note_advertised(
        &w.chat,
        "github.com",
        "acme/app",
        vec!["main".into(), "fix".into()],
    );
    let ok = Answer::ok(&format!(
        "{}{}0000",
        pkt("unpack ok\n"),
        pkt("ok refs/heads/Fix\n")
    ));

    assert_eq!(push_through(&w, "Fix", &"0".repeat(40), ok), 403);
    assert!(w.fake.requests().is_empty(), "never sent");
    assert!(!createdbranches::file_in(config.path()).exists());
}

/// The forge's answer to a push that makes `branch`.
fn accepted(branch: &str) -> Answer {
    Answer::ok(&format!(
        "{}{}0000",
        pkt("unpack ok\n"),
        pkt(&format!("ok refs/heads/{branch}\n"))
    ))
}

#[test]
fn the_normal_case_a_chat_creates_a_branch_through_the_route_and_owns_it_next_run() {
    purlis_core::unsteered!();
    let config = tempfile::tempdir().unwrap();
    let w = World::recording_to(config.path().to_owned());
    assert_eq!(
        push_through(&w, "mine", &"0".repeat(40), accepted("mine")),
        200
    );

    assert_eq!(own(config.path(), "chat-listener"), ["mine"]);
    // The line names the forge's repo id and the tip the push made the branch at.
    let text = std::fs::read_to_string(createdbranches::file_in(config.path())).unwrap();
    let line: serde_json::Value = serde_json::from_str(text.lines().next().unwrap()).unwrap();
    assert_eq!(line["repo_id"], REPO_ID);
    assert_eq!(line["project_id"], PROJECT);
    assert_eq!(line["tip"], "1".repeat(40));
}

#[test]
fn a_repo_made_again_at_the_same_path_owns_nothing_the_old_repo_recorded() {
    purlis_core::unsteered!();
    let config = tempfile::tempdir().unwrap();
    let w = World::recording_to(config.path().to_owned());
    push_through(&w, "mine", &"0".repeat(40), accepted("mine"));
    assert_eq!(own(config.path(), "chat-listener"), ["mine"]);

    // Same host and path, another forge id.
    let again =
        createdbranches::created_by(config.path(), PROJECT, "chat-listener", HOST, REPO_ID + 1);
    assert!(again.is_empty());
}

#[test]
fn a_different_project_at_the_same_path_owns_nothing_the_first_recorded() {
    purlis_core::unsteered!();
    let config = tempfile::tempdir().unwrap();
    let w = World::recording_to(config.path().to_owned());
    push_through(&w, "mine", &"0".repeat(40), accepted("mine"));

    // Another project (another stable id), whatever path it sits at, with the same chat id.
    let other = createdbranches::created_by(
        config.path(),
        "01J9ZQ3V5N8X4T2K7M6P0R1S2Q",
        "chat-listener",
        HOST,
        REPO_ID,
    );
    assert!(other.is_empty());
}

#[test]
fn a_branch_deleted_and_made_again_by_someone_else_is_not_the_chats() {
    purlis_core::unsteered!();
    let config = tempfile::tempdir().unwrap();
    let w = World::recording_to(config.path().to_owned());
    push_through(&w, "mine", &"0".repeat(40), accepted("mine"));
    assert_eq!(own(config.path(), "chat-listener"), ["mine"]);

    // The forge's next advertisement for a push does not list `mine`: it was deleted. A
    // colleague makes the name again outside the route; the route never sees that.
    w.proxy
        .note_advertised(&w.chat, HOST, REPO, vec!["main".into()]);
    assert!(own(config.path(), "chat-listener").is_empty());

    // The chat's own later update of the name is refused, though the forge has it again.
    w.proxy
        .note_advertised(&w.chat, HOST, REPO, vec!["main".into(), "mine".into()]);
    assert_eq!(
        push_through(&w, "mine", &"2".repeat(40), accepted("mine")),
        403
    );
    assert!(own(config.path(), "chat-listener").is_empty());
}

/// A merge deleted the chat's head branch on the forge, another chat made the name again through
/// the route, and only then did this chat's route note the advertisement it had read while the
/// name was gone (#7848). The `gone` it writes ends this chat's record, never the other chat's.
#[test]
fn a_branch_a_merge_deleted_ends_only_the_record_of_the_chat_that_owned_it() {
    purlis_core::unsteered!();
    let config = tempfile::tempdir().unwrap();
    let w = World::recording_to(config.path().to_owned());
    push_through(&w, "mine", &"0".repeat(40), accepted("mine"));
    assert_eq!(own(config.path(), "chat-listener"), ["mine"]);

    // The merge deleted `mine`; another chat made it again through the route.
    let theirs = CreatedBranch {
        tip: "3".repeat(40),
        ..made("mine")
    };
    createdbranches::record_via(
        config.path(),
        PROJECT,
        OTHER,
        &[theirs],
        Some(createdbranches::Via::Route),
    )
    .unwrap();

    // This chat's advertisement, read while the name was gone, is noted now.
    w.proxy
        .note_advertised(&w.chat, HOST, REPO, vec!["main".into()]);

    assert!(own(config.path(), "chat-listener").is_empty());
    assert_eq!(
        own(config.path(), OTHER),
        ["mine"],
        "another chat's record of the name it made again stands"
    );
    let owner = createdbranches::owner_line(config.path(), HOST, REPO_ID, "mine")
        .expect("the other chat still owns the branch");
    assert_eq!(owner.chat, OTHER);
    assert_eq!(owner.tip, "3".repeat(40));
    assert_eq!(owner.via, Some(createdbranches::Via::Route));
}

/// A merge deletes another chat's branch, and this chat pushes the name again (#7848). Making it
/// would end that chat's record with no press of the person's, so the route does not.
#[test]
fn a_chat_does_not_make_again_a_name_another_chats_record_holds() {
    purlis_core::unsteered!();
    let config = tempfile::tempdir().unwrap();
    createdbranches::record_via(
        config.path(),
        PROJECT,
        OTHER,
        &[made("theirs")],
        Some(createdbranches::Via::Route),
    )
    .unwrap();
    let w = World::recording_to(config.path().to_owned());
    // The forge no longer lists `theirs`: the advertisement ends no record of another chat's.
    w.proxy
        .note_advertised(&w.chat, HOST, REPO, vec!["main".into()]);
    assert_eq!(own(config.path(), OTHER), ["theirs"]);

    let requests = w.fake.requests().len();
    assert_eq!(
        push_moving(
            &w,
            "theirs",
            &"0".repeat(40),
            &"2".repeat(40),
            accepted("theirs")
        ),
        REFUSED
    );
    assert_eq!(w.fake.requests().len(), requests, "never sent");
    assert_eq!(own(config.path(), OTHER), ["theirs"]);
    assert!(own(config.path(), "chat-listener").is_empty());

    // A name no record holds is made as before.
    assert_eq!(
        push_through(
            &w,
            "another-name",
            &"0".repeat(40),
            accepted("another-name")
        ),
        200
    );
}

/// A push of two new branches, one under a name another chat's record holds: the push is one
/// act, so none of it is sent, and git is told why for each ref.
#[test]
fn a_push_that_mixes_a_held_name_with_a_good_ref_is_refused_whole_and_says_why() {
    purlis_core::unsteered!();
    let config = tempfile::tempdir().unwrap();
    createdbranches::record_via(
        config.path(),
        PROJECT,
        OTHER,
        &[made("theirs")],
        Some(createdbranches::Via::Route),
    )
    .unwrap();
    let w = World::recording_to(config.path().to_owned());
    w.proxy
        .note_advertised(&w.chat, HOST, REPO, vec!["main".into()]);
    let requests = w.fake.requests().len();

    // The good ref first, so a check that stops short of the whole push is caught.
    let reply = push_of_new_branches(&w, &["mine", "theirs"]);

    assert_eq!(reply.status, 200, "git reads a report-status, not an error");
    let text = reply.text();
    for branch in ["mine", "theirs"] {
        assert!(
            text.contains(&format!(
                "ng refs/heads/{branch} purlis: another chat's record holds this branch name; \
                 push under another name, or ask the person to make this one\n"
            )),
            "{branch}: {text}"
        );
    }
    assert_eq!(w.fake.requests().len(), requests, "never sent");
    assert_eq!(own(config.path(), OTHER), ["theirs"]);
    assert!(own(config.path(), "chat-listener").is_empty());
}

/// A record that is there and does not read holds every name, so "push under another name"
/// would be no way out: the refusal says the record was not read.
#[test]
fn a_record_that_does_not_read_is_what_the_refusal_says_not_another_chats_name() {
    purlis_core::unsteered!();
    let config = tempfile::tempdir().unwrap();
    // A folder where the record file goes: there, and not readable as a file.
    std::fs::create_dir_all(createdbranches::file_in(config.path())).unwrap();
    let w = World::recording_to(config.path().to_owned());
    w.proxy
        .note_advertised(&w.chat, HOST, REPO, vec!["main".into()]);
    let requests = w.fake.requests().len();

    let reply = push_of_new_branches(&w, &["mine"]);

    let text = reply.text();
    assert!(
        text.contains("ng refs/heads/mine purlis: it could not read its record"),
        "{text}"
    );
    assert!(!text.contains("push under another name"), "{text}");
    assert!(!text.contains(config.path().to_str().unwrap()), "{text}");
    assert_eq!(w.fake.requests().len(), requests, "never sent");
}

/// The ask that lets a chat push a branch is answered by the person, never by the chat.
#[test]
fn the_advice_for_a_held_name_says_the_allow_is_the_persons_press() {
    purlis_core::unsteered!();
    let advice = purlis_core::forge::proxy::Refusal::AnothersBranchName
        .advice()
        .expect("a way round");
    assert!(
        advice.contains("Allow is the person's press, not this chat's"),
        "{advice}"
    );
}

/// One push, through the route, that makes each of `branches`.
fn push_of_new_branches(w: &World, branches: &[&str]) -> support::forge_listener::Reply {
    let (zero, new) = ("0".repeat(40), "2".repeat(40));
    let mut body = String::new();
    for (at, branch) in branches.iter().enumerate() {
        // The first command line carries the client's capabilities.
        let caps = if at == 0 {
            "\0 report-status side-band-64k agent=git/2"
        } else {
            ""
        };
        body.push_str(&pkt(&format!("{zero} {new} refs/heads/{branch}{caps}")));
    }
    body.push_str("0000PACK....");
    let request = format!(
        "POST /{REPO}.git/git-receive-pack HTTP/1.1\r\nHost: {HOST}\r\nAuthorization: {}\r\nContent-Type: application/x-git-receive-pack-request\r\nContent-Length: {}\r\n\r\n{body}",
        basic("x-access-token", w.sentinel.expose()),
        body.len()
    );
    let ca = purlis_core::forge::proxy::listener::ChatCa::new(&w.proxy.terminable_hosts(&w.chat))
        .unwrap();
    w.fake.answer(accepted(branches[0]));
    support::forge_listener::tls(w, &ca, HOST, 443, HOST, request.as_bytes()).expect("a handshake")
}

/// The chat's own name, deleted by a merge, is its to make again; so is one the person's press
/// or the owner's own route has ended.
#[test]
fn a_chat_makes_again_its_own_name_and_one_its_owner_saw_gone() {
    purlis_core::unsteered!();
    let config = tempfile::tempdir().unwrap();
    let w = World::recording_to(config.path().to_owned());
    push_through(&w, "mine", &"0".repeat(40), accepted("mine"));
    // The next advertisement read does not list it: the chat's own record ends, and it makes it.
    w.proxy
        .note_advertised(&w.chat, HOST, REPO, vec!["main".into()]);
    assert_eq!(
        push_through(&w, "mine", &"0".repeat(40), accepted("mine")),
        200
    );

    // Another chat's name, once that chat's own route saw it gone, is nobody's.
    createdbranches::record(config.path(), PROJECT, OTHER, &[made("theirs")]).unwrap();
    createdbranches::forget(config.path(), PROJECT, OTHER, &[made("theirs")]).unwrap();
    assert_eq!(
        push_through(&w, "theirs", &"0".repeat(40), accepted("theirs")),
        200
    );
}

/// A parent takes up the branch purlis cut for its ended task, making it again included.
#[test]
fn a_chat_makes_again_the_name_of_its_ended_tasks_branch() {
    purlis_core::unsteered!();
    let config = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let w = a_world_whose_chat_dispatched_the_task_that_made(config.path(), project.path(), "work");
    w.proxy
        .note_advertised(&w.chat, HOST, REPO, vec!["main".into()]);
    assert_eq!(
        push_through(&w, "work", &"0".repeat(40), accepted("work")),
        200
    );
}

/// A `gone` line written before it named its chat ends whoever's record is the last, as it did.
#[test]
fn a_gone_line_that_names_no_chat_still_ends_the_last_record() {
    purlis_core::unsteered!();
    let config = tempfile::tempdir().unwrap();
    createdbranches::record(config.path(), PROJECT, OTHER, &[made("old")]).unwrap();
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(createdbranches::file_in(config.path()))
        .unwrap();
    std::io::Write::write_all(
        &mut file,
        format!(
            "{{\"host\":\"{HOST}\",\"repo\":\"{REPO}\",\"repo_id\":{REPO_ID},\"branch\":\"old\",\"gone\":true}}\n"
        )
        .as_bytes(),
    )
    .unwrap();
    assert!(own(config.path(), OTHER).is_empty());
    assert_eq!(
        createdbranches::owner_line(config.path(), HOST, REPO_ID, "old"),
        None
    );
}

fn tip_of(config: &Path, chat: &str) -> Option<String> {
    createdbranches::tip_of(config, PROJECT, chat, HOST, REPO_ID, "mine")
}

#[test]
fn consecutive_pushes_of_a_branch_the_chat_made_are_allowed_each_from_the_tip_before() {
    purlis_core::unsteered!();
    let config = tempfile::tempdir().unwrap();
    let w = World::recording_to(config.path().to_owned());
    let (one, two, three) = ("1".repeat(40), "2".repeat(40), "3".repeat(40));
    assert_eq!(
        push_through(&w, "mine", &"0".repeat(40), accepted("mine")),
        200
    );
    assert_eq!(tip_of(config.path(), "chat-listener"), Some(one.clone()));

    // Each confirmed push moves the tip the next update must name.
    assert_eq!(push_moving(&w, "mine", &one, &two, accepted("mine")), 200);
    assert_eq!(tip_of(config.path(), "chat-listener"), Some(two.clone()));
    assert_eq!(push_moving(&w, "mine", &two, &three, accepted("mine")), 200);
    assert_eq!(tip_of(config.path(), "chat-listener"), Some(three));

    // A push the forge refused moves nothing: the old tip stays the one to name.
    let ng = Answer::ok(&format!(
        "{}{}0000",
        pkt("unpack ok\n"),
        pkt("ng refs/heads/mine rejected\n")
    ));
    assert_eq!(push_moving(&w, "mine", &"3".repeat(40), &one, ng), 200);
    assert_eq!(tip_of(config.path(), "chat-listener"), Some("3".repeat(40)));
}

#[test]
fn a_chat_deletes_no_branch_not_even_one_it_made_at_the_tip_it_last_pushed() {
    purlis_core::unsteered!();
    let config = tempfile::tempdir().unwrap();
    let w = World::recording_to(config.path().to_owned());
    let (one, two, zero) = ("1".repeat(40), "2".repeat(40), "0".repeat(40));
    push_through(&w, "mine", &zero, accepted("mine"));
    assert_eq!(push_moving(&w, "mine", &one, &two, accepted("mine")), 200);

    // From the tip it last pushed, even its own branch is not deleted; a stale or foreign tip is
    // refused alike, and none of them is sent.
    let requests = w.fake.requests().len();
    for old in [&two, &one, &"3".repeat(40)] {
        assert_eq!(push_moving(&w, "mine", old, &zero, accepted("mine")), 403);
    }

    // A branch another chat made, or one with no record, is not the chat's to delete either.
    createdbranches::record(config.path(), PROJECT, OTHER, &[made("theirs")]).unwrap();
    for branch in ["theirs", "colleague"] {
        let old = "1".repeat(40);
        assert_eq!(
            push_moving(&w, branch, &old, &zero, accepted(branch)),
            403,
            "{branch}"
        );
    }
    assert_eq!(w.fake.requests().len(), requests, "never sent");
}

#[test]
fn an_update_of_a_branch_someone_else_made_again_is_refused_though_the_advertisement_lists_it() {
    purlis_core::unsteered!();
    let config = tempfile::tempdir().unwrap();
    let w = World::recording_to(config.path().to_owned());
    push_through(&w, "mine", &"0".repeat(40), accepted("mine"));

    // A colleague deleted `mine` and made it again, at another commit, outside the route. The
    // chat's next advertisement lists the name, so no `gone` line is ever written for it.
    w.proxy
        .note_advertised(&w.chat, HOST, REPO, vec!["main".into(), "mine".into()]);
    let theirs = "3".repeat(40);
    let requests = w.fake.requests().len();
    assert_eq!(
        push_moving(&w, "mine", &theirs, &"4".repeat(40), accepted("mine")),
        403
    );
    assert_eq!(w.fake.requests().len(), requests, "never sent");
    assert_eq!(tip_of(config.path(), "chat-listener"), Some("1".repeat(40)));
}

#[test]
fn an_update_of_a_branch_someone_else_made_again_is_refused_when_no_advertisement_was_read() {
    purlis_core::unsteered!();
    let config = tempfile::tempdir().unwrap();
    let w = World::recording_to(config.path().to_owned());
    push_through(&w, "mine", &"0".repeat(40), accepted("mine"));

    // The chat sends receive-pack without reading the advertisement again; nothing ends the
    // record, and the forge's `mine` is another commit.
    let requests = w.fake.requests().len();
    assert_eq!(
        push_moving(
            &w,
            "mine",
            &"3".repeat(40),
            &"4".repeat(40),
            accepted("mine")
        ),
        403
    );
    assert_eq!(w.fake.requests().len(), requests, "never sent");
}

#[test]
fn a_push_another_chat_made_through_the_route_moves_the_tip_under_this_live_run() {
    purlis_core::unsteered!();
    let config = tempfile::tempdir().unwrap();
    let w = World::recording_to(config.path().to_owned());
    push_through(&w, "mine", &"0".repeat(40), accepted("mine"));

    // Another chat's confirmed push of the name is the last line for it.
    createdbranches::record(
        config.path(),
        PROJECT,
        OTHER,
        &[CreatedBranch {
            tip: "3".repeat(40),
            fast_forward_only: false,
            ..made("mine")
        }],
    )
    .unwrap();

    // This run read the record at its start, and still names the tip it left: refused.
    assert_eq!(
        push_moving(
            &w,
            "mine",
            &"1".repeat(40),
            &"4".repeat(40),
            accepted("mine")
        ),
        403
    );
    assert_eq!(tip_of(config.path(), "chat-listener"), None);
}

#[test]
fn a_tip_line_that_is_garbled_or_missing_fails_closed() {
    purlis_core::unsteered!();
    let config = tempfile::tempdir().unwrap();
    let w = World::recording_to(config.path().to_owned());
    push_through(&w, "mine", &"0".repeat(40), accepted("mine"));
    let file = createdbranches::file_in(config.path());

    for tip in ["not-a-commit", "", &"1".repeat(39)] {
        // The chat's own latest line for the branch, with a tip that does not read.
        let line = serde_json::json!({
            "project_id": PROJECT, "chat": "chat-listener", "host": HOST, "repo": REPO,
            "repo_id": REPO_ID, "branch": "mine", "tip": tip,
        });
        let mut text = std::fs::read_to_string(&file).unwrap();
        text.push_str(&format!("{line}\n"));
        std::fs::write(&file, text).unwrap();

        // Even naming the tip the chat's last good push left: no tip reads, no update.
        assert_eq!(
            push_moving(
                &w,
                "mine",
                &"1".repeat(40),
                &"2".repeat(40),
                accepted("mine")
            ),
            403,
            "tip {tip:?}"
        );
    }

    // A line with no tip key at all is the same.
    let line = serde_json::json!({
        "project_id": PROJECT, "chat": "chat-listener", "host": HOST, "repo": REPO,
        "repo_id": REPO_ID, "branch": "mine",
    });
    let mut text = std::fs::read_to_string(&file).unwrap();
    text.push_str(&format!("{line}\n"));
    std::fs::write(&file, text).unwrap();
    assert_eq!(
        push_moving(
            &w,
            "mine",
            &"1".repeat(40),
            &"2".repeat(40),
            accepted("mine")
        ),
        403
    );
}

#[test]
fn a_refused_push_is_answered_in_gits_own_words_and_never_reaches_the_forge() {
    purlis_core::unsteered!();
    let config = tempfile::tempdir().unwrap();
    let w = World::recording_to(config.path().to_owned());
    // A branch no record says the chat made: an update of it is refused.
    let reply = push_reply(
        &w,
        "theirs",
        &"3".repeat(40),
        &"4".repeat(40),
        accepted("theirs"),
    );
    assert_eq!(reply.status, 200, "git reads a report-status, not an error");
    assert_eq!(
        reply.header("content-type"),
        Some("application/x-git-receive-pack-result")
    );
    // Side-band channel 1 carries the report: `unpack ok` and one `ng` with purlis's reason.
    assert_eq!(reply.body[4], 1, "the side-band the client asked for");
    let text = reply.text();
    assert!(text.contains("unpack ok\n"), "{text}");
    assert!(
        text.contains(&format!("ng refs/heads/theirs {NOT_YOUR_BRANCH_REASON}\n")),
        "{text}"
    );
    assert!(reply.body.ends_with(b"0000"));
    // Nothing went to the forge, and what git is told carries no credential, sentinel or path.
    assert!(w.fake.requests().is_empty(), "never sent");
    assert!(!text.contains(w.sentinel.expose()), "{text}");
    assert!(!text.contains(config.path().to_str().unwrap()), "{text}");
    assert!(!createdbranches::file_in(config.path()).exists());
}

#[test]
fn a_refused_advertisement_is_an_err_line_git_prints_and_the_forge_never_sees_it() {
    purlis_core::unsteered!();
    let w = World::new();
    let request = format!(
        "GET /acme/other.git/info/refs?service=git-receive-pack HTTP/1.1\r\nHost: github.com\r\nAuthorization: {}\r\n\r\n",
        basic("x-access-token", w.sentinel.expose()),
    );
    let ca = purlis_core::forge::proxy::listener::ChatCa::new(&w.proxy.terminable_hosts(&w.chat))
        .unwrap();
    let reply =
        support::forge_listener::tls(&w, &ca, "github.com", 443, "github.com", request.as_bytes())
            .expect("a handshake");
    assert_eq!(reply.status, 200);
    assert_eq!(
        reply.header("content-type"),
        Some("application/x-git-receive-pack-advertisement")
    );
    let text = reply.text();
    assert!(
        text.starts_with("001f# service=git-receive-pack\n0000"),
        "{text}"
    );
    assert!(
        text.ends_with("ERR purlis: this repo is not one of this chat's\n"),
        "{text}"
    );
    assert!(w.fake.requests().is_empty(), "never sent");
}

/// A task of the chat in [`World`] (`chat-listener`), as the lineage rule reads it, and the
/// ways a test breaks it.
struct Task {
    /// The branch purlis cut for the task, as its dispatch record names it.
    cut: &'static str,
    /// The branch the task's confirmed push recorded.
    pushed: &'static str,
    /// The chat whose push it was.
    pusher: &'static str,
    ended: bool,
    via: Option<createdbranches::Via>,
    /// Another persona was dispatched to.
    other_persona: bool,
    /// The task ran in another workspace.
    other_workspace: bool,
    /// The chat is the task's grandparent: a chat it asked for asked for the task.
    grandchild: bool,
    /// The person dispatched it from the chat's tab.
    by_person: bool,
    /// Who asked whom, `(asker, worker)`, in place of the chat asking for the task: each a task
    /// cut `cut`, ended where the task is.
    dispatches: Option<&'static [(&'static str, &'static str)]>,
    /// The names the project protects, exactly, as the route is wired with them.
    protecting: &'static [&'static str],
}

impl Task {
    fn good(branch: &'static str) -> Self {
        Self {
            cut: branch,
            pushed: branch,
            pusher: "task-chat",
            ended: true,
            via: Some(createdbranches::Via::Route),
            other_persona: false,
            other_workspace: false,
            grandchild: false,
            by_person: false,
            dispatches: None,
            protecting: &[],
        }
    }
}

/// The chat in [`World`] (`chat-listener`) asked for a task, which made `work` and ended.
fn a_world_whose_chat_dispatched_the_task_that_made(
    config: &Path,
    project: &Path,
    branch: &'static str,
) -> World {
    a_world_with(config, project, &Task::good(branch))
}

fn a_world_with(config: &Path, project: &Path, task: &Task) -> World {
    let project = seed(config, project, task);
    World::recording_with_dispatches_protecting(config.to_owned(), project, task.protecting)
}

/// The app's dispatch records in `project` and the task's route push in `config`, as `task`
/// says; the project as the app holds it.
fn seed(config: &Path, project: &Path, task: &Task) -> std::path::PathBuf {
    use purlis_core::dispatchrecord::{
        self, Asker, ChatRef, Ending, Mode, Opening, Place, Worker, Worktree,
    };
    // As the app's own project path: a store is read through no link.
    let project = &std::fs::canonicalize(project).unwrap();
    let chat = |id: &str| ChatRef {
        chat: 1,
        id: Some(id.to_owned()),
        name: "a chat".to_owned(),
        persona: Some("builder".to_owned()),
    };
    let opening = |asker: &str, worker: &str| Opening {
        mode: Mode::Task,
        asker: Asker {
            chat: chat(asker),
            workspace: Some("alpha".to_owned()),
            by_person: task.by_person,
            ..Asker::default()
        },
        persona: Some(
            if task.other_persona {
                "tester"
            } else {
                "builder"
            }
            .to_owned(),
        ),
        worker: Worker {
            chat: chat(worker),
            ..Worker::default()
        },
        task: None,
        place: Place {
            workspace: Some(
                if task.other_workspace {
                    "beta"
                } else {
                    "alpha"
                }
                .to_owned(),
            ),
            folder: None,
            worktree: Some(Worktree {
                repo: "app".to_owned(),
                piece: "work".to_owned(),
                branch: Some(task.cut.to_owned()),
                there_before: false,
                removed: None,
                kept: Vec::new(),
                rest: Default::default(),
            }),
            rest: Default::default(),
        },
        brief: "do it".to_owned(),
        report_owed: true,
    };
    let now = "2026-11-23T10:00:00Z".parse().unwrap();
    let open = |asker: &str, worker: &str, ended: bool| {
        let record = dispatchrecord::open(project, opening(asker, worker), now).unwrap();
        if ended {
            assert!(dispatchrecord::close(project, &record.id, Ending::default(), now).unwrap());
        }
    };
    if let Some(dispatches) = task.dispatches {
        for (asker, worker) in dispatches {
            open(asker, worker, task.ended);
        }
    } else if task.grandchild {
        open("chat-listener", "mid-chat", true);
        open("mid-chat", "task-chat", task.ended);
    } else {
        open("chat-listener", "task-chat", task.ended);
    }
    // The task made the branch through the route.
    createdbranches::record_via(
        config,
        PROJECT,
        task.pusher,
        &[CreatedBranch {
            tip: "1".repeat(40),
            fast_forward_only: false,
            ..made(task.pushed)
        }],
        task.via,
    )
    .unwrap();
    project.to_owned()
}

#[test]
fn a_chat_may_push_the_branch_a_task_it_dispatched_made_from_the_recorded_tip_and_then_owns_it() {
    purlis_core::unsteered!();
    let (config, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let w = a_world_whose_chat_dispatched_the_task_that_made(
        config.path(),
        project.path(),
        "task/work",
    );
    let (one, two) = ("1".repeat(40), "2".repeat(40));
    assert_eq!(
        push_moving(&w, "task/work", &one, &two, accepted("task/work")),
        200
    );
    // The confirmed push is recorded under the dispatcher: the task owns nothing of it any more.
    assert_eq!(
        createdbranches::owner_of(config.path(), HOST, REPO_ID, "task/work"),
        Some((PROJECT.to_owned(), "chat-listener".to_owned(), two.clone()))
    );
    let task_may = createdbranches::tip_for(
        config.path(),
        PROJECT,
        "task-chat",
        HOST,
        REPO_ID,
        "task/work",
        &|_| false,
    );
    assert_eq!(
        task_may, None,
        "a task does not move what its dispatcher took up"
    );
    // And the dispatcher goes on from the new tip.
    assert_eq!(
        push_moving(
            &w,
            "task/work",
            &two,
            &"3".repeat(40),
            accepted("task/work")
        ),
        200
    );
}

#[test]
fn a_chat_may_not_push_a_tasks_branch_from_a_stale_tip_or_a_branch_of_an_undispatched_chat() {
    purlis_core::unsteered!();
    let (config, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let w = a_world_whose_chat_dispatched_the_task_that_made(
        config.path(),
        project.path(),
        "task/work",
    );
    // A stale tip: the task's recorded tip is `1…`, the chat names another.
    let requests = w.fake.requests().len();
    assert_eq!(
        push_moving(
            &w,
            "task/work",
            &"9".repeat(40),
            &"2".repeat(40),
            accepted("task/work")
        ),
        REFUSED
    );
    // A branch whose owner no dispatch record ties to the chat.
    createdbranches::record(
        config.path(),
        PROJECT,
        "stranger",
        &[CreatedBranch {
            tip: "5".repeat(40),
            fast_forward_only: false,
            ..made("task/theirs")
        }],
    )
    .unwrap();
    assert_eq!(
        push_moving(
            &w,
            "task/theirs",
            &"5".repeat(40),
            &"6".repeat(40),
            accepted("task/theirs")
        ),
        REFUSED
    );
    assert_eq!(w.fake.requests().len(), requests, "never sent");
}

#[test]
fn a_task_does_not_move_the_branch_of_the_chat_that_dispatched_it() {
    purlis_core::unsteered!();
    let (config, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let _w = a_world_whose_chat_dispatched_the_task_that_made(
        config.path(),
        project.path(),
        "task/work",
    );
    // The dispatcher's own branch, as the task would see it: the link runs one way.
    createdbranches::record(
        config.path(),
        PROJECT,
        "chat-listener",
        &[CreatedBranch {
            tip: "7".repeat(40),
            fast_forward_only: false,
            ..made("asker/own")
        }],
    )
    .unwrap();
    let records =
        purlis_core::dispatchrecord::list(&std::fs::canonicalize(project.path()).unwrap());
    let tip = createdbranches::tip_for(
        config.path(),
        PROJECT,
        "task-chat",
        HOST,
        REPO_ID,
        "asker/own",
        &|owner| {
            purlis_core::dispatchrecord::ended_child_branch(
                &records,
                "task-chat",
                owner,
                "asker/own",
            )
        },
    );
    assert_eq!(tip, None);
}

#[test]
fn a_push_to_a_branch_the_chat_created_on_a_gitlab_project_is_recorded_under_the_project_id_and_a_second_is_let_through()
 {
    purlis_core::unsteered!();
    let config = tempfile::tempdir().unwrap();
    let w = World::recording_to(config.path().to_owned());
    let (one, two) = ("1".repeat(40), "2".repeat(40));
    let push = |old: &str, new: &str| {
        let reply = push_reply_to(
            &w,
            ("gitlab.com", 443),
            "group/proj",
            "mine",
            old,
            new,
            accepted("mine"),
        );
        assert!(
            !refused_in_gits_words(&reply, "mine"),
            "refused: {}",
            reply.text()
        );
        reply.status
    };
    assert_eq!(push(&"0".repeat(40), &one), 200);

    // `group/proj` is project 42 on gitlab.com: the line names that id, and the chat owns it there.
    let text = std::fs::read_to_string(createdbranches::file_in(config.path())).unwrap();
    let line: serde_json::Value = serde_json::from_str(text.lines().next().unwrap()).unwrap();
    assert_eq!(line["host"], "gitlab.com");
    assert_eq!(line["repo_id"], 42);
    assert_eq!(line["project_id"], PROJECT);
    assert_eq!(line["tip"], one);
    let gitlab_tip = || {
        createdbranches::tip_of(
            config.path(),
            PROJECT,
            "chat-listener",
            "gitlab.com",
            42,
            "mine",
        )
    };
    assert_eq!(gitlab_tip(), Some(one.clone()));
    // Not on the GitHub repo that has the same chat and project.
    assert!(own(config.path(), "chat-listener").is_empty());

    // A second push, from the tip the first made, is let through and moves the tip.
    assert_eq!(push(&one, &two), 200);
    assert_eq!(gitlab_tip(), Some(two));
}

/// What git is told when a push of a branch the chat did not make is refused (`gitsay.rs`).
const NOT_YOUR_BRANCH_REASON: &str = "purlis: this branch is not one this chat made, and no ask was raised to let it push (it is protected or unlisted, the chat is closed, or the policy does not ask); ask the person to push it";

#[test]
fn a_refused_push_to_a_gitlab_remote_says_why_in_gits_words_on_gitlab_com_and_a_self_hosted_port() {
    purlis_core::unsteered!();
    use purlis_core::forge::proxy::{AllowedRepo, ForgeRepoId, Kind};
    let repos = vec![
        AllowedRepo::new(Kind::GitLab, "gitlab.com", 443, "group/proj", "main")
            .unwrap()
            .with_forge_id(ForgeRepoId::for_a_test(42)),
        AllowedRepo::new(Kind::GitLab, "git.corp.example", 8443, "team/tool", "main")
            .unwrap()
            .with_forge_id(ForgeRepoId::for_a_test(7)),
    ];
    for (host, port, repo) in [
        ("gitlab.com", 443, "group/proj"),
        ("git.corp.example", 8443, "team/tool"),
    ] {
        let config = tempfile::tempdir().unwrap();
        let w = World::recording_repos(repos.clone(), config.path().to_owned());
        // A branch no record says the chat made: an update of it is refused, in git's words.
        let reply = push_reply_to(
            &w,
            (host, port),
            repo,
            "theirs",
            &"3".repeat(40),
            &"4".repeat(40),
            accepted("theirs"),
        );
        let text = reply.text();
        assert_eq!(reply.status, 200, "{host}:{port}: {text}");
        assert!(
            text.contains(&format!("ng refs/heads/theirs {NOT_YOUR_BRANCH_REASON}\n")),
            "{host}:{port}: {text}"
        );
        assert!(w.fake.requests().is_empty(), "{host}:{port}: never sent");
    }
}

/// A push by the chat of `branch` from the task's tip `1…`, to `2…`, and what the route said.
fn the_chat_pushes(w: &World, branch: &str) -> u16 {
    push_moving(
        w,
        branch,
        &"1".repeat(40),
        &"2".repeat(40),
        accepted(branch),
    )
}

#[test]
fn a_parent_is_refused_the_branch_of_a_task_that_fails_any_one_condition_of_lineage() {
    purlis_core::unsteered!();
    let cases: [(&str, Task); 7] = [
        (
            "a running child",
            Task {
                ended: false,
                ..Task::good("task/work")
            },
        ),
        (
            "another persona",
            Task {
                other_persona: true,
                ..Task::good("task/work")
            },
        ),
        (
            "another workspace",
            Task {
                other_workspace: true,
                ..Task::good("task/work")
            },
        ),
        (
            "a grandchild",
            Task {
                grandchild: true,
                ..Task::good("task/work")
            },
        ),
        (
            "a branch other than the cut one",
            Task {
                cut: "task/cut",
                pushed: "task/work",
                ..Task::good("task/work")
            },
        ),
        (
            "an owner line the person's Allow wrote",
            Task {
                via: Some(createdbranches::Via::Allow),
                ..Task::good("task/work")
            },
        ),
        (
            "an owner line that says nothing of how it was written",
            Task {
                via: None,
                ..Task::good("task/work")
            },
        ),
    ];
    for (why, task) in &cases {
        let (config, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let w = a_world_with(config.path(), project.path(), task);
        let requests = w.fake.requests().len();
        assert_eq!(the_chat_pushes(&w, "task/work"), REFUSED, "{why}");
        assert_eq!(w.fake.requests().len(), requests, "{why}: never sent");
        // The task's own line is still the last: nothing was recorded for the parent.
        assert_eq!(
            createdbranches::owner_of(config.path(), HOST, REPO_ID, "task/work").map(|o| o.1),
            Some("task-chat".to_owned()),
            "{why}"
        );
    }
}

/// What a project commits to protect its integration branches: exact names.
const PROTECTING: &str = "[risk]\nprotected_branches = [\"m75-policy\", \"phase-1-proven\"]\n";

#[test]
fn a_task_branch_shaped_like_a_slice_is_taken_up_whether_or_not_the_project_protects_its_milestones()
 {
    purlis_core::unsteered!();
    for branch in [
        "m75-20-grants-and-nevers-7029-me7gkfx1",
        "phase-1-proven-prs-take-the-new-base-d0d8j23f",
        "m76-3-foo",
    ] {
        for committed in [None, Some(PROTECTING)] {
            let (config, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
            if let Some(text) = committed {
                std::fs::write(project.path().join("charter.toml"), text).unwrap();
            }
            let w = a_world_whose_chat_dispatched_the_task_that_made(
                config.path(),
                project.path(),
                branch,
            );
            assert_eq!(the_chat_pushes(&w, branch), 200, "{branch} {committed:?}");
        }
    }
}

#[test]
fn a_project_that_denies_lineage_refuses_a_parent_the_branch_and_one_that_says_nothing_allows_it() {
    purlis_core::unsteered!();
    for (policy, status) in [
        (None, 200),
        (Some("[policy]\nlineage = \"allow\"\n"), 200),
        (Some("[policy]\nguards.forge = \"off\"\n"), 200),
        (Some("[policy]\nlineage = \"deny\"\n"), REFUSED),
        (
            Some("[policy]\nlineage = \"deny\"\nguards.forge = \"off\"\n"),
            REFUSED,
        ),
    ] {
        let (config, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        if let Some(text) = policy {
            std::fs::write(project.path().join("charter.toml"), text).unwrap();
        }
        let w = a_world_whose_chat_dispatched_the_task_that_made(
            config.path(),
            project.path(),
            "task/work",
        );
        assert_eq!(the_chat_pushes(&w, "task/work"), status, "{policy:?}");
        if status == REFUSED {
            assert!(w.fake.requests().is_empty(), "{policy:?}: never sent");
        }
    }
}

#[test]
fn a_branch_the_person_allowed_is_no_lineage_after_the_child_pushes_it_again_through_the_route() {
    purlis_core::unsteered!();
    let (config, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let w = a_world_with(
        config.path(),
        project.path(),
        &Task {
            via: Some(createdbranches::Via::Allow),
            ..Task::good("task/work")
        },
    );
    // The child's next push, confirmed by the forge through the route, as `record_created` writes it.
    createdbranches::record_via(
        config.path(),
        PROJECT,
        "task-chat",
        &[CreatedBranch {
            tip: "2".repeat(40),
            fast_forward_only: false,
            ..made("task/work")
        }],
        Some(createdbranches::Via::Route),
    )
    .unwrap();
    // The child has ended (the world's task did), and the parent, from the child's new tip, is
    // still refused.
    assert_eq!(
        push_moving(
            &w,
            "task/work",
            &"2".repeat(40),
            &"3".repeat(40),
            accepted("task/work")
        ),
        REFUSED
    );
    assert!(w.fake.requests().is_empty(), "never sent");
    assert_eq!(
        createdbranches::owner_of(config.path(), HOST, REPO_ID, "task/work").map(|o| o.1),
        Some("task-chat".to_owned())
    );
}

#[test]
fn a_protected_or_integration_branch_is_refused_even_where_lineage_would_allow_it() {
    purlis_core::unsteered!();
    for branch in [
        "main",
        "release/1.0",
        "phase-1-proven",
        "integration/policy",
        "m75-policy",
    ] {
        let (config, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        // The project names its integration branches itself, exactly.
        std::fs::write(project.path().join("charter.toml"), PROTECTING).unwrap();
        let w = a_world_with(
            config.path(),
            project.path(),
            &Task {
                protecting: &["m75-policy", "phase-1-proven"],
                ..Task::good(branch)
            },
        );
        // The record would let the parent have it...
        let records =
            purlis_core::dispatchrecord::list(&std::fs::canonicalize(project.path()).unwrap());
        assert!(
            purlis_core::dispatchrecord::ended_child_branch(
                &records,
                "chat-listener",
                "task-chat",
                branch
            ),
            "{branch}"
        );
        // ...and the route never reaches an owner for a branch it protects.
        assert_eq!(the_chat_pushes(&w, branch), REFUSED, "{branch}");
        assert!(w.fake.requests().is_empty(), "{branch}: never sent");
    }
}

#[test]
fn lineage_never_reaches_a_delete() {
    purlis_core::unsteered!();
    let (config, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let w = a_world_whose_chat_dispatched_the_task_that_made(
        config.path(),
        project.path(),
        "task/work",
    );
    // The same branch, from the same tip, as a delete (the new id is all zeros).
    assert_eq!(
        push_moving(
            &w,
            "task/work",
            &"1".repeat(40),
            &"0".repeat(40),
            accepted("task/work")
        ),
        REFUSED
    );
    assert!(w.fake.requests().is_empty(), "never sent");
    // An update of it is what lineage lets through, so the refusal was the delete's.
    assert_eq!(the_chat_pushes(&w, "task/work"), 200);
}

// ---- a merge of a head, by lineage (#7848, the person's ruling of 2026-12-05; #10651) ----

/// Pull request 1 of `acme/app` (GitHub's node `PR_1`) is from `branch` at the task's recorded
/// tip, in a repo whose forge deletes a head once merged, or keeps it.
struct OneHead {
    branch: &'static str,
    deletes: bool,
}

impl purlis_core::forge::proxy::ObjectRepo for OneHead {
    fn repo_of(
        &self,
        _: purlis_core::forge::proxy::Kind,
        _: &str,
        _: u16,
        id: &str,
    ) -> Option<purlis_core::forge::proxy::Node> {
        (id == "PR_1").then(|| purlis_core::forge::proxy::Node::new("acme/app", "PullRequest"))
    }

    fn pull_head(
        &self,
        _: purlis_core::forge::proxy::Kind,
        _: &str,
        _: u16,
        pull: purlis_core::forge::proxy::PullRef<'_>,
    ) -> Option<purlis_core::forge::proxy::PullHead> {
        use purlis_core::forge::proxy::PullRef;
        if !matches!(
            pull,
            PullRef::Number {
                repo: "acme/app",
                number: 1,
            } | PullRef::Node("PR_1")
        ) {
            return None;
        }
        Some(purlis_core::forge::proxy::PullHead {
            repo: "acme/app".to_owned(),
            branch: self.branch.to_owned(),
            oid: "1".repeat(40),
            deletes_on_merge: Some(self.deletes),
            number: Some(1),
            base_ref: Some("main".to_owned()),
        })
    }
}

/// How the chat in [`World`] merges pull request 1.
#[derive(Debug, Clone, Copy)]
enum MergeBy {
    /// REST's `PUT …/pulls/1/merge`.
    Rest,
    /// GraphQL's `enqueuePullRequest`, into the repo's merge queue.
    Enqueue,
}

/// The chat in [`World`] merges pull request 1 by REST, pinned to its head, under
/// `guards.merge` = `log` with `task`'s dispatch records: whether the route carries it.
fn merge_is_carried(task: &Task) -> bool {
    merge_by_is_carried(task, MergeBy::Rest)
}

/// [`merge_is_carried`], the merge made `by`.
fn merge_by_is_carried(task: &Task, by: MergeBy) -> bool {
    merge_under_is_carried(task, by, None)
}

/// [`merge_by_is_carried`], in a project whose settings are `policy`: the same whether the forge
/// deletes the head once merged or keeps it (#10651).
fn merge_under_is_carried(task: &Task, by: MergeBy, policy: Option<&str>) -> bool {
    let [deleted, kept] = [true, false].map(|deletes| merge_is_sent(task, by, policy, deletes));
    assert_eq!(
        kept, deleted,
        "a kept head is held to what a deleted one is, {by:?}"
    );
    deleted
}

/// Whether the route sends the merge [`merge_under_is_carried`] asks about to a forge that
/// `deletes` the head once merged.
fn merge_is_sent(task: &Task, by: MergeBy, policy: Option<&str>, deletes: bool) -> bool {
    use purlis_core::forge::proxy::{Inbound, Outcome, RequestHead};
    let (config, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    if let Some(text) = policy {
        std::fs::write(project.path().join("charter.toml"), text).unwrap();
    }
    let project = seed(config.path(), project.path(), task);
    let w = World::merging_with_dispatches(
        config.path().to_owned(),
        project,
        Box::new(OneHead {
            branch: task.pushed,
            deletes,
        }),
    );
    let tip = "1".repeat(40);
    let (head, body) = match by {
        MergeBy::Rest => (
            RequestHead::new(
                "PUT",
                "api.github.com",
                443,
                "/repos/acme/app/pulls/1/merge",
            ),
            format!(r#"{{"sha":"{tip}"}}"#),
        ),
        MergeBy::Enqueue => (
            RequestHead::new("POST", "api.github.com", 443, "/graphql"),
            serde_json::json!({
                "query": format!(
                    "mutation{{ enqueuePullRequest(input:{{pullRequestId:\"PR_1\", expectedHeadOid:\"{tip}\"}}){{ clientMutationId }} }}"
                ),
            })
            .to_string(),
        ),
    };
    let headers = vec![
        (
            "Authorization".to_owned(),
            format!("Bearer {}", w.sentinel.expose()),
        ),
        ("Content-Type".to_owned(), "application/json".to_owned()),
    ];
    let out = w.proxy.handle(
        &w.chat,
        &Inbound {
            head: &head,
            headers: &headers,
            body: body.as_bytes(),
        },
    );
    matches!(out, Outcome::Forward(_))
}

#[test]
fn a_chat_merges_the_head_of_a_task_it_dispatched_though_the_merge_deletes_it() {
    purlis_core::unsteered!();
    for by in [MergeBy::Rest, MergeBy::Enqueue] {
        assert!(merge_by_is_carried(&Task::good("task/work"), by), "{by:?}");
    }
}

/// The person's ruling of 2026-12-25 (#9745): the direct parent merges, or enqueues, the head its
/// still running task pushed. **The merge alone**: its push to that branch is refused as it was.
#[test]
fn a_chat_merges_the_head_of_its_running_task_and_still_cannot_push_to_it() {
    purlis_core::unsteered!();
    let running = Task {
        ended: false,
        ..Task::good("task/work")
    };
    for by in [MergeBy::Rest, MergeBy::Enqueue] {
        assert!(merge_by_is_carried(&running, by), "{by:?}");
    }
    let (config, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let w = a_world_with(config.path(), project.path(), &running);
    assert_eq!(the_chat_pushes(&w, "task/work"), REFUSED);
    assert!(w.fake.requests().is_empty(), "never sent");
}

#[test]
fn a_project_that_denies_lineage_holds_a_merge_of_a_running_tasks_head() {
    purlis_core::unsteered!();
    let running = Task {
        ended: false,
        ..Task::good("task/work")
    };
    for (policy, carried) in [
        ("[policy]\nlineage = \"allow\"\n", true),
        ("[policy]\nlineage = \"deny\"\n", false),
    ] {
        for by in [MergeBy::Rest, MergeBy::Enqueue] {
            assert_eq!(
                merge_under_is_carried(&running, by, Some(policy)),
                carried,
                "{policy} {by:?}"
            );
        }
    }
}

/// A running task counts for its direct parent alone, and only by the rules an ended one does.
#[test]
fn a_merge_of_a_running_tasks_head_that_breaks_any_rule_of_lineage_is_held() {
    purlis_core::unsteered!();
    let running = || Task {
        ended: false,
        ..Task::good("task/work")
    };
    let cases = [
        (
            "a grandchild's",
            Task {
                grandchild: true,
                ..running()
            },
        ),
        (
            "a sibling's",
            Task {
                dispatches: Some(&[("boss", "chat-listener"), ("boss", "task-chat")]),
                ..running()
            },
        ),
        (
            "its parent's",
            Task {
                dispatches: Some(&[("task-chat", "chat-listener")]),
                ..running()
            },
        ),
        (
            "another persona's",
            Task {
                other_persona: true,
                ..running()
            },
        ),
        (
            "another workspace's",
            Task {
                other_workspace: true,
                ..running()
            },
        ),
        (
            "a branch other than the one cut for it",
            Task {
                cut: "task/cut",
                ..running()
            },
        ),
        (
            "one it has by the person's Allow",
            Task {
                via: Some(createdbranches::Via::Allow),
                ..running()
            },
        ),
        (
            "one recorded before lines said how",
            Task {
                via: None,
                ..running()
            },
        ),
        (
            "one the person dispatched from the chat's tab",
            Task {
                by_person: true,
                ..running()
            },
        ),
        (
            "one another chat dispatched too",
            Task {
                dispatches: Some(&[("chat-listener", "task-chat"), ("boss", "task-chat")]),
                ..running()
            },
        ),
        (
            "a protected branch",
            Task {
                ended: false,
                ..Task::good("release/1.0")
            },
        ),
    ];
    for (why, task) in &cases {
        for by in [MergeBy::Rest, MergeBy::Enqueue] {
            assert!(!merge_by_is_carried(task, by), "{why}, {by:?}");
        }
    }
}

#[test]
fn an_enqueue_that_deletes_the_head_of_a_grandchild_is_held() {
    purlis_core::unsteered!();
    let task = Task {
        grandchild: true,
        ..Task::good("task/work")
    };
    assert!(!merge_by_is_carried(&task, MergeBy::Enqueue));
}

#[test]
fn a_merge_that_deletes_the_head_of_a_sibling_an_unrelated_chat_or_its_parent_is_held() {
    purlis_core::unsteered!();
    let cases: [(&str, Task); 5] = [
        (
            "a sibling's: the chat and the task were both asked for by another chat",
            Task {
                dispatches: Some(&[("boss", "chat-listener"), ("boss", "task-chat")]),
                ..Task::good("task/work")
            },
        ),
        (
            "an unrelated chat's: no dispatch links them",
            Task {
                dispatches: Some(&[]),
                ..Task::good("task/work")
            },
        ),
        (
            "its parent's: a task never takes up a branch of the chat that asked for it",
            Task {
                dispatches: Some(&[("task-chat", "chat-listener")]),
                ..Task::good("task/work")
            },
        ),
        (
            "a grandchild's",
            Task {
                grandchild: true,
                ..Task::good("task/work")
            },
        ),
        (
            "a branch other than the one cut for the task",
            Task {
                cut: "task/cut",
                ..Task::good("task/work")
            },
        ),
    ];
    for (why, task) in &cases {
        assert!(!merge_is_carried(task), "{why}");
    }
}

/// The ruling on B-01a: a task the person dispatched from the chat's tab is not that chat's, to
/// merge or to take up once it has ended.
#[test]
fn a_task_the_person_dispatched_is_not_the_chats_to_merge_or_to_take_up() {
    purlis_core::unsteered!();
    let task = Task {
        by_person: true,
        ..Task::good("task/work")
    };
    for by in [MergeBy::Rest, MergeBy::Enqueue] {
        assert!(!merge_by_is_carried(&task, by), "{by:?}");
    }
    let (config, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let w = a_world_with(config.path(), project.path(), &task);
    assert_eq!(the_chat_pushes(&w, "task/work"), REFUSED);
    assert!(w.fake.requests().is_empty(), "never sent");
}

/// `lineage = "deny"` leaves a chat its own heads and no other (R-046), a head its ended task
/// pushed included.
#[test]
fn a_project_that_denies_lineage_carries_a_merge_of_the_chats_own_head_and_of_no_task() {
    purlis_core::unsteered!();
    let deny = Some("[policy]\nlineage = \"deny\"\n");
    for by in [MergeBy::Rest, MergeBy::Enqueue] {
        for ended in [true, false] {
            let below = Task {
                ended,
                ..Task::good("task/work")
            };
            assert!(!merge_under_is_carried(&below, by, deny), "{by:?} {ended}");
        }
        let own = Task {
            pusher: "chat-listener",
            ..Task::good("task/work")
        };
        assert!(merge_under_is_carried(&own, by, deny), "its own, {by:?}");
    }
}
