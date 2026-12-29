// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A send that was cut off goes on from what the runner holds of it** (#9353, ADR 0078 as
//! amended 2026-12-16): the partial, `code_resume`, `code_drop` and `wrong_offset`.

use super::*;
use purlis_session_protocol::code::BundleSha256;
use sha2::{Digest, Sha256};

/// A bundle: the runner's binary is a recording, so any bytes are one.
const BUNDLE: &[u8] = b"a bundle of thirty-two bytes....";

const OTHER_REPO: &str = "workspaces/app/api";

fn sha(bytes: &[u8]) -> BundleSha256 {
    BundleSha256(Sha256::digest(bytes).into())
}

/// One send as its client names it, however often it is tried.
#[derive(Clone, Copy)]
struct Named {
    repo: &'static str,
    send_id: SendId,
    bytes: u64,
    sha256: BundleSha256,
    most_bytes: u64,
}

fn named(id: u128) -> Named {
    Named {
        repo: REPO,
        send_id: SendId(id),
        bytes: BUNDLE.len() as u64,
        sha256: sha(BUNDLE),
        most_bytes: 1024,
    }
}

fn take_of(send: Named, transfer: u64, from: Option<u64>) -> session::Command {
    session::Command::TakeCode {
        project: PROJECT.into(),
        repo: send.repo.into(),
        transfer,
        refs: vec![fix()],
        checkout: None,
        moving: false,
        held: Some(session::CodeHeld {
            most_bytes: send.most_bytes,
            within_secs: 60,
            bytes: Some(send.bytes),
            send_id: Some(send.send_id),
            sha256: Some(send.sha256),
            from,
        }),
        waits: true,
        shallow: Vec::new(),
    }
}

impl Window {
    /// One try: `bytes` written on the stream the runner opens, which is then shut.
    async fn tries(
        &mut self,
        send: Named,
        transfer: u64,
        from: Option<u64>,
        bytes: &[u8],
    ) -> Result<Answer, CallError> {
        let asked = self.client.call(take_of(send, transfer, from));
        tokio::pin!(asked);
        tokio::time::timeout(PATIENCE, async {
            tokio::select! {
                answered = &mut asked => return answered,
                mut stream = code_stream(&mut self.streams, transfer) => {
                    let _ = stream.write_all(bytes).await;
                    let _ = stream.shutdown().await;
                }
            }
            asked.await
        })
        .await
        .expect("answered")
    }

    async fn resume(&self, send: Named) -> Result<(u64, BundleSha256), CallError> {
        tokio::time::timeout(PATIENCE, self.client.code_resume(send.send_id))
            .await
            .expect("answered at once")
    }

    async fn drops(&self, send: Named) {
        tokio::time::timeout(PATIENCE, self.client.code_drop(send.send_id))
            .await
            .expect("answered at once")
            .expect("dropped");
    }

    /// Leaves a partial of `held` bytes: a try that ends there.
    async fn leaves(&mut self, send: Named, held: usize) {
        let refusal = refused(self.tries(send, 90, None, &BUNDLE[..held]).await);
        assert_eq!(refusal.code, session::CAME_SHORT, "{refusal:?}");
    }

    async fn holds(&self, send: Named) -> u64 {
        self.resume(send).await.expect("answered").0
    }
}

fn refused(answered: Result<Answer, CallError>) -> Refusal {
    answered
        .expect_err("refused")
        .refusal()
        .expect("the host refused it")
        .clone()
}

fn taken(runner: &Runner) -> Vec<Vec<u8>> {
    runner
        .recorded
        .taken
        .lock()
        .unwrap()
        .iter()
        .filter_map(|take| take.2.clone())
        .collect()
}

fn partials(runner: &Runner) -> PathBuf {
    runner
        .projects
        .parent()
        .unwrap()
        .join("code-store/partials")
}

/// The bytes of every partial on disk.
fn on_disk(runner: &Runner) -> u64 {
    std::fs::read_dir(partials(runner))
        .map(|entries| {
            entries
                .filter_map(|entry| entry.ok()?.metadata().ok())
                .map(|meta| meta.len())
                .sum()
        })
        .unwrap_or(0)
}

