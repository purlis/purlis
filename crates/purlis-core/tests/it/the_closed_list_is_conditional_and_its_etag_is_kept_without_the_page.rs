// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The merge watch's read through the ETag store** (R-210's transport part; design §4.1, §4.5;
//! carried from C1's review): a closed list sent through the account's resolver and the native
//! transport, against a stand-in forge that answers `304` to a matching `If-None-Match`.
//!
//! - The second read carries the ETag the first stored, and reads `Unchanged`.
//! - A changed page, here 2.2 MB as a busy repo's measured, is kept as its tag alone: the stored
//!   file is bytes, not megabytes.
//! - **After a restart** (a new resolver over the same machine store, which has the key and no
//!   page), a read asked `Whole` sends no `If-None-Match` and reads the list; a generic read
//!   whose page was not kept is asked again unconditionally, never answered an empty body.
//! - **`since`**: GitLab's `updated_after` is part of the request's key, so a read with one time
//!   is never answered from what another time stored, and the watch's own read has none.

use std::sync::{Arc, Mutex};

use purlis_core::forge::backend::Transports;
use purlis_core::forge::budget::VirtualClock;
use purlis_core::forge::closed;
use purlis_core::forge::http::{ApiRoot, TokenSource};
use purlis_core::forge::pr::{Asking, Polled};
use purlis_core::forge::route::{HostScope, Resolver, SignIn};
use purlis_core::forge::transport::Call;
use purlis_core::forge::{Account, Caller, Forge, ForgeError, Kind};
use secrecy::SecretString;
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

struct Fixed;
impl TokenSource for Fixed {
    fn token(&self) -> Result<SecretString, ForgeError> {
        Ok(SecretString::from("etag-test-token"))
    }
}

const ETAG: &str = "W/\"closed-1\"";

/// One closed request per entry, each padded to about 22 KB as GitHub's embedded repository
/// objects pad it: a hundred is a 2.2 MB page.
fn page(entries: usize) -> String {
    let pad = "x".repeat(22_000);
    let one = |n: usize| {
        format!(
            r#"{{"number":{n},"head":{{"ref":"lane-{n}","repo":{{"full_name":"acme/api"}}}},"base":{{"repo":{{"full_name":"acme/api"}}}},"updated_at":"2026-12-01T10:00:00Z","body":"{pad}"}}"#
        )
    };
    format!("[{}]", (0..entries).map(one).collect::<Vec<_>>().join(","))
}

/// What the stand-in was sent: each request's path and query, and its `If-None-Match`.
#[derive(Clone, Default)]
struct Sent(Arc<Mutex<Vec<Asked>>>);

/// One request: its path and query, and the `If-None-Match` it carried.
type Asked = (String, Option<String>);

struct StandIn {
    sent: Sent,
    body: String,
}

impl Respond for StandIn {
    fn respond(&self, request: &Request) -> ResponseTemplate {
        let asked = request
            .headers
            .get("if-none-match")
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        let target = format!(
            "{}?{}",
            request.url.path(),
            request.url.query().unwrap_or_default()
        );
        self.sent.0.lock().unwrap().push((target, asked.clone()));
        if asked.as_deref() == Some(ETAG) {
            ResponseTemplate::new(304)
        } else {
            ResponseTemplate::new(200)
                .insert_header("etag", ETAG)
                .set_body_string(self.body.clone())
        }
    }
}

fn account(kind: Kind) -> Account {
    Account {
        kind,
        host: "forge.example".into(),
        login: "octocat".into(),
    }
}

/// A resolver for `kind` at `server`, its ETag stores in the machine store `root`.
fn resolver(kind: Kind, server: &MockServer, root: &std::path::Path) -> Arc<Resolver> {
    Arc::new(
        Resolver::new(kind, "forge.example")
            .at_root(ApiRoot::at(&server.uri()))
            .clock(Arc::new(VirtualClock::new(1_800_000_000_000, 0)))
            .etags_in(root)
            .signed_in(
                &HostScope::for_a_test(),
                account(kind),
                SignIn {
                    tokens: Arc::new(Fixed),
                    imported_from_cli: false,
                },
            ),
    )
}

fn served(body: String) -> (tokio::runtime::Runtime, MockServer, Sent) {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let server = rt.block_on(MockServer::start());
    let sent = Sent::default();
    rt.block_on(
        Mock::given(wiremock::matchers::method("GET"))
            .respond_with(StandIn {
                sent: sent.clone(),
                body,
            })
            .mount(&server),
    );
    (rt, server, sent)
}

/// Every file the machine store `root` holds, and the size of the largest.
fn largest_stored(root: &std::path::Path) -> (usize, u64) {
    let mut files = Vec::new();
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                dirs.push(path);
            } else {
                files.push(entry.metadata().unwrap().len());
            }
        }
    }
    (files.len(), files.into_iter().max().unwrap_or(0))
}

