// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! #10662: the forge's first answer to a merge carried without the person is read on its way to
//! the chat, and what it came to is a second line of the chat's enforcement log.

use std::io::{Cursor, Read, Write};
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use purlis_core::enforcement::{self, CarriedMerge, Mode};
use purlis_core::forge::createdbranches::{AtMerge, OwnedTip, Standing};
use purlis_core::forge::mergeending::MergeEnding;
use purlis_core::forge::mergestance::{ChatFloors, MergeTeller, PolicyMergeStance, Unlisted};
use purlis_core::forge::proxy::listener::{
    ChatCa, Upstream, UpstreamError, UpstreamRequest, UpstreamResponse, serve_plain,
};
use purlis_core::forge::proxy::{
    Credential, CredentialError, CredentialRefused, CredentialRequest, CredentialSource, Kind,
    Node, ObjectRepo, PullHead, PullRef, TokenKind,
};
use purlis_core::secrets::keyring::Secret;
use serde_json::{Value, json};

use crate::support::forge_listener::{Answer, REAL, World, plain, tls};

const CHAT: &str = "chat-listener";
const HEAD: &str = "1111111111111111111111111111111111111111";

/// Every pull request is request 1 of its repo, from the chat's own branch at [`HEAD`], and
/// request 2 from when it is `renumbered`.
#[derive(Default)]
struct Heads {
    renumbered: Arc<AtomicBool>,
}

impl ObjectRepo for Heads {
    fn repo_of(&self, _: Kind, _: &str, _: u16, _: &str) -> Option<Node> {
        Some(Node::new("acme/app", "PullRequest"))
    }

    fn pull_head(&self, kind: Kind, _: &str, _: u16, _: PullRef<'_>) -> Option<PullHead> {
        let repo = match kind {
            Kind::GitHub => "acme/app",
            Kind::GitLab => "group/proj",
        };
        Some(PullHead {
            repo: repo.to_owned(),
            branch: "topic".to_owned(),
            oid: HEAD.to_owned(),
            deletes_on_merge: Some(false),
            number: Some(1 + u64::from(self.renumbered.load(Ordering::SeqCst))),
            base_ref: Some("main".to_owned()),
        })
    }
}

/// The person's credential: [`REAL`], and after a `401` another one where it `renews`, which
/// `renewed` is told.
struct SignIn {
    renews: bool,
    renewed: Arc<AtomicBool>,
    now: Mutex<&'static str>,
}

impl CredentialSource for SignIn {
    fn credential_for(&self, _: &CredentialRequest) -> Result<Credential, CredentialError> {
        Ok(Credential {
            token_kind: TokenKind::Oauth,
            secret: Secret::new((*self.now.lock().unwrap()).to_owned()),
            account: None,
        })
    }

    fn refused(&self, _: &CredentialRequest, _: &[u8]) -> CredentialRefused {
        if !self.renews {
            return CredentialRefused::RetryIn(Duration::from_secs(60));
        }
        *self.now.lock().unwrap() = "NEWforgeTOKEN-a913";
        self.renewed.store(true, Ordering::SeqCst);
        CredentialRefused::Renewed
    }
}

/// Someone to tell of every merge, who keeps how each ended, and what the list of queued requests
/// was told: `None` for one about to be sent, and how the forge answered it.
#[derive(Default)]
struct Told(Mutex<Vec<MergeEnding>>, Mutex<Vec<Option<MergeEnding>>>);

impl MergeTeller for Told {
    fn can_tell(&self) -> bool {
        true
    }

    fn tell(&self, _: &str, _: &CarriedMerge<'_>, ending: &MergeEnding) -> bool {
        self.0.lock().unwrap().push(ending.clone());
        true
    }

    fn will_queue(&self, _: &str, _: &CarriedMerge<'_>) -> Result<(), Unlisted> {
        self.1.lock().unwrap().push(None);
        Ok(())
    }

    fn queue_answered(&self, _: &str, _: &CarriedMerge<'_>, ending: &MergeEnding) {
        self.1.lock().unwrap().push(Some(ending.clone()));
    }
}

/// A chat whose merges are carried, its log kept in the project at `root`.
fn carrying(root: &Path, renews: bool) -> World {
    carrying_and_telling(root, renews, Arc::default(), false)
}

