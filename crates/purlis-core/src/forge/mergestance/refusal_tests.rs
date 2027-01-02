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

/// §3.1's first row (R-136): each way the route runs `guards.merge` as `enforce` holds a merge of
/// the chat's own head, pinned to it, for the person. The first is a project on the default
/// `watch`, which never opted in.
#[test]
fn a_chats_own_head_waits_for_the_person_wherever_the_route_enforces_merges() {
    let (root, _home) = app_plane("[policy]\ntemplate = \"watch\"\n");
    press(root.path());
    let carried = |chain: Option<&str>| {
        let floors = telling(ChatFloors::fixed(chain));
        own_head_is_carried(PolicyMergeStance::for_chat(root.path(), floors))
    };
    assert!(!carried(None), "watch, with no opt-in");
    commit(root.path(), "[policy]\nguards.merge = \"log\"\n");
    assert!(!carried(None), "opted in, not accepted");
    press(root.path());
    assert!(carried(None), "accepted");
    let strict = enforcement::Resolved::strict().spelled();
    assert!(!carried(Some(&strict)), "the chat's chain");
    commit(root.path(), "[policy]\nguards.merge = \"enforce\"\n");
    assert!(!carried(None), "the file's word");
}

/// R-017: a chat on a runner or a native host has a merge of its own head held in a project whose
/// person accepted `guards.merge` = `log` or `off`, which carries the same merge of a chat here.
/// Nothing but where it runs holds it: its chain is empty.
#[test]
fn a_chat_that_runs_elsewhere_has_its_merge_held_where_the_person_accepted_that_merges_go_through()
{
    for mode in ["log", "off"] {
        let (root, _home) = app_plane(&format!("[policy]\nguards.merge = \"{mode}\"\n"));
        press(root.path());
        let carried =
            |floors| own_head_is_carried(PolicyMergeStance::for_chat(root.path(), telling(floors)));
        assert!(carried(ChatFloors::fixed(None)), "{mode}: a chat here");
        assert!(!carried(ChatFloors::away(None)), "{mode}: a chat elsewhere");
    }
}

/// `floors`, with someone to tell of every merge.
pub(super) fn telling(floors: ChatFloors) -> ChatFloors {
    struct Tells;
    impl MergeTeller for Tells {
        fn can_tell(&self) -> bool {
            true
        }
        fn tell(&self, _: &str, _: &CarriedMerge<'_>, _: &MergeEnding) -> bool {
            true
        }
        fn will_queue(&self, _: &str, _: &CarriedMerge<'_>) -> Result<(), Unlisted> {
            Ok(())
        }
        fn queue_answered(&self, _: &str, _: &CarriedMerge<'_>, _: &MergeEnding) {}
    }
    ChatFloors {
        teller: std::sync::Arc::new(Tells),
        ..floors
    }
}

/// Whether the route of `stance` sends a merge of request 7 of `acme/app`, whose head the forge
/// keeps, the chat pushed itself and another chat vouched for, pinned to it.
fn own_head_is_carried(stance: PolicyMergeStance) -> bool {
    let pinned = format!(r#"{{"sha":"{}"}}"#, "1".repeat(40));
    let merge = ("PUT", "/repos/acme/app/pulls/7/merge", pinned.as_str());
    let out = sent_by_its_owner(stance, None, merge);
    matches!(out, crate::forge::proxy::Outcome::Forward(_))
}

/// What the route of `stance` does with `(method, target, body)` of chat `chat-1`, which pushed
/// the head of request 7 of `acme/app` itself, where another vouched for it, its held merges asked
/// of `asks`.
pub(super) fn sent_by_its_owner(
    stance: PolicyMergeStance,
    asks: Option<Box<dyn crate::forge::proxy::HeldSink>>,
    sent: (&str, &str, &str),
) -> crate::forge::proxy::Outcome {
    use crate::forge::createdbranches::{AtMerge, OwnedTip, Standing};
    let own = Standing::Own(OwnedTip {
        tip: "1".repeat(40),
        fast_forward_only: false,
        given: false,
    });
    let standing =
        std::sync::Arc::new(move |_: &crate::forge::createdbranches::HeadToMerge<'_>| {
            AtMerge::vouched_by(own.clone(), "01JB0000000000000000000009")
        });
    sent_where(stance, asks, standing, sent)
}

/// [`sent_by_its_owner`], where the app's records say `standing` of the chat and the request's
/// head: the branch `mine`, at `1` * 40.
pub(super) fn sent_where(
    stance: PolicyMergeStance,
    asks: Option<Box<dyn crate::forge::proxy::HeldSink>>,
    standing: crate::forge::proxy::MergeStanding,
    (method, target, body): (&str, &str, &str),
) -> crate::forge::proxy::Outcome {
    use crate::forge::proxy::{
        AllowedRepo, ChatId, Credential, CredentialError, CredentialRequest, CredentialSource,
        ForgeProxy, ForgeRepoId, Inbound, Kind, Node, ObjectRepo, PullHead, PullRef, RequestHead,
        TokenKind,
    };
    struct Signed;
    impl CredentialSource for Signed {
        fn credential_for(&self, _: &CredentialRequest) -> Result<Credential, CredentialError> {
            Ok(Credential {
                token_kind: TokenKind::Oauth,
                secret: crate::secrets::keyring::Secret::new("a-token".to_owned()),
                account: None,
            })
        }
    }
    struct Seven;
    impl ObjectRepo for Seven {
        fn repo_of(&self, _: Kind, _: &str, _: u16, id: &str) -> Option<Node> {
            (id == "PR_7").then(|| Node::new("acme/app", "PullRequest"))
        }
        fn pull_head(&self, _: Kind, _: &str, _: u16, _: PullRef<'_>) -> Option<PullHead> {
            Some(PullHead {
                repo: "acme/app".to_owned(),
                branch: "mine".to_owned(),
                oid: "1".repeat(40),
                deletes_on_merge: Some(false),
                number: Some(7),
                base_ref: Some("main".to_owned()),
            })
        }
    }
    let proxy = ForgeProxy::new(Box::new(Signed), Box::new(Seven))
        .with_standing(standing)
        .with_merge_stance(std::sync::Arc::new(stance));
    let proxy = match asks {
        Some(asks) => proxy.with_held(asks),
        None => proxy,
    };
    let chat = ChatId::new("chat-1");
    let repo = AllowedRepo::new(Kind::GitHub, "github.com", 443, "acme/app", "main")
        .expect("a repo")
        .with_forge_id(ForgeRepoId::for_a_test(7));
    let sentinel = proxy.enrol(&chat, vec![repo]);
    let head = RequestHead::new(method, "api.github.com", 443, target);
    proxy.handle(
        &chat,
        &Inbound {
            head: &head,
            headers: &[
                (
                    "Authorization".to_owned(),
                    format!("Bearer {}", sentinel.expose()),
                ),
                ("Content-Type".to_owned(), "application/json".to_owned()),
            ],
            body: body.as_bytes(),
        },
    )
}

/// #10664: a route nobody gave a teller tells nobody, so it carries no merge.
#[test]
fn a_route_with_nobody_to_tell_the_person_carries_no_merge() {
    let (root, _home) = app_plane("[policy]\nguards.merge = \"off\"\n");
    press(root.path());
    let stance = PolicyMergeStance::for_chat(root.path(), ChatFloors::fixed(None));
    assert!(!own_head_is_carried(stance));
}
