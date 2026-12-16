// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! #8025: a chat's fetch through its route got `401` for ten minutes while the person's sign-in
//! renewed. The forge's `401` to the person's credential is now told to the credential's source,
//! which renews it once, and the request is sent **once more** with the new credential, never the
//! refused one and never none. Where that cannot be done, the chat is told the sign-in is
//! renewing and when to try again, never a bare `401`.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use purlis_core::forge::proxy::{
    Credential, CredentialError, CredentialRefused, CredentialRequest, CredentialSource,
    RENEWAL_RETRY, TokenKind,
};
use purlis_core::secrets::keyring::Secret;

use crate::support::forge_listener::{Answer, World, basic, gh_get, pkt, plain, tls};

const OLD: &str = "OLDforgeTOKEN-5c2e";
const NEW: &str = "NEWforgeTOKEN-a913";

/// What the forge's `401` comes to at the credential's source.
#[derive(Default, Clone, Copy)]
enum After {
    /// It renews the token to this one.
    RenewsTo(&'static str),
    /// It says it renewed, and hands out the same token: a source the proxy does not take at its
    /// word.
    ClaimsRenewed,
    /// It cannot renew now, and tries again in 90 seconds.
    #[default]
    Waits,
    /// Nothing will renew it: the person signs in again.
    Ends,
}

/// A sign-in as the route sees it: the token it hands out, and what a `401` does to it.
#[derive(Default)]
struct SignIn {
    /// The token handed out now; `None` is a renewal that cannot be made (`Renewing`).
    token: Mutex<Option<&'static str>>,
    after: After,
    /// Each token reported refused, in order.
    refused: Mutex<Vec<Vec<u8>>>,
}

impl SignIn {
    fn handing(token: &'static str, after: After) -> Arc<SignIn> {
        Arc::new(SignIn {
            token: Mutex::new(Some(token)),
            after,
            refused: Mutex::default(),
        })
    }