/// [`carrying`], each merge told to `told`, and its request another one once the credential is
/// renewed where it `renumbers`.
fn carrying_and_telling(root: &Path, renews: bool, told: Arc<Told>, renumbers: bool) -> World {
    let renewed = Arc::new(AtomicBool::new(false));
    let heads = Heads {
        renumbered: if renumbers {
            Arc::clone(&renewed)
        } else {
            Arc::default()
        },
    };
    let head = Arc::new(OnceLock::new());
    head.set(HEAD.to_owned()).expect("set once");
    World::carrying(
        Box::new(SignIn {
            renews,
            renewed,
            now: Mutex::new(REAL),
        }),
        Box::new(heads),
        Arc::new(PolicyMergeStance::reading_into(
            root,
            &ChatFloors {
                teller: told,
                ..ChatFloors::fixed(None)
            },
            || Mode::Off,
        )),
        head,
    )
}

/// The merge of request 1 as `gh api` sends it.
fn rest_merge(world: &World) -> Vec<u8> {
    let body = json!({ "sha": HEAD }).to_string();
    asked(world, "PUT", "/repos/acme/app/pulls/1/merge", &body)
}

/// `mutation` of request 1, its answer named `did`, as `gh api graphql` sends it.
fn graphql(world: &World, mutation: &str) -> Vec<u8> {
    let query = format!(
        "mutation{{did:{mutation}(input:{{pullRequestId:\"PR_1\",expectedHeadOid:\"{HEAD}\"}})\
         {{clientMutationId}}}}"
    );
    let body = json!({ "query": query }).to_string();
    asked(world, "POST", "/graphql", &body)
}

fn asked(world: &World, method: &str, path: &str, body: &str) -> Vec<u8> {
    format!(
        "{method} {path} HTTP/1.1\r\nHost: api.github.com\r\nAuthorization: token {}\r\n\
         Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        world.sentinel.expose(),
        body.len()
    )
    .into_bytes()
}

/// The chat's log as it stands on the disk, a line each.
fn log(root: &Path) -> Vec<Value> {
    let path = enforcement::log_file(root, CHAT).expect("a log file");
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .map(|line| serde_json::from_str(line).expect("a line of JSON"))
        .collect()
}

/// What became of the one merge the log holds: its first line says nothing of it, and a second of
/// the same request and head says this.
fn ending(root: &Path) -> String {
    let lines = log(root);
    assert_eq!(lines.len(), 2, "a line and its ending: {lines:?}");
    assert_eq!(lines[0].get("ending"), None, "{lines:?}");
    for field in ["rule", "family", "chat", "host", "request", "head"] {
        assert_eq!(lines[0][field], lines[1][field], "{field}: {lines:?}");
    }
    lines[1]["ending"].as_str().expect("its ending").to_owned()
}

/// The forge's answers to a merge, each with what the log then says of it.
#[test]
fn what_the_forge_answers_a_carried_merge_is_its_ending_line() {
    purlis_core::unsteered!();
    let merged = r#"{"sha":"2","merged":true,"message":"Pull Request successfully merged"}"#;
    let refused = |status: u16, said: &str| {
        Answer::ok(&json!({ "message": said }).to_string()).status(status)
    };
    let modified = "Head branch was modified. Review and try the merge again.";
    let failed = json!({
        "data": { "did": null },
        "errors": [{ "type": "UNPROCESSABLE", "message": "Pull request is in clean status" }],
    });
    let did = r#"{"data":{"did":{"clientMutationId":null}}}"#;
    type Sent = fn(&World) -> Vec<u8>;
    let merges: Sent = |world| graphql(world, "mergePullRequest");
    let queues: Sent = |world| graphql(world, "enqueuePullRequest");
    let cases: [(&str, Sent, Answer, &str); 11] = [
        ("merged", rest_merge, Answer::ok(merged), "merged"),
        ("merged by GraphQL", merges, Answer::ok(did), "merged"),
        ("queued", queues, Answer::ok(did), "queued"),
        (
            "a 409",
            rest_merge,
            refused(409, modified),
            "refused Head branch was modified. Review and try the merge again.",
        ),
        (
            "a 422",
            rest_merge,
            refused(422, "Not\nready `now`"),
            "refused Not⟦U+000A⟧ready 'now'",
        ),
        (
            "a refusal that names an address",
            rest_merge,
            refused(405, "See https://example.com/x"),
            "refused HTTP 405",
        ),
        (
            "a refusal in no words",
            rest_merge,
            Answer::ok("<html>").status(403),
            "refused HTTP 403",
        ),
        (
            "a 200 with errors",
            queues,
            Answer::ok(&failed.to_string()),
            "refused Pull request is in clean status",
        ),
        (
            "a 200 that says nothing of it",
            merges,
            Answer::ok("{}"),
            "no answer",
        ),
        (
            "a 200 that is not JSON",
            rest_merge,
            Answer::ok("<html>"),
            "no answer",
        ),
        // A gateway that gave up says nothing of whether the forge merged.
        (
            "a 502",
            rest_merge,
            refused(502, "Bad gateway"),
            "no answer",
        ),
    ];
    for (what, sent, answer, expected) in cases {
        let root = tempfile::tempdir().expect("a project");
        let world = carrying(root.path(), false);
        let status = answer.status;
        world.fake.answer(answer);
        let reply = plain(&world, &sent(&world));
        assert_eq!(reply.status, status, "{what}: {}", reply.text());
        assert_eq!(ending(root.path()), expected, "{what}");
    }
}