async fn until_on_disk(runner: &Runner, bytes: u64) {
    tokio::time::timeout(PATIENCE, async {
        while on_disk(runner) != bytes {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("{bytes} bytes on disk, not {}", on_disk(runner)));
}

/// R-059.
#[tokio::test]
async fn a_take_is_taken_only_when_bytes_and_hash_match() {
    let runner = a_runner();
    let mut window = a_window(&runner).await;

    let another = Named {
        sha256: sha(b"another bundle"),
        ..named(1)
    };
    let refusal = refused(window.tries(another, 1, None, BUNDLE).await);
    assert_eq!(refusal.code, session::CAME_SHORT, "{refusal:?}");
    assert_eq!(window.holds(another).await, 0, "what did not match is gone");

    let refusal = refused(window.tries(named(2), 2, None, &BUNDLE[..31]).await);
    assert_eq!(refusal.code, session::CAME_SHORT, "{refusal:?}");

    let more = [BUNDLE, b"!"].concat();
    let refusal = refused(window.tries(named(3), 3, None, &more).await);
    assert_eq!(refusal.code, session::CAME_SHORT, "{refusal:?}");
    assert!(taken(&runner).is_empty());

    window
        .tries(named(4), 4, None, BUNDLE)
        .await
        .expect("taken");
    assert_eq!(taken(&runner), vec![BUNDLE.to_vec()]);
}

/// R-060.
#[tokio::test]
async fn code_resume_answers_bytes_and_prefix_hash_under_the_order() {
    let runner = a_runner();
    let mut window = a_window(&runner).await;
    let other = a_window(&runner).await;
    let send = named(1);

    // An id it does not hold is no refusal.
    assert_eq!(window.resume(send).await.unwrap(), (0, sha(b"")));

    // A stream still open for the id is ended first.
    {
        let asked = window.client.call(take_of(send, 1, None));
        tokio::pin!(asked);
        let mut stream = tokio::select! {
            answered = &mut asked => panic!("answered before its bytes: {answered:?}"),
            stream = code_stream(&mut window.streams, 1) => stream,
        };
        stream.write_all(&BUNDLE[..12]).await.unwrap();
        stream.flush().await.unwrap();
        until_on_disk(&runner, 12).await;

        assert_eq!(other.resume(send).await.unwrap(), (12, sha(&BUNDLE[..12])));
        let ended = tokio::time::timeout(PATIENCE, asked)
            .await
            .expect("the open send was ended");
        assert_eq!(refused(ended).code, session::CAME_SHORT);
    }

    // The rest, from there.
    window
        .tries(send, 2, Some(12), &BUNDLE[12..])
        .await
        .expect("taken");
    assert_eq!(taken(&runner), vec![BUNDLE.to_vec()]);

    // While a take of that repository runs, it is `busy`, as `heads_held` is.
    let mut held = a_window(&runner).await;
    held.leaves(named(2), 4).await;
    runner.recorded.gate.shut();
    let running = a_window(&runner).await.has_sent(3, WAITS).await;
    runner.recorded.gate.until_begun(2).await;
    let refusal = window.resume(named(2)).await.expect_err("busy");
    assert_eq!(refusal.refusal().unwrap().code, session::BUSY);
    runner.recorded.gate.open();
    answered(running).await.expect("landed");
    assert_eq!(window.holds(named(2)).await, 4);
}

/// R-061.
#[tokio::test]
async fn a_take_from_the_wrong_offset_is_refused_wrong_offset() {
    let runner = a_runner();
    let mut window = a_window(&runner).await;
    window.leaves(named(1), 10).await;

    for from in [0, 9, 11, 32] {
        let refusal = refused(window.tries(named(1), 1, Some(from), BUNDLE).await);
        assert_eq!(refusal.code, session::WRONG_OFFSET, "{refusal:?}");
        assert_eq!(refusal.data().bytes_held, Some(10), "{refusal:?}");
    }
    // Refused before a byte is asked for, and what is held stands.
    assert!(taken(&runner).is_empty());
    assert_eq!(window.holds(named(1)).await, 10);
}

/// R-061: and an id it does not hold holds nothing.
#[tokio::test]
async fn a_resume_of_an_id_not_held_is_refused_wrong_offset_with_nothing_held() {
    let runner = a_runner();
    let mut window = a_window(&runner).await;

    let refusal = refused(window.tries(named(1), 1, Some(4), &BUNDLE[4..]).await);

    assert_eq!(refusal.code, session::WRONG_OFFSET, "{refusal:?}");
    assert_eq!(refusal.data().bytes_held, Some(0), "{refusal:?}");
    assert!(taken(&runner).is_empty());
}

/// R-062: success.
#[tokio::test]
async fn a_partial_goes_once_its_send_is_taken() {
    let runner = a_runner();
    let mut window = a_window(&runner).await;
    window.leaves(named(1), 10).await;

    window
        .tries(named(1), 1, Some(10), &BUNDLE[10..])
        .await
        .expect("taken");

    assert_eq!(window.holds(named(1)).await, 0);
    assert_eq!(on_disk(&runner), 0);
}

/// R-062: `code_drop`.
#[tokio::test]
async fn a_partial_goes_at_code_drop() {
    let runner = a_runner();
    let mut window = a_window(&runner).await;
    window.leaves(named(1), 10).await;

    window.drops(named(1)).await;

    assert_eq!(on_disk(&runner), 0);
    assert_eq!(window.holds(named(1)).await, 0);
    // An id not held is dropped all the same.
    window.drops(named(2)).await;
}

/// R-062: `code_drop` ends a send that is still coming.
#[tokio::test]
async fn code_drop_ends_a_send_that_is_still_coming() {
    let runner = a_runner();
    let mut window = a_window(&runner).await;
    let other = a_window(&runner).await;
    let asked = window.client.call(take_of(named(1), 1, None));
    tokio::pin!(asked);
    let mut stream = tokio::select! {
        answered = &mut asked => panic!("answered before its bytes: {answered:?}"),
        stream = code_stream(&mut window.streams, 1) => stream,
    };
    stream.write_all(&BUNDLE[..12]).await.unwrap();
    stream.flush().await.unwrap();
    until_on_disk(&runner, 12).await;

    other.drops(named(1)).await;

    tokio::time::timeout(PATIENCE, asked)
        .await
        .expect("the send was ended")
        .expect_err("nothing was taken");
    assert_eq!(on_disk(&runner), 0);
    assert!(taken(&runner).is_empty());
}

/// R-062: `no_room`.
#[tokio::test]
async fn a_partial_goes_when_the_runner_has_no_room_for_the_rest() {
    let mut runner = a_runner();
    let free = Arc::new(Mutex::new(1024u64));
    runner.host = runner.host.clone().measuring_free_space_with({
        let free = Arc::clone(&free);
        Arc::new(move |_: &Path| Some(*free.lock().unwrap()))
    });
    let mut window = a_window(&runner).await;
    window.leaves(named(1), 10).await;

    // Only the rest needs room.
    *free.lock().unwrap() = 21;
    let refusal = refused(window.tries(named(1), 1, Some(10), &BUNDLE[10..]).await);

    assert_eq!(refusal.code, session::NO_ROOM, "{refusal:?}");
    assert_eq!(refusal.data().needs, Some(22), "{refusal:?}");
    assert_eq!(on_disk(&runner), 0);
}

/// R-062: room for the rest is room enough.
#[tokio::test]
async fn a_resume_needs_room_only_for_the_rest() {
    let mut runner = a_runner();
    let free = Arc::new(Mutex::new(1024u64));
    runner.host = runner.host.clone().measuring_free_space_with({
        let free = Arc::clone(&free);
        Arc::new(move |_: &Path| Some(*free.lock().unwrap()))
    });
    let mut window = a_window(&runner).await;
    window.leaves(named(1), 10).await;
    *free.lock().unwrap() = 22;

    window
        .tries(named(1), 1, Some(10), &BUNDLE[10..])
        .await
        .expect("taken");
}

/// R-062: a base the runner lacks, which no resume mends.
#[tokio::test]
async fn a_partial_goes_when_the_take_lacks_a_base() {
    let runner = a_runner();
    let mut window = a_window(&runner).await;
    *runner.recorded.take_refuses.lock().unwrap() = Some(Refusal {
        code: session::MISSING_BASE.into(),
        why: "a base is missing".into(),
        data: None,
    });

    let refusal = refused(window.tries(named(1), 1, None, BUNDLE).await);

    assert_eq!(refusal.code, session::MISSING_BASE, "{refusal:?}");
    assert_eq!(on_disk(&runner), 0);
    assert_eq!(window.holds(named(1)).await, 0);
}

/// R-062: any other refusal of the take leaves what came, so the next send carries nothing.
#[tokio::test]
async fn a_partial_is_kept_when_the_take_is_refused_for_anything_else() {
    let runner = a_runner();
    let mut window = a_window(&runner).await;
    *runner.recorded.take_refuses.lock().unwrap() = Some(Refusal {
        code: session::NOT_STARTED.into(),
        why: "git could not run".into(),
        data: None,
    });
    refused(window.tries(named(1), 1, None, BUNDLE).await);
    assert_eq!(window.holds(named(1)).await, 32);

    *runner.recorded.take_refuses.lock().unwrap() = None;
    window
        .tries(named(1), 2, Some(32), b"")
        .await
        .expect("taken");
    assert_eq!(taken(&runner), vec![BUNDLE.to_vec()]);
}

/// R-062: two partials of one repository, resumed in either order; neither a new send id nor
/// the other's success takes one away.
#[tokio::test]
async fn two_partials_of_a_repository_are_each_resumed_in_either_order() {
    for first in [1, 2] {
        let runner = a_runner();
        let mut window = a_window(&runner).await;
        window.leaves(named(1), 10).await;
        window.leaves(named(2), 20).await;
        assert_eq!(window.holds(named(1)).await, 10);

        let ids = if first == 1 { [1, 2] } else { [2, 1] };
        for (at, id) in ids.into_iter().enumerate() {
            let held = window.holds(named(id)).await;
            assert_eq!(held, id as u64 * 10);
            window
                .tries(
                    named(id),
                    at as u64 + 1,
                    Some(held),
                    &BUNDLE[held as usize..],
                )
                .await
                .expect("taken");
        }
        assert_eq!(taken(&runner).len(), 2);
    }
}

/// R-062: at most two a repository, the one written longest ago going for a third; another
/// repository's are its own.
#[tokio::test]
async fn a_third_partial_of_a_repository_takes_the_oldests_place() {
    let runner = a_runner();
    let mut window = a_window(&runner).await;
    let elsewhere = Named {
        repo: OTHER_REPO,
        ..named(9)
    };
    window.leaves(elsewhere, 4).await;
    window.leaves(named(1), 10).await;
    window.leaves(named(2), 20).await;

    window.leaves(named(3), 30).await;

    let mut held = Vec::new();
    for send in [named(1), named(2), named(3), elsewhere] {
        held.push(window.holds(send).await);
    }
    assert_eq!(held, vec![0, 20, 30, 4]);
}

/// R-064.
#[tokio::test]
async fn a_resume_is_held_to_code_size() {
    let runner = a_runner();
    let mut window = a_window(&runner).await;
    window.leaves(named(1), 10).await;

    // The limit is lower than what is held and what is left together.
    let lower = Named {
        most_bytes: 31,
        ..named(1)
    };
    let refusal = refused(window.tries(lower, 1, Some(10), &BUNDLE[10..]).await);

    assert_eq!(refusal.code, session::TOO_LARGE, "{refusal:?}");
    assert!(taken(&runner).is_empty());
    assert_eq!(on_disk(&runner), 0, "too large is not kept");
}

/// R-063: the store and its folder are the host's own, never a link a chat left there.
#[cfg(unix)]
#[tokio::test]
async fn a_link_where_the_partials_go_is_cleared_never_followed() {
    let runner = a_runner();
    let elsewhere = tempfile::tempdir().unwrap();
    let store = partials(&runner);
    std::fs::remove_dir_all(&store).unwrap();
    std::os::unix::fs::symlink(elsewhere.path(), &store).unwrap();
    let mut window = a_window(&runner).await;

    window.leaves(named(1), 10).await;

    assert_eq!(std::fs::read_dir(elsewhere.path()).unwrap().count(), 0);
    assert!(std::fs::symlink_metadata(&store).unwrap().is_dir());
    assert_eq!(window.holds(named(1)).await, 10);
}

/// R-065: at the runner, the two commands are another host's link's alone.
#[tokio::test]
async fn a_runner_chat_cannot_ask_its_own_host_about_a_partial() {
    let runner = a_runner();
    let mut window = a_window(&runner).await;
    window.leaves(named(1), 10).await;

    for scope in [Scope::LocalUi, Scope::Terminal, Scope::FleetMcp] {
        let (own, _streams, _events) = Client::new(as_scope(scope, runner.host.clone()).await);
        for asked in [
            own.code_resume(SendId(1)).await.map(drop),
            own.code_drop(SendId(1)).await,
        ] {
            let refused = asked.expect_err("refused");
            assert_eq!(
                refused.refusal().unwrap().code,
                session::NOT_ALLOWED,
                "{scope}"
            );
        }
    }
    assert_eq!(window.holds(named(1)).await, 10);
}

/// R-065: a relay sends neither on for any client but its window.
#[tokio::test]
async fn only_the_window_asks_about_a_partial_through_a_relay() {
    let runner = a_runner();
    let mut window = a_window(&runner).await;
    window.leaves(named(1), 10).await;
    let mut clients = Vec::new();
    for scope in [Scope::Terminal, Scope::FleetMcp] {
        clients.push((scope, through_the_relay(scope, &runner).await.0));
    }
    let relay = Relay::new(over_the_link(runner.host.clone()));
    let (another_host, _streams, _events) = Client::new(between_hosts(relay).await);
    clients.push((Scope::RemoteLink, another_host));

    for (scope, client) in clients {
        for asked in [
            client.code_resume(SendId(1)).await.map(drop),
            client.code_drop(SendId(1)).await,
        ] {
            let refused = asked.expect_err("refused");
            assert_eq!(
                refused.refusal().unwrap().code,
                session::NOT_ALLOWED,
                "{scope}"
            );
        }
    }
    assert_eq!(window.holds(named(1)).await, 10);
}

/// R-062: the runner's last chat ending.
#[tokio::test]
async fn a_partial_goes_once_the_runners_last_chat_ends_and_not_before() {
    let runner = a_runner();
    let mut window = a_window(&runner).await;
    let mut chats = Vec::new();
    for kind in [session::ProgramKind::Shell, session::ProgramKind::Harness] {
        let started = window
            .client
            .start_program(session::StartProgram::of(PROJECT, kind));
        chats.push(
            tokio::time::timeout(PATIENCE, started)
                .await
                .expect("the start is answered")
                .expect("started"),
        );
    }
    window.leaves(named(1), 10).await;

    window.client.stop(&chats[0]).await.expect("stopped");
    ended(&window.client, &chats[0]).await;
    assert_eq!(window.holds(named(1)).await, 10, "a chat still runs");

    window.client.stop(&chats[1]).await.expect("stopped");
    ended(&window.client, &chats[1]).await;
    assert_eq!(on_disk(&runner), 0);
    assert_eq!(window.holds(named(1)).await, 0);
}

/// Waits until `program` has ended, or is no longer listed.
async fn ended(client: &Client, program: &str) {
    tokio::time::timeout(PATIENCE, async {
        while client
            .list()
            .await
            .unwrap()
            .iter()
            .any(|listed| listed.chat == program && listed.state != "ended")
        {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("the chat ended");
}

/// A resume and a fresh send of one id that both waited for the same stream: the resume finds
/// the fresh send's partial, not its own, and never writes over it.
#[tokio::test]
async fn a_resume_overtaken_by_a_fresh_send_of_its_id_is_refused_and_leaves_its_bytes() {
    use std::future::Future;
    use std::task::{Context, Poll, Waker};

    let store = tempfile::tempdir().unwrap();
    let partials = Partials::kept_in(store.path().join("partials"));
    let repo = Path::new(REPO);
    let id = SendId(1);
    let Ok(mut first) = partials.receiving(id, repo, None).await else {
        panic!("received");
    };
    first.read(&mut &BUNDLE[..10], 32).await;

    let mut context = Context::from_waker(Waker::noop());
    let mut fresh = std::pin::pin!(partials.receiving(id, repo, None));
    let mut resume = std::pin::pin!(partials.receiving(id, repo, Some(10)));
    assert!(fresh.as_mut().poll(&mut context).is_pending());
    assert!(resume.as_mut().poll(&mut context).is_pending());
    drop(first);
    let Poll::Ready(Ok(mut fresh)) = fresh.as_mut().poll(&mut context) else {
        panic!("the fresh send is received");
    };
    fresh.read(&mut &BUNDLE[..4], 32).await;
    drop(fresh);

    let resumed = resume.await;

    assert!(matches!(resumed, Err(partials::Refused::Offset(4))));
    assert_eq!(
        std::fs::read(partials.folder().join(id.to_string())).unwrap(),
        BUNDLE[..4]
    );
}

/// A take waiting its turn reads its partial's file by path, so one that was let go of is told
/// so: a fresh send of the same id is writing there now.
#[tokio::test]
async fn a_partial_replaced_by_a_fresh_send_is_dropped_for_whoever_still_holds_it() {
    let store = tempfile::tempdir().unwrap();
    let partials = Partials::kept_in(store.path().join("partials"));
    let repo = Path::new(REPO);
    let Ok(first) = partials.receiving(SendId(1), repo, None).await else {
        panic!("received");
    };
    let queued = Arc::clone(first.partial());
    drop(first);

    assert!(partials.receiving(SendId(1), repo, None).await.is_ok());

    assert!(queued.is_dropped());
}
