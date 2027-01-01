// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;

#[test]
fn every_request_a_line_names_is_named_with_its_forge() {
    // R-163: what the forge calls it is said of each, so each keeps the forge.
    let why = |commits| {
        of_commits(
            commits,
            || "gitlab".to_owned(),
            |number| format!("release-{number}"),
        )
    };
    let forge = || "gitlab".to_owned();
    assert_eq!(
        why(Commits::InMergedRequest(7)),
        RemovedWhy::PrMerged {
            number: 7,
            forge: forge()
        }
    );
    assert_eq!(
        why(Commits::InRequestMergedElsewhere(8)),
        RemovedWhy::MergedElsewhere {
            number: 8,
            into: "release-8".to_owned(),
            forge: forge()
        }
    );
    assert_eq!(
        why(Commits::InClosedRequestOnOrigin(9)),
        RemovedWhy::ClosedPushed {
            number: 9,
            forge: forge()
        }
    );
}