#[test]
fn the_closed_list_is_conditional_and_its_etag_is_kept_without_the_page() {
    purlis_core::unsteered!();
    let (_rt, server, sent) = served(page(100));
    let root = tempfile::tempdir().unwrap();
    let forge = Forge::default_of(Kind::GitHub);
    let caller = Caller::window()
        .as_account(account(Kind::GitHub))
        .background();
    let backend = forge.backend_for(resolver(Kind::GitHub, &server, root.path()));

    let Ok(Polled::Changed(first)) =
        backend.recently_closed(&caller, "acme/api", Asking::IfChanged)
    else {
        panic!("the first read is the page");
    };
    assert_eq!(first.len(), 100);
    let (files, largest) = largest_stored(root.path());
    assert!(files >= 1, "the positive control: the ETag was stored");
    assert!(
        largest < 4 * 1024,
        "a 2.2 MB changed page is kept as its tag alone: {largest} bytes stored"
    );

    assert_eq!(
        backend
            .recently_closed(&caller, "acme/api", Asking::IfChanged)
            .unwrap(),
        Polled::Unchanged,
        "the second read is a 304"
    );
    {
        let sent = sent.0.lock().unwrap();
        assert_eq!(sent.len(), 2);
        assert_eq!(sent[0].1, None, "the first read had nothing to send");
        assert_eq!(
            sent[1].1.as_deref(),
            Some(ETAG),
            "the second carries the stored ETag"
        );
        let watched = closed::call(Kind::GitHub, "acme/api", None).unwrap();
        assert_eq!(
            sent[1].0,
            format!("/{}", watched.path()),
            "what is sent is the call the watch holds"
        );
    }

    // A restart: a new resolver over the same store, which has the key and no page.
    let restarted = forge.backend_for(resolver(Kind::GitHub, &server, root.path()));
    let whole = restarted.recently_closed(&caller, "acme/api", Asking::Whole);
    assert!(
        matches!(&whole, Ok(Polled::Changed(list)) if list.len() == 100),
        "a watch's first read in its life is the page, never Unchanged: {whole:?}"
    );
    assert_eq!(
        sent.0.lock().unwrap()[2].1,
        None,
        "and it sent no If-None-Match"
    );

    // A generic read of the same route wants the body: a tag kept alone is under a key of its
    // own, so it never answers this read.
    let transport = resolver(Kind::GitHub, &server, root.path())
        .for_caller(&caller)
        .unwrap();
    let generic = Call::get(
        closed::call(Kind::GitHub, "acme/api", None).unwrap().path(),
        purlis_core::forge::LIST_TIMEOUT,
    );
    let reply = transport.send(&forge, &generic).unwrap();
    assert_eq!(reply.status, Some(200), "asked again, unconditionally");
    assert_eq!(
        reply.out.len(),
        page(100).len(),
        "the whole page, never an empty body"
    );
}

#[test]
fn a_gitlab_read_since_one_time_is_never_answered_from_another_times_page() {
    purlis_core::unsteered!();
    let (_rt, server, sent) = served("[]".into());
    let root = tempfile::tempdir().unwrap();
    let forge = Forge::default_of(Kind::GitLab);
    let caller = Caller::window()
        .as_account(account(Kind::GitLab))
        .background();
    let transport = resolver(Kind::GitLab, &server, root.path())
        .for_caller(&caller)
        .unwrap();
    let at = |s: &str| Some(s.parse::<jiff::Timestamp>().unwrap());
    let one = closed::call(Kind::GitLab, "acme/api", at("2026-12-01T10:00:00Z")).unwrap();
    let other = closed::call(Kind::GitLab, "acme/api", at("2026-12-01T11:00:00Z")).unwrap();
    transport.send(&forge, &one).unwrap();
    transport.send(&forge, &other).unwrap();
    transport.send(&forge, &one).unwrap();
    let sent = sent.0.lock().unwrap();
    assert_eq!(
        sent.iter()
            .map(|(_, tag)| tag.as_deref())
            .collect::<Vec<_>>(),
        [None, None, Some(ETAG)],
        "each time is its own key: only a repeat of the same time is conditional"
    );
    let watched = closed::call(Kind::GitLab, "acme/api", None).unwrap();
    assert!(
        !watched.path().contains("updated_after"),
        "the watch's read has no time, so its key holds still and a 304 can answer it"
    );
}

/// **An answer too large to keep is not kept at all** (C2's review): a read that wants the body,
/// whose answer is over `MOST_KEPT`, stores nothing, so the next read is one plain request, never
/// a `304` and then the same request again, which the meter would count once.
#[test]
fn a_read_whose_answer_is_too_large_to_keep_is_asked_plainly_once_each_time() {
    purlis_core::unsteered!();
    let (_rt, server, sent) = served(page(100));
    let root = tempfile::tempdir().unwrap();
    let forge = Forge::default_of(Kind::GitHub);
    let caller = Caller::window()
        .as_account(account(Kind::GitHub))
        .background();
    let transport = resolver(Kind::GitHub, &server, root.path())
        .for_caller(&caller)
        .unwrap();
    let generic = Call::get("repos/acme/api/pulls", purlis_core::forge::LIST_TIMEOUT);
    for _ in 0..2 {
        let reply = transport.send(&forge, &generic).unwrap();
        assert_eq!(reply.out.len(), page(100).len(), "the whole page");
    }
    assert_eq!(
        sent.0
            .lock()
            .unwrap()
            .iter()
            .map(|(_, tag)| tag.as_deref())
            .collect::<Vec<_>>(),
        [None, None],
        "two reads, two requests, neither conditional"
    );
    assert_eq!(largest_stored(root.path()).0, 0, "nothing was stored");
}
