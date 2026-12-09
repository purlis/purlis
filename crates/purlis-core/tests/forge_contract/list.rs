// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The contract case `list` (W2, #735): a repo's items as the item cache takes them, from a
//! first fill bounded by ruling P5. GitHub lists them (W2a); GitLab refuses until W2b, and this
//! case pins the refusal so W2b has to move it.

use purlis_core::forge::backend::{ItemPage, Since};
use purlis_core::work::cache::{Cached, CachedMilestone};

use super::*;

/// When the recorded first fill runs: its cut-off is 2026-09-10, 90 days before.
const NOW: &str = "2026-12-09T00:00:00Z";

pub fn list(kind: &str, how: How) {
    let Some(over) = over(kind, "list", how) else {
        return;
    };
    let path = over.scene.path("api");
    let now = match how {
        How::Live => jiff::Timestamp::now(),
        _ => NOW.parse().unwrap(),
    };
    let read = over.backend.list(&over.caller, &path, Since::First { now });
    if kind == "gitlab" {
        let refused = read.expect_err("GitLab lists no items until W2b");
        assert!(
            refused.to_string().contains("does not list the items"),
            "{refused}"
        );
        spent(&over);
        return;
    }
    let read = read.expect("GitHub lists the repo's items");
    if let How::Live = how {
        // Whatever the fixture holds: issues of the repo, never a pull request, each open or
        // changed since the cut-off.
        let cutoff = now - jiff::SignedDuration::from_hours(90 * 24);
        let page = format!("https://{}/{path}/issues/", over.host);
        for item in &read.items {
            assert!(item.url.starts_with(&page), "{item:?}");
            assert!(
                item.state == work::State::Open || item.updated_at >= cutoff,
                "{item:?}"
            );
        }
        spent(&over);
        return;
    }
    let scene = &over.scene;
    let item = |number: u64, title: &str, state, at: &str| Cached {
        key: work::TrackerKey::parse(&scene.issue_key(number)).unwrap(),
        title: title.into(),
        state,
        labels: Vec::new(),
        milestone: None,
        assignees: Vec::new(),
        updated_at: at.parse().unwrap(),
        url: scene.issue_url(number),
    };
    // The open issue changed before the cut-off, with its labels, milestone and assignees;
    // then what changed since the cut-off, open and closed alike. The pull requests both
    // listings hold are no item, and the last one moves the cursor all the same.
    let mut old = item(
        3,
        "Port the picker",
        work::State::Open,
        "2026-03-01T10:00:00Z",
    );
    old.labels = vec!["bug".into()];
    old.milestone = Some(CachedMilestone {
        title: "M4".into(),
        due: Some(jiff::civil::date(2026, 12, 1)),
    });
    old.assignees = vec!["octocat".into()];
    assert_eq!(
        read,
        ItemPage {
            items: vec![
                old,
                item(
                    9,
                    "The picker crashes on an empty list",
                    work::State::Closed,
                    "2026-10-02T12:00:00Z"
                ),
                item(12, "Picker keys", work::State::Open, "2026-11-20T09:00:00Z"),
            ],
            cursor: "2026-11-25T00:00:00Z".into(),
            more: false,
            skipped: 0,
        }
    );
    spent(&over);
}
