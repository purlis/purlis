// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **GitHub's "nothing to wait for" is its own GraphQL answer** (#10346): words it says with no
//! failing HTTP status. A failure whose page quotes those words is an error, over either
//! transport.

use std::sync::Arc;

use serde_json::json;

use super::{ENABLE, GitHub};
use crate::forge::backend::{Asker, Caller, Fixed, Requests};
use crate::forge::pr::{AutoMerge, Pr};
use crate::forge::transport::{Call, NoAnswer, Reply, Transport};
use crate::forge::{Forge, ForgeError, Kind};

/// A host whose repo allows auto-merge, and that answers the request for one with this reply.
struct Host(Reply);

impl Transport for Host {
    fn send(&self, _: &Forge, call: &Call) -> Result<Reply, NoAnswer> {
        if serde_json::to_string(&call.fields)
            .unwrap()
            .contains(ENABLE)
        {
            return Ok(self.0.clone());
        }
        let settings = json!({"data": {"repository": {
            "autoMergeAllowed": true, "squashMergeAllowed": true, "pullRequest": {"id": "PR_7"}}}});
        Ok(Reply::of(0, settings.to_string(), String::new()))
    }

    fn check_auth(&self, _: &Forge) -> Result<(), ForgeError> {
        Ok(())
    }
}

fn asked(answer: Reply) -> Result<AutoMerge, ForgeError> {
    let pr = Pr {
        number: 7,
        url: String::new(),
    };
    GitHub(Asker {
        forge: Forge::default_of(Kind::GitHub),
        transports: Arc::new(Fixed(Arc::new(Host(answer)))),
    })
    .request_auto_merge(&Caller::command(), "acme/api", &pr, "abc")
}

fn refused(status: Option<u16>, err: String) -> Reply {
    Reply {
        status,
        ..Reply::of(1, String::new(), err)
    }
}

const NOTHING_TO_WAIT_FOR: [&str; 3] = [
    "Pull request is in clean status",
    "Pull request is in unstable status",
    "Pull request Protected branch rules not configured for this branch",
];
const NOT_ALLOWED: &str = "Pull request Auto merge is not allowed for this repository";

#[test]
fn github_s_own_words_with_no_failing_status_leave_the_request_unqueued() {
    for words in NOTHING_TO_WAIT_FOR {
        for answer in [
            refused(None, format!("gh: {words}\n")),
            refused(Some(200), format!("GraphQL: {words}")),
        ] {
            let got = asked(answer);
            assert!(
                matches!(got, Ok(AutoMerge::NotQueued(_))),
                "{words}: {got:?}"
            );
        }
    }
    let got = asked(refused(None, format!("gh: {NOT_ALLOWED}\n")));
    assert!(matches!(got, Ok(AutoMerge::Unavailable(_))), "{got:?}");
}

#[test]
fn a_failure_that_quotes_github_s_words_is_an_error() {
    let mut wrong = Vec::new();
    for words in NOTHING_TO_WAIT_FOR.into_iter().chain([NOT_ALLOWED]) {
        for answer in [
            refused(None, format!("gh: upstream said {words} (HTTP 502)\n")),
            refused(None, format!("gh: {words}\ngh: HTTP 502\n")),
            refused(Some(502), format!("upstream said {words} (HTTP 502)")),
        ] {
            let got = asked(answer.clone());
            if got.is_ok() {
                wrong.push(format!("{answer:?}: {got:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