#[test]
fn a_gitlab_merge_ends_by_the_state_the_answer_gives_it() {
    purlis_core::unsteered!();
    for (state, expected) in [("merged", "merged"), ("locked", "no answer")] {
        let root = tempfile::tempdir().expect("a project");
        let world = carrying(root.path(), false);
        world
            .fake
            .answer(Answer::ok(&json!({ "iid": 1, "state": state }).to_string()));
        let body = json!({ "sha": HEAD }).to_string();
        let request = format!(
            "PUT /api/v4/projects/group%2Fproj/merge_requests/1/merge HTTP/1.1\r\n\
             Host: gitlab.com\r\nAuthorization: Bearer {}\r\nContent-Type: application/json\r\n\
             Content-Length: {}\r\n\r\n{body}",
            world.sentinel.expose(),
            body.len()
        );
        let ca = ChatCa::new(&world.proxy.terminable_hosts(&world.chat)).expect("an authority");
        let reply = tls(
            &world,
            &ca,
            "gitlab.com",
            443,
            "gitlab.com",
            request.as_bytes(),
        )
        .expect("a handshake");
        assert_eq!(reply.status, 200, "{}", reply.text());
        assert_eq!(ending(root.path()), expected, "{state}");
    }
}

#[test]
fn a_merge_the_forge_did_not_answer_ends_so_and_the_chat_is_told_to_read_the_request() {
    purlis_core::unsteered!();
    let root = tempfile::tempdir().expect("a project");
    let world = carrying(root.path(), false);
    let reply = plain(&world, &rest_merge(&world));
    assert_eq!(reply.status, 502);
    let said: Value = serde_json::from_slice(&reply.body).expect("JSON");
    assert_eq!(
        said["message"],
        "purlis sent the merge of request 1 of `acme/app` at `111111111111` and the forge did not \
         answer. It may have merged. Read the request before you try again; a second pinned merge \
         of the same head changes nothing."
    );
    assert_eq!(ending(root.path()), "no answer");
}

