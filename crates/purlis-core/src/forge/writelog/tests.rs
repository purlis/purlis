// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::sync::{Arc, Mutex};

use super::*;
use crate::forge::backend::{AN_AUTOMATIC_WRITE_ON_A_PUBLIC_REPO, RepoRecord};
use crate::forge::pr::Pr;
use crate::forge::proxy::{AuditLog, ChatId, Refusal, RequestHead, Verdict};
use crate::forge::transport::Transport;
use crate::forge::{ForgeError, Kind};

/// A forge that answers a repo read with `visibility` and a comment with its page, and keeps
/// every request it was sent.
struct Answers {
    visibility: &'static str,
    sent: Mutex<Vec<Call>>,
}

impl Answers {
    fn with(visibility: &'static str) -> Arc<Answers> {
        Arc::new(Answers {
            visibility,
            sent: Mutex::new(Vec::new()),
        })
    }

    fn writes_sent(&self) -> usize {
        self.sent
            .lock()
            .unwrap()
            .iter()
            .filter(|c| writes(c))
            .count()
    }
}

impl Transport for Answers {
    fn send(&self, _forge: &Forge, call: &Call) -> Result<Reply, NoAnswer> {
        self.sent.lock().unwrap().push(call.clone());
        let out = match call.path() {
            "repos/acme/widget" => format!(r#"{{"visibility":"{}"}}"#, self.visibility),
            _ => {
                r#"{"html_url":"https://github.com/acme/widget/pull/7#issuecomment-1"}"#.to_string()
            }
        };
        Ok(Reply::of(0, out, String::new()))
    }

    fn check_auth(&self, _forge: &Forge) -> Result<(), ForgeError> {
        Ok(())
    }
}

fn github() -> Forge {
    Forge {
        kind: Kind::GitHub,
        host: "github.com".into(),
    }
}

fn pr() -> Pr {
    Pr {
        number: 7,
        url: "https://github.com/acme/widget/pull/7".into(),
    }
}

const BODY: &str = "the comment's own words, never listed";

#[test]
fn a_write_appears_in_the_log() {
    let store = tempfile::tempdir().unwrap();
    let forge = Answers::with("private");
    let backend = github().backend_over(forge.clone());
    listed_under(store.path(), || {
        backend
            .comment(&Caller::window(), "acme/widget", &pr(), BODY)
            .expect("the comment is posted");
    });
    let listed = entries(store.path());
    assert_eq!(listed.len(), 1, "{listed:?}");
    let line = &listed[0];
    assert_eq!(line.by, "window");
    assert_eq!(line.chat, None);
    assert_eq!(line.host, "github.com");
    assert_eq!(line.repo.as_deref(), Some("acme/widget"));
    assert_eq!(line.method, "POST");
    assert_eq!(line.operation, "repos/{}/{}/issues/{}/comments");
    assert_eq!(line.outcome, Outcome::Done);
    let text = std::fs::read_to_string(path(store.path())).unwrap();
    assert!(!text.contains(BODY), "{text}");
}

#[test]
fn a_chats_write_is_listed_with_its_chat() {
    let store = tempfile::tempdir().unwrap();
    let backend = github().backend_over(Answers::with("private"));
    listed_under(store.path(), || {
        backend
            .comment(&Caller::mcp("chat-41"), "acme/widget", &pr(), BODY)
            .expect("the comment is posted");
    });
    let listed = entries(store.path());
    assert_eq!(listed.len(), 1, "{listed:?}");
    assert_eq!(listed[0].by, "mcp");
    assert_eq!(listed[0].chat.as_deref(), Some("chat-41"));
}

#[test]
fn a_refused_public_repo_trigger_is_refused_with_the_seams_words_and_logged_as_refused() {
    let store = tempfile::tempdir().unwrap();
    let forge = Answers::with("public");
    let backend = github().backend_over(forge.clone());
    let refused = listed_under(store.path(), || {
        backend
            .comment(&Caller::trigger(), "acme/widget", &pr(), BODY)
            .expect_err("an automatic comment on a public repo is refused")
    });
    assert_eq!(refused.to_string(), AN_AUTOMATIC_WRITE_ON_A_PUBLIC_REPO);
    assert_eq!(forge.writes_sent(), 0, "nothing was posted");
    let listed = entries(store.path());
    assert_eq!(listed.len(), 1, "{listed:?}");
    assert_eq!(listed[0].by, "trigger");
    assert_eq!(listed[0].outcome, Outcome::Refused);
    assert_eq!(
        listed[0].why.as_deref(),
        Some(AN_AUTOMATIC_WRITE_ON_A_PUBLIC_REPO)
    );
}

#[test]
fn a_trigger_comment_on_a_private_repo_is_posted_and_a_person_s_on_a_public_one_is_too() {
    let store = tempfile::tempdir().unwrap();
    let private = github().backend_over(Answers::with("private"));
    let public = Answers::with("public");
    let public_backend = github().backend_over(public.clone());
    listed_under(store.path(), || {
        private
            .comment(&Caller::trigger(), "acme/widget", &pr(), BODY)
            .expect("a private repo takes it");
        public_backend
            .comment(&Caller::window(), "acme/widget", &pr(), BODY)
            .expect("a person asked for it");
    });
    assert_eq!(public.writes_sent(), 1);
    let outcomes: Vec<Outcome> = entries(store.path()).iter().map(|w| w.outcome).collect();
    assert_eq!(outcomes, [Outcome::Done, Outcome::Done]);
}

#[test]
fn a_read_is_not_logged() {
    let store = tempfile::tempdir().unwrap();
    let backend = github().backend_over(Answers::with("public"));
    listed_under(store.path(), || {
        backend
            .about(
                &Caller::window(),
                &RepoRecord::addressed_by("acme/widget", Kind::GitHub),
            )
            .expect("the repo reads");
    });
    assert_eq!(entries(store.path()), []);
    assert!(!path(store.path()).exists());
}

#[test]
fn a_torn_log_still_appends() {
    let store = tempfile::tempdir().unwrap();
    let whole = Written {
        at: "2026-12-10T00:00:00Z".into(),
        by: "window".into(),
        chat: None,
        host: "github.com".into(),
        repo: Some("acme/widget".into()),
        method: "POST".into(),
        operation: "repos/{}/{}/issues/{}/comments".into(),
        outcome: Outcome::Done,
        why: None,
    };
    append(store.path(), &whole).unwrap();
    // A crash in the middle of the next line's write.
    let mut torn = std::fs::OpenOptions::new()
        .append(true)
        .open(path(store.path()))
        .unwrap();
    torn.write_all(br#"{"at":"2026-12-10T00:00:01Z","by":"win"#)
        .unwrap();
    drop(torn);
    let next = Written {
        at: "2026-12-10T00:00:02Z".into(),
        ..whole.clone()
    };
    append(store.path(), &next).unwrap();
    assert_eq!(entries(store.path()), [whole, next]);
    let text = std::fs::read_to_string(path(store.path())).unwrap();
    assert_eq!(text.lines().count(), 3, "{text}");
    assert!(text.ends_with("}\n"), "{text}");
}

#[test]
fn a_chats_write_through_its_route_is_listed_and_its_read_is_not() {
    let store = tempfile::tempdir().unwrap();
    let audit = AuditLog::default();
    let chat = ChatId::new("chat-9");
    listed_under(store.path(), || {
        audit.record(
            &chat,
            &RequestHead::new("GET", "api.github.com", 443, "/repos/acme/widget"),
            None,
            Verdict::Allowed,
        );
        audit.record(
            &chat,
            &RequestHead::new(
                "POST",
                "api.github.com",
                443,
                "/repos/acme/widget/issues?access_token=never-listed",
            ),
            None,
            Verdict::Refused(Refusal::CredentialInQuery),
        );
    });
    let listed = entries(store.path());
    assert_eq!(listed.len(), 1, "{listed:?}");
    assert_eq!(listed[0].by, "route");
    assert_eq!(listed[0].chat.as_deref(), Some("chat-9"));
    assert_eq!(listed[0].method, "POST");
    assert_eq!(listed[0].outcome, Outcome::Refused);
    assert_eq!(listed[0].why.as_deref(), Some("CredentialInQuery"));
    let text = std::fs::read_to_string(path(store.path())).unwrap();
    assert!(!text.contains("never-listed"), "{text}");
}

#[test]
fn a_graphql_mutation_is_a_write_named_by_its_field_and_a_query_is_not() {
    let mutation = Call::mutation(
        "mutation($id:ID!){ enqueuePullRequest(input:{pullRequestId:$id}){ clientMutationId } }",
        Vec::new(),
        crate::forge::LIST_TIMEOUT,
    );
    let query = Call::graphql(
        "query { viewer { login } }",
        Vec::new(),
        crate::forge::LIST_TIMEOUT,
    );
    assert!(writes(&mutation));
    assert!(!writes(&query));
    assert_eq!(
        line_of(&Caller::window(), &github(), &mutation, Outcome::Done, None).operation,
        "graphql enqueuePullRequest"
    );
}

/// Every GraphQL mutation purlis sends, as its backend holds the document, and the field it is
/// listed by. graphql_client keeps a file's text whole, so a document from `queries/` opens with
/// its `#` comment.
fn mutations_purlis_sends() -> [(&'static str, &'static str); 7] {
    use crate::forge::github::graphql;
    use crate::forge::gitlab::work;
    [
        (graphql::enqueue::QUERY, "enqueuePullRequest"),
        (graphql::add_project_item::QUERY, "addProjectV2ItemById"),
        (
            graphql::set_project_field::QUERY,
            "updateProjectV2ItemFieldValue",
        ),
        (crate::forge::github::ENABLE, "enablePullRequestAutoMerge"),
        (work::SET_PARENT, "workItemUpdate"),
        (work::SET_ITERATION, "issueSetIteration"),
        (work::CREATE_WORK_ITEM, "workItemCreate"),
    ]
}

#[test]
fn every_mutation_purlis_sends_is_listed_as_a_write_named_by_its_field() {
    for (document, field) in mutations_purlis_sends() {
        // As its backend builds it.
        let call = Call::mutation(document, Vec::new(), crate::forge::LIST_TIMEOUT);
        assert!(writes(&call), "not listed as a write: {document}");
        assert_eq!(
            line_of(&Caller::window(), &github(), &call, Outcome::Done, None).operation,
            format!("graphql {field}"),
            "{document}"
        );
    }
}

#[test]
fn a_read_document_with_a_comment_is_no_write() {
    use crate::forge::github::graphql;
    for document in [graphql::merge_queue::QUERY, graphql::project::QUERY] {
        let call = Call::graphql(document, Vec::new(), crate::forge::LIST_TIMEOUT);
        assert!(!writes(&call), "{document}");
    }
}

/// A refused write chat `chat` sends through its route, to `audit`.
fn refused_write(audit: &AuditLog, chat: &ChatId) {
    audit.record(
        chat,
        &RequestHead::new("POST", "api.github.com", 443, "/repos/acme/other/issues"),
        None,
        Verdict::Refused(Refusal::OtherRepo),
    );
}

#[test]
fn a_chats_refused_route_writes_past_the_cap_are_counted_in_one_line_as_the_chat_ends() {
    let store = tempfile::tempdir().unwrap();
    let audit = AuditLog::default();
    let chat = ChatId::new("chat-9");
    let other = ChatId::new("chat-10");
    listed_under(store.path(), || {
        for _ in 0..AuditLog::REFUSED_LISTED + 50 {
            refused_write(&audit, &chat);
        }
        // Another chat's refusals are its own count.
        refused_write(&audit, &other);
    });
    let listed = entries(store.path());
    assert_eq!(listed.len(), AuditLog::REFUSED_LISTED + 1, "{listed:?}");
    assert!(
        listed
            .iter()
            .all(|w| w.outcome == Outcome::Refused && w.why.as_deref() == Some("OtherRepo")),
        "{listed:?}"
    );
    listed_under(store.path(), || {
        audit.chat_ended(&chat);
        audit.chat_ended(&other);
    });
    let listed = entries(store.path());
    assert_eq!(listed.len(), AuditLog::REFUSED_LISTED + 2, "{listed:?}");
    let summary = listed.last().unwrap();
    assert_eq!(summary.by, "route");
    assert_eq!(summary.chat.as_deref(), Some("chat-9"));
    assert_eq!(summary.outcome, Outcome::Refused);
    assert_eq!(summary.why.as_deref(), Some("50 more refused"));
    assert_eq!(summary.host, "api.github.com");
}

#[test]
fn the_count_of_unlisted_refusals_is_written_once_a_window_while_the_chat_runs() {
    let store = tempfile::tempdir().unwrap();
    let audit = AuditLog::default().summarising_every(std::time::Duration::ZERO);
    let chat = ChatId::new("chat-9");
    listed_under(store.path(), || {
        for _ in 0..AuditLog::REFUSED_LISTED + 2 {
            refused_write(&audit, &chat);
        }
    });
    let whys: Vec<Option<String>> = entries(store.path())
        .into_iter()
        .skip(AuditLog::REFUSED_LISTED)
        .map(|w| w.why)
        .collect();
    assert_eq!(
        whys,
        [Some("1 more refused".into()), Some("1 more refused".into())]
    );
    // Nothing is left to count as the chat ends.
    listed_under(store.path(), || audit.chat_ended(&chat));
    assert_eq!(entries(store.path()).len(), AuditLog::REFUSED_LISTED + 2);
}

#[test]
fn no_more_refused_line_is_written_within_the_window() {
    let store = tempfile::tempdir().unwrap();
    let audit = AuditLog::default();
    let chat = ChatId::new("chat-9");
    listed_under(store.path(), || {
        for _ in 0..AuditLog::REFUSED_LISTED * 3 {
            refused_write(&audit, &chat);
        }
    });
    assert_eq!(entries(store.path()).len(), AuditLog::REFUSED_LISTED);
}

#[test]
fn a_chats_writes_the_route_let_through_are_never_capped() {
    let store = tempfile::tempdir().unwrap();
    let audit = AuditLog::default();
    let chat = ChatId::new("chat-9");
    listed_under(store.path(), || {
        for _ in 0..AuditLog::REFUSED_LISTED + 5 {
            refused_write(&audit, &chat);
        }
        for _ in 0..AuditLog::REFUSED_LISTED + 5 {
            audit.record(
                &chat,
                &RequestHead::new("POST", "api.github.com", 443, "/repos/acme/widget/issues"),
                None,
                Verdict::Allowed,
            );
        }
    });
    let allowed = entries(store.path())
        .into_iter()
        .filter(|w| w.outcome == Outcome::Allowed)
        .count();
    assert_eq!(allowed, AuditLog::REFUSED_LISTED + 5);
}

#[test]
fn the_count_waits_out_an_hour_then_the_next_refusal_writes_it() {
    let store = tempfile::tempdir().unwrap();
    let clock = Arc::new(crate::forge::budget::VirtualClock::new(0, 0));
    let audit = AuditLog::default().timed_by(clock.clone());
    let chat = ChatId::new("chat-9");
    let count = || entries(store.path()).len();
    listed_under(store.path(), || {
        for _ in 0..AuditLog::REFUSED_LISTED + 2 {
            refused_write(&audit, &chat);
        }
    });
    // A minute short of the hour: still counted, not written.
    clock.advance(59 * 60 * 1000);
    listed_under(store.path(), || refused_write(&audit, &chat));
    assert_eq!(count(), AuditLog::REFUSED_LISTED);
    // The hour is up: the next refusal writes the count, itself included.
    clock.advance(60 * 1000);
    listed_under(store.path(), || refused_write(&audit, &chat));
    assert_eq!(count(), AuditLog::REFUSED_LISTED + 1);
    assert_eq!(
        entries(store.path()).last().unwrap().why.as_deref(),
        Some("4 more refused")
    );
    // A new hour starts with it.
    clock.advance(30 * 60 * 1000);
    listed_under(store.path(), || refused_write(&audit, &chat));
    assert_eq!(count(), AuditLog::REFUSED_LISTED + 1);
    listed_under(store.path(), || audit.chat_ended(&chat));
    assert_eq!(
        entries(store.path()).last().unwrap().why.as_deref(),
        Some("1 more refused")
    );
}

#[test]
fn a_refusal_that_arrives_after_its_chat_ended_is_not_counted_again() {
    let store = tempfile::tempdir().unwrap();
    let audit = AuditLog::default();
    let chat = ChatId::new("chat-9");
    listed_under(store.path(), || {
        for _ in 0..AuditLog::REFUSED_LISTED + 3 {
            refused_write(&audit, &chat);
        }
        audit.chat_ended(&chat);
        // A request in flight as the chat ended is refused after its end.
        refused_write(&audit, &chat);
        audit.chat_ended(&chat);
    });
    let listed = entries(store.path());
    assert_eq!(listed.len(), AuditLog::REFUSED_LISTED + 1, "{listed:?}");
    assert_eq!(
        listed.last().unwrap().why.as_deref(),
        Some("3 more refused")
    );
    // Started again, it is listed afresh.
    listed_under(store.path(), || {
        audit.chat_started(&chat);
        refused_write(&audit, &chat);
    });
    let listed = entries(store.path());
    assert_eq!(listed.len(), AuditLog::REFUSED_LISTED + 2, "{listed:?}");
    assert_eq!(listed.last().unwrap().why.as_deref(), Some("OtherRepo"));
}