    fn refused(&self) -> Vec<Vec<u8>> {
        self.refused
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

struct Route(Arc<SignIn>);

impl CredentialSource for Route {
    fn credential_for(&self, _: &CredentialRequest) -> Result<Credential, CredentialError> {
        let token = *self.0.token.lock().unwrap_or_else(PoisonError::into_inner);
        let token = token.ok_or(CredentialError::Renewing {
            retry_in: Duration::from_secs(42),
        })?;
        Ok(Credential {
            token_kind: TokenKind::Oauth,
            secret: Secret::new(token.to_string()),
            account: Some("account-1".to_string()),
        })
    }

    fn refused(&self, _: &CredentialRequest, refused: &[u8]) -> CredentialRefused {
        self.0
            .refused
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(refused.to_vec());
        match self.0.after {
            After::RenewsTo(next) => {
                *self.0.token.lock().unwrap_or_else(PoisonError::into_inner) = Some(next);
                CredentialRefused::Renewed
            }
            After::ClaimsRenewed => CredentialRefused::Renewed,
            After::Waits => CredentialRefused::RetryIn(Duration::from_secs(90)),
            After::Ends => CredentialRefused::SignInAgain,
        }
    }
}

fn world(sign_in: &Arc<SignIn>) -> World {
    World::with_credentials(Box::new(Route(Arc::clone(sign_in))))
}

/// The `Authorization` header the forge was sent with request `n`.
fn sent_with(w: &World, n: usize) -> String {
    w.fake.requests()[n]
        .headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("authorization"))
        .map(|(_, value)| value.clone())
        .unwrap_or_default()
}

fn unauthorized() -> Answer {
    Answer::ok(r#"{"message":"Bad credentials"}"#).status(401)
}

#[test]
fn a_401_to_the_persons_credential_renews_it_once_and_the_request_is_sent_again_with_the_new_one() {
    purlis_core::unsteered!();
    let sign_in = SignIn::handing(OLD, After::RenewsTo(NEW));
    let w = world(&sign_in);
    w.fake.answer(unauthorized());
    w.fake.answer(Answer::ok(r#"{"login":"octocat"}"#));
    let reply = plain(&w, &gh_get(&w, "/user"));
    assert_eq!(reply.status, 200, "{}", reply.text());
    assert_eq!(reply.text(), r#"{"login":"octocat"}"#);
    assert_eq!(w.fake.requests().len(), 2);
    assert_eq!(sent_with(&w, 0), format!("Bearer {OLD}"));
    assert_eq!(sent_with(&w, 1), format!("Bearer {NEW}"));
    assert_eq!(sign_in.refused(), [OLD.as_bytes().to_vec()]);
}

#[test]
fn a_second_401_is_not_retried_and_the_chat_is_told_the_sign_in_is_renewing_not_a_bare_401() {
    purlis_core::unsteered!();
    let sign_in = SignIn::handing(OLD, After::RenewsTo(NEW));
    let w = world(&sign_in);
    w.fake.answer(unauthorized());
    w.fake.answer(unauthorized());
    w.fake.answer(Answer::ok(r#"{"login":"never sent"}"#));
    let reply = plain(&w, &gh_get(&w, "/user"));
    assert_eq!(w.fake.requests().len(), 2, "one retry, and only one");
    assert_eq!(sign_in.refused().len(), 1, "one renewal, and only one");
    assert_eq!(reply.status, 503, "{}", reply.text());
    let text = reply.text();
    assert!(
        text.contains("purlis is renewing its sign-in to github.com"),
        "{text}"
    );
    // The renewal was made, so no wait is known: the route's own, a minute.
    assert_eq!(RENEWAL_RETRY, Duration::from_secs(60));
    assert!(text.contains("Try again in 60 seconds"), "{text}");
    assert!(!text.contains(OLD) && !text.contains(NEW), "{text}");
}

#[test]
fn a_credential_that_did_not_change_is_never_sent_again() {
    purlis_core::unsteered!();
    let sign_in = SignIn::handing(OLD, After::ClaimsRenewed);
    let w = world(&sign_in);
    w.fake.answer(unauthorized());
    w.fake.answer(Answer::ok(r#"{"login":"never sent"}"#));
    let reply = plain(&w, &gh_get(&w, "/user"));
    assert_eq!(
        w.fake.requests().len(),
        1,
        "the refused token is not sent twice"
    );
    assert_eq!(reply.status, 503, "{}", reply.text());
    assert!(
        reply.text().contains("Try again in 60 seconds"),
        "{}",
        reply.text()
    );
}

#[test]
fn a_credential_whose_renewal_cannot_be_made_now_sends_nothing_and_says_when_to_try_again() {
    purlis_core::unsteered!();
    let sign_in = Arc::new(SignIn::default());
    let w = world(&sign_in);
    let reply = plain(&w, &gh_get(&w, "/user"));
    assert!(
        w.fake.requests().is_empty(),
        "nothing goes out without a credential"
    );
    assert_eq!(reply.status, 503, "{}", reply.text());
    let text = reply.text();
    assert!(
        text.contains("purlis is renewing its sign-in to github.com"),
        "{text}"
    );
    assert!(text.contains("Try again in 42 seconds"), "{text}");
}

#[test]
fn git_is_told_in_its_own_words_when_a_fetch_meets_a_sign_in_that_is_renewing() {
    purlis_core::unsteered!();
    let sign_in = SignIn::handing(OLD, After::Waits);
    let w = world(&sign_in);
    let ca = purlis_core::forge::proxy::listener::ChatCa::new(&w.proxy.terminable_hosts(&w.chat))
        .unwrap();
    w.fake.answer(unauthorized());
    let request = format!(
        "GET /acme/app.git/info/refs?service=git-upload-pack HTTP/1.1\r\nHost: github.com\r\nAuthorization: {}\r\n\r\n",
        basic("x-access-token", w.sentinel.expose())
    );
    let reply = tls(&w, &ca, "github.com", 443, "github.com", request.as_bytes()).unwrap();
    assert_eq!(w.fake.requests().len(), 1);
    // `200` with an `ERR` line: git prints `fatal: remote error: <reason>`.
    assert_eq!(reply.status, 200, "{}", reply.text());
    let text = reply.text();
    assert!(text.contains("ERR "), "{text}");
    assert!(
        text.contains("purlis is renewing its sign-in to github.com"),
        "{text}"
    );
    assert!(!text.contains(OLD), "{text}");
}

#[test]
fn a_renewal_that_must_wait_sends_nothing_more_and_says_when_to_try_again() {
    purlis_core::unsteered!();
    let sign_in = SignIn::handing(OLD, After::Waits);
    let w = world(&sign_in);
    w.fake.answer(unauthorized());
    w.fake.answer(Answer::ok(r#"{"login":"never sent"}"#));
    let reply = plain(&w, &gh_get(&w, "/user"));
    assert_eq!(w.fake.requests().len(), 1, "nothing more is sent");
    assert_eq!(reply.status, 503, "{}", reply.text());
    assert!(
        reply.text().contains("Try again in 90 seconds"),
        "{}",
        reply.text()
    );
}

#[test]
fn a_token_nothing_can_renew_is_refused_as_no_sign_in_and_the_chat_is_not_told_to_wait() {
    purlis_core::unsteered!();
    let sign_in = SignIn::handing(OLD, After::Ends);
    let w = world(&sign_in);
    w.fake.answer(unauthorized());
    w.fake.answer(Answer::ok(r#"{"login":"never sent"}"#));
    let reply = plain(&w, &gh_get(&w, "/user"));
    assert_eq!(w.fake.requests().len(), 1, "nothing more is sent");
    assert_eq!(reply.status, 403, "{}", reply.text());
    let text = reply.text();
    assert!(text.contains("NoCredential"), "{text}");
    assert!(text.contains("Settings › You › Accounts"), "{text}");
    assert!(
        !text.contains("renewing") && !text.contains("Try again"),
        "{text}"
    );
}

#[test]
fn the_answer_to_the_request_sent_again_may_not_hold_the_refused_token_either() {
    purlis_core::unsteered!();
    let sign_in = SignIn::handing(OLD, After::RenewsTo(NEW));
    let w = world(&sign_in);
    w.fake.answer(unauthorized());
    w.fake.answer(Answer::ok(&format!(
        r#"{{"login":"octocat","was":"{OLD}"}}"#
    )));
    let reply = plain(&w, &gh_get(&w, "/user"));
    assert_eq!(w.fake.requests().len(), 2);
    assert!(!reply.text().contains(OLD), "{}", reply.text());
    assert_ne!(reply.status, 200, "{}", reply.text());
}

#[test]
fn a_push_too_large_to_send_again_is_told_in_gits_words_which_ref_waits() {
    purlis_core::unsteered!();
    let sign_in = SignIn::handing(OLD, After::RenewsTo(NEW));
    let w = world(&sign_in);
    let ca = purlis_core::forge::proxy::listener::ChatCa::new(&w.proxy.terminable_hosts(&w.chat))
        .unwrap();
    w.fake.answer(unauthorized());
    let line = format!(
        "{} {} refs/heads/feature\0 report-status side-band-64k agent=git/2",
        "0".repeat(40),
        "1".repeat(40)
    );
    let mut body = format!("{}0000PACK", pkt(&line)).into_bytes();
    body.resize((1 << 20) + 4096, b'.');
    let mut request = format!(
        "POST /acme/app.git/git-receive-pack HTTP/1.1\r\nHost: github.com\r\nAuthorization: {}\r\nContent-Type: application/x-git-receive-pack-request\r\nContent-Length: {}\r\n\r\n",
        basic("x-access-token", w.sentinel.expose()),
        body.len()
    )
    .into_bytes();
    request.extend_from_slice(&body);
    let reply = tls(&w, &ca, "github.com", 443, "github.com", &request).unwrap();
    assert_eq!(w.fake.requests().len(), 1, "too large to send again");
    assert_eq!(reply.status, 200, "{}", reply.text());
    let text = reply.text();
    assert!(text.contains("ng refs/heads/feature"), "{text}");
    assert!(text.contains("renewing"), "{text}");
    assert!(!text.contains(OLD) && !text.contains(NEW), "{text}");
}
