// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;
use crate::forge::Kind;
use crate::forge::pr::{Request as Pull, State};

fn pull(number: u64, state: State) -> Pull {
    Pull {
        number,
        url: format!("https://github.com/o/r/pull/{number}"),
        state,
        head: "a".repeat(40),
    }
}

#[test]
fn an_open_request_carries_its_number_and_no_request_reads_none() {
    // Dormancy needs to tell an open request from none (design §6.1, R-269).
    assert_eq!(
        read(Kind::GitHub, Ok(Some(pull(8005, State::Open)))),
        Request::Open { number: 8005 }
    );
    assert_eq!(read(Kind::GitHub, Ok(None)), Request::None);

    // A merged and a closed request read as before, with the ref their forge keeps the head at.
    assert_eq!(
        read(
            Kind::GitHub,
            Ok(Some(pull(7, State::Merged { commit: None })))
        ),
        Request::Merged {
            number: 7,
            head: "a".repeat(40),
            head_ref: "refs/pull/7/head".to_owned(),
        }
    );
    assert_eq!(
        read(Kind::GitLab, Ok(Some(pull(9, State::Closed)))),
        Request::Closed {
            number: 9,
            head: "a".repeat(40),
            head_ref: "refs/merge-requests/9/head".to_owned(),
        }
    );
    assert_eq!(
        read(
            Kind::GitHub,
            Err(crate::forge::ForgeError::new("offline".to_owned()))
        ),
        Request::Unasked("offline".to_owned())
    );
}