/// #11202: an enqueue is listed once before it is sent and answered once after, where the forge took
/// it, refused it, did not answer, or answered only once the credential was renewed.
#[test]
fn an_enqueue_is_listed_once_and_answered_once_however_the_forge_answers() {
    purlis_core::unsteered!();
    let did = || Answer::ok(r#"{"data":{"did":{"clientMutationId":null}}}"#);
    let bad = || Answer::ok(r#"{"message":"Bad credentials"}"#).status(401);
    let refused = MergeEnding::refused_with(401);
    for (what, renews, answers, ending) in [
        ("queued", false, vec![did()], MergeEnding::Queued),
        ("no answer", false, vec![], MergeEnding::NoAnswer),
        ("a 401", false, vec![bad()], refused.clone()),
        ("renewed", true, vec![bad(), did()], MergeEnding::Queued),
        ("two 401s", true, vec![bad(), bad()], refused),
    ] {
        let root = tempfile::tempdir().expect("a project");
        let told = Arc::new(Told::default());
        let world = carrying_and_telling(root.path(), renews, Arc::clone(&told), false);
        for answer in answers {
            world.fake.answer(answer);
        }
        plain(&world, &graphql(&world, "enqueuePullRequest"));
        assert_eq!(*told.1.lock().unwrap(), [None, Some(ending)], "{what}");
    }
}

#[test]
fn a_merge_sent_again_after_a_401_has_one_line_and_one_ending() {
    purlis_core::unsteered!();
    let root = tempfile::tempdir().expect("a project");
    let told = Arc::new(Told::default());
    let world = carrying_and_telling(root.path(), true, Arc::clone(&told), false);
    world
        .fake
        .answer(Answer::ok(r#"{"message":"Bad credentials"}"#).status(401));
    world.fake.answer(Answer::ok(r#"{"merged":true}"#));
    let reply = plain(&world, &rest_merge(&world));
    assert_eq!(reply.status, 200, "{}", reply.text());
    assert_eq!(world.fake.requests().len(), 2);
    assert_eq!(ending(root.path()), "merged");
    assert_eq!(*told.0.lock().unwrap(), [MergeEnding::Merged], "told once");
}

/// #10664: a merge sent again with a renewed credential is the one its line names, or is not sent.
#[test]
fn a_merge_that_reads_as_another_after_a_401_is_not_sent_again() {
    purlis_core::unsteered!();
    let root = tempfile::tempdir().expect("a project");
    let told = Arc::new(Told::default());
    let world = carrying_and_telling(root.path(), true, Arc::clone(&told), true);
    world
        .fake
        .answer(Answer::ok(r#"{"message":"Bad credentials"}"#).status(401));
    world.fake.answer(Answer::ok(r#"{"merged":true}"#));
    let reply = plain(&world, &rest_merge(&world));
    assert_eq!(reply.status, 503, "{}", reply.text());
    assert_eq!(world.fake.requests().len(), 1);
    assert_eq!(ending(root.path()), "refused HTTP 401");
    assert_eq!(told.0.lock().unwrap().len(), 1, "told once");
}

/// A forge that says it merged, and is gone in the middle of saying so.
struct CutShort;

impl Upstream for CutShort {
    fn send(&self, _: UpstreamRequest) -> Result<UpstreamResponse, UpstreamError> {
        struct Reset;
        impl Read for Reset {
            fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
                Err(std::io::ErrorKind::ConnectionReset.into())
            }
        }
        let begun = Cursor::new(br#"{"merged":tr"#.to_vec());
        Ok(UpstreamResponse {
            status: 200,
            headers: vec![("Content-Type".into(), "application/json".into())],
            body: Box::new(begun.chain(Reset)),
        })
    }
}

/// #10664: an answer that breaks off says nothing of the merge.
#[test]
fn an_answer_that_breaks_off_ends_the_merge_as_no_answer() {
    purlis_core::unsteered!();
    let root = tempfile::tempdir().expect("a project");
    let mut world = carrying(root.path(), false);
    world.wiring.upstream = Arc::new(CutShort);
    serve_plain(&world.wiring, Gone(Cursor::new(rest_merge(&world))));
    assert_eq!(ending(root.path()), "no answer");
}

/// #10660: a merge sent again is judged again, so a vouch that no longer counts by then sends
/// nothing, and the merge the forge refused ends as it was refused.
#[test]
fn a_merge_whose_vouch_no_longer_counts_after_a_401_is_not_sent_again() {
    purlis_core::unsteered!();
    let root = tempfile::tempdir().expect("a project");
    let asked = AtomicUsize::new(0);
    let world = World::carrying_as(
        Box::new(SignIn {
            renews: true,
            renewed: Arc::default(),
            now: Mutex::new(REAL),
        }),
        Box::new(Heads::default()),
        Arc::new(PolicyMergeStance::reading_into(
            root.path(),
            &ChatFloors {
                teller: Arc::new(Told::default()),
                ..ChatFloors::fixed(None)
            },
            || Mode::Off,
        )),
        Arc::new(move |_| {
            let own = Standing::Own(OwnedTip {
                tip: HEAD.to_owned(),
                fast_forward_only: false,
                given: false,
            });
            match asked.fetch_add(1, Ordering::SeqCst) {
                0 => AtMerge::vouched_by(own, "01JB0000000000000000000009"),
                _ => AtMerge::unvouched(own),
            }
        }),
    );
    world
        .fake
        .answer(Answer::ok(r#"{"message":"Bad credentials"}"#).status(401));
    world.fake.answer(Answer::ok(r#"{"merged":true}"#));
    let reply = plain(&world, &rest_merge(&world));
    assert_eq!(reply.status, 403, "{}", reply.text());
    assert!(
        reply.text().contains("has no ready vouch at"),
        "{}",
        reply.text()
    );
    assert_eq!(world.fake.requests().len(), 1, "it was sent once");
    assert_eq!(ending(root.path()), "refused HTTP 401");
}

#[test]
fn a_merge_whose_401_no_renewal_mends_ends_refused() {
    purlis_core::unsteered!();
    for renews in [true, false] {
        let root = tempfile::tempdir().expect("a project");
        let world = carrying(root.path(), renews);
        for _ in 0..2 {
            world
                .fake
                .answer(Answer::ok(r#"{"message":"Bad credentials"}"#).status(401));
        }
        let reply = plain(&world, &rest_merge(&world));
        assert_eq!(reply.status, 503, "{}", reply.text());
        assert_eq!(ending(root.path()), "refused HTTP 401", "renews: {renews}");
    }
}

/// An answer longer than purlis reads of one: it reaches the chat whole, and its merge ends as one
/// with no answer.
#[test]
fn an_answer_too_long_to_read_reaches_the_chat_whole_and_ends_as_no_answer() {
    purlis_core::unsteered!();
    let root = tempfile::tempdir().expect("a project");
    let world = carrying(root.path(), false);
    let long = json!({ "merged": true, "message": "m".repeat(2 << 20) }).to_string();
    world.fake.answer(Answer::ok(&long));
    let reply = plain(&world, &rest_merge(&world));
    assert_eq!(reply.status, 200);
    assert!(reply.text() == long, "{} bytes of it", reply.body.len());
    assert_eq!(ending(root.path()), "no answer");
}

/// A chat that sent its request and is gone before the answer.
struct Gone(Cursor<Vec<u8>>);

impl Read for Gone {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.0.read(buf)
    }
}

impl Write for Gone {
    fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
        Err(std::io::ErrorKind::BrokenPipe.into())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Err(std::io::ErrorKind::BrokenPipe.into())
    }
}

#[test]
fn a_chat_that_hangs_up_before_the_answer_still_has_its_ending_line() {
    purlis_core::unsteered!();
    let root = tempfile::tempdir().expect("a project");
    let world = carrying(root.path(), false);
    world.fake.answer(Answer::ok(r#"{"merged":true}"#));
    serve_plain(&world.wiring, Gone(Cursor::new(rest_merge(&world))));
    assert_eq!(ending(root.path()), "merged");
}

/// A forge that answers a merge once the log at `log` can no longer be written.
struct LogShut {
    log: std::path::PathBuf,
}

impl Upstream for LogShut {
    fn send(&self, _: UpstreamRequest) -> Result<UpstreamResponse, UpstreamError> {
        std::fs::set_permissions(&self.log, std::fs::Permissions::from_mode(0o400))
            .expect("the log is there before the merge is sent");
        Ok(UpstreamResponse {
            status: 200,
            headers: vec![("Content-Type".into(), "application/json".into())],
            body: Box::new(Cursor::new(br#"{"merged":true}"#.to_vec())),
        })
    }
}

#[test]
fn an_ending_that_cannot_be_written_leaves_the_line_open_and_the_chat_answered() {
    purlis_core::unsteered!();
    let root = tempfile::tempdir().expect("a project");
    let mut world = carrying(root.path(), false);
    world.wiring.upstream = Arc::new(LogShut {
        log: enforcement::log_file(root.path(), CHAT).expect("a log file"),
    });
    let reply = plain(&world, &rest_merge(&world));
    assert_eq!(reply.status, 200, "{}", reply.text());
    let lines = log(root.path());
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert_eq!(lines[0].get("ending"), None);
}
