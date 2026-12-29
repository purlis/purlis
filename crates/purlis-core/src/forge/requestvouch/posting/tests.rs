// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! When a vouch's comment is sent again, and when the chat stops waiting on it (#10648). The whole
//! lookup runs, over a transport that answers what each test scripts.

use std::sync::Mutex;

use super::*;
use crate::forge::Forge;
use crate::forge::http::reply_of;
use crate::forge::proxy::{Credential, CredentialError, CredentialSource, Kind, TokenKind};
use crate::forge::runobjects::{ForgeLookup, Reach};
use crate::forge::transport::{Call, Field, NoAnswer, Reply, Transport};
use crate::secrets::keyring::Secret;

/// What the forge does with one send.
enum Does {
    Answers(u16, &'static str),
    SpentBudget,
    NeverSent,
    NoAnswer,
    /// Answers only once the test is over.
    Hangs,
}

struct Scripted {
    left: Mutex<std::vec::IntoIter<Does>>,
    /// The path and the body of each send.
    sent: Mutex<Vec<(String, String)>>,
}

impl Transport for Scripted {
    fn send(&self, _: &Forge, call: &Call) -> Result<Reply, NoAnswer> {
        let Some(Field::Text(name, body)) = call.fields.first() else {
            panic!("a comment has a body: {call:?}")
        };
        assert_eq!((name.as_str(), call.fields.len()), ("body", 1));
        self.sent
            .lock()
            .unwrap()
            .push((call.path().to_owned(), body.clone()));
        let does = self.left.lock().unwrap().next().expect("no more sends");
        let answers = |status, out: &str, headers| Ok(reply_of(call, status, out.into(), headers));
        match does {
            Does::Answers(status, out) => answers(status, out, Vec::new()),
            Does::SpentBudget => answers(
                403,
                "{}",
                vec![("x-ratelimit-remaining".to_owned(), "0".to_owned())],
            ),
            Does::NeverSent => Err(NoAnswer::Unsent("no token".to_owned())),
            Does::NoAnswer => Err(NoAnswer::Missing("reset".to_owned())),
            Does::Hangs => {
                std::thread::sleep(Duration::from_secs(30));
                Err(NoAnswer::Missing("too late".to_owned()))
            }
        }
    }

    fn check_auth(&self, _: &Forge) -> Result<(), ForgeError> {
        Ok(())
    }
}

struct Person;

impl CredentialSource for Person {
    fn credential_for(&self, _: &CredentialRequest) -> Result<Credential, CredentialError> {
        Ok(Credential {
            token_kind: TokenKind::Oauth,
            secret: Secret::new("a-tests-sign-in".to_owned()),
            account: None,
        })
    }
}

const POSTED: &str = r#"{"id":1,"html_url":"https://github.com/acme/widgets/pull/7#c1"}"#;

/// What posting a comment on request 7 comes to where the forge does `script`, and each send.
fn posts(
    kind: Kind,
    script: Vec<Does>,
    within: Duration,
) -> (Result<(), NotPosted>, Vec<(String, String)>) {
    let forge = Arc::new(Scripted {
        left: Mutex::new(script.into_iter()),
        sent: Mutex::default(),
    });
    let over = forge.clone();
    let reach: Reach = Arc::new(move |_, _| Ok(over.clone() as Arc<dyn Transport>));
    let lookup: Arc<dyn NodeRepos> = Arc::new(ForgeLookup::over(Arc::new(Person), reach));
    let host = match kind {
        Kind::GitHub => "github.com",
        Kind::GitLab => "gitlab.com",
    };
    let repo = AllowedRepo::new(kind, host, 443, "acme/widgets", "main").expect("a repo");
    let on_it = posted(&lookup, &ChatId::new("run-1"), &repo, 7, "Said.", within);
    let sent = forge.sent.lock().unwrap().clone();
    (on_it, sent)
}

fn on_github(script: Vec<Does>) -> (Result<(), NotPosted>, usize) {
    let (on_it, sent) = posts(Kind::GitHub, script, COMMENT_WITHIN);
    (on_it, sent.len())
}

#[test]
fn a_comment_is_posted_once_on_the_request_of_either_forge() {
    for (kind, path) in [
        (Kind::GitHub, "repos/acme/widgets/issues/7/comments"),
        (
            Kind::GitLab,
            "projects/acme%2Fwidgets/merge_requests/7/notes",
        ),
    ] {
        let (on_it, sent) = posts(kind, vec![Does::Answers(201, POSTED)], COMMENT_WITHIN);
        assert_eq!(on_it, Ok(()));
        assert_eq!(sent, [(path.to_owned(), "Said.".to_owned())]);
    }
}

/// R-072.
#[test]
fn a_comment_the_forge_fails_to_take_is_sent_three_times_at_most() {
    let failing = || Does::Answers(502, "{}");
    let (on_it, sent) = on_github(vec![failing(), failing(), Does::Answers(201, POSTED)]);
    assert_eq!((on_it, sent), (Ok(()), 3));

    let (on_it, sent) = on_github(vec![failing(), failing(), failing()]);
    assert!(matches!(on_it, Err(NotPosted::Failed(_))), "{on_it:?}");
    assert_eq!(sent, 3);
}

#[test]
fn a_comment_that_was_never_sent_is_sent_again() {
    let (on_it, sent) = on_github(vec![Does::NeverSent, Does::Answers(201, POSTED)]);
    assert_eq!((on_it, sent), (Ok(()), 2));
}

/// The comment may be there: a second would be a copy.
#[test]
fn a_send_whose_answer_does_not_say_what_became_of_it_is_not_repeated() {
    for unsure in [
        Does::NoAnswer,
        Does::Answers(201, "<html>"),
        Does::Answers(201, "{}"),
    ] {
        let (on_it, sent) = on_github(vec![unsure]);
        assert!(matches!(on_it, Err(NotPosted::Unanswered(_))), "{on_it:?}");
        assert_eq!(sent, 1);
    }
}

#[test]
fn a_refusal_that_would_stand_and_a_spent_budget_are_not_asked_again() {
    for refusal in [Does::Answers(403, "{}"), Does::SpentBudget] {
        let (on_it, sent) = on_github(vec![refusal]);
        assert!(matches!(on_it, Err(NotPosted::Failed(_))), "{on_it:?}");
        assert_eq!(sent, 1);
    }
}

/// Q-M14.
#[test]
fn the_chat_is_answered_within_the_limit_whatever_the_forge_does() {
    assert_eq!(COMMENT_WITHIN, Duration::from_secs(20));

    let within = Duration::from_millis(300);
    let started = Instant::now();
    let (on_it, _) = posts(Kind::GitHub, vec![Does::Hangs], within);
    assert!(matches!(on_it, Err(NotPosted::Unanswered(_))), "{on_it:?}");
    // Far under the send's own 30 seconds, with room for a loaded machine.
    assert!(started.elapsed() < Duration::from_secs(15));

    // And no try starts that could not be made in time.
    let (on_it, sent) = posts(Kind::GitHub, vec![Does::Answers(502, "{}")], within);
    assert!(matches!(on_it, Err(NotPosted::Failed(_))), "{on_it:?}");
    assert_eq!(sent.len(), 1);
}
