// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! What a chat is told when [`PolicyMergeStance`] holds its merge. It enrols a chat with a proxy,
//! so it lives in a test module's own file.

use super::tests::{app_plane, commit, press};
use super::*;

/// What a chat refused a merge on the route of `stance` is told.
fn refused_merge_said(stance: PolicyMergeStance) -> String {
    use crate::forge::proxy::{
        AllowedRepo, ChatId, Credential, CredentialError, CredentialRequest, CredentialSource,
        ForgeProxy, Kind, NoObjects, Refusal, RequestHead,
    };
    struct NoneToGive;
    impl CredentialSource for NoneToGive {
        fn credential_for(&self, _: &CredentialRequest) -> Result<Credential, CredentialError> {
            Err(CredentialError::Unavailable)
        }
    }
    let proxy = ForgeProxy::new(Box::new(NoneToGive), Box::new(NoObjects))
        .with_merge_stance(std::sync::Arc::new(stance));
    let chat = ChatId::new("chat-1");
    let repo =
        AllowedRepo::new(Kind::GitHub, "github.com", 443, "acme/app", "main").expect("a repo");
    let sentinel = proxy.enrol(&chat, vec![repo]);
    let head = RequestHead::new(
        "PUT",
        "api.github.com",
        443,
        "/repos/acme/app/pulls/7/merge",
    );
    let headers = vec![(
        "Authorization".to_owned(),
        format!("Bearer {}", sentinel.expose()),
    )];
    proxy
        .refused_said(&chat, &head, &headers, Refusal::Merge)
        .expect("a sentence")
}

#[test]
fn a_merge_refused_for_a_waiting_policy_says_it_isnt_accepted_until_the_person_accepts_it() {
    let (root, _home) = app_plane("[policy]\nguards.merge = \"log\"\n");
    let waiting = refused_merge_said(PolicyMergeStance::of(root.path(), None));
    assert_eq!(
        waiting,
        format!(
            "A merge on `github.com/acme/app` was refused because {} Nobody was asked, so it \
             will not happen.",
            enforcement::unaccepted_said(enforcement::AcceptedOn::ThisMachine)
        )
    );
    // Accepted as `enforce`, the family is what holds it.
    commit(root.path(), "[policy]\nguards.merge = \"enforce\"\n");
    press(root.path());
    let held = refused_merge_said(PolicyMergeStance::of(root.path(), None));
    assert!(held.contains("isn't allowed by `guards.merge`"), "{held}");
}
