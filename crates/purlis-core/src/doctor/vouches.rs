// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! `vouches`: the record of the vouches chats gave for a request's head, when it can't be read
//! (#10504, [`crate::forge::requestvouch`]). **Shown only then**: a record that reads, or that is
//! not there, has nothing to report. In the preflight too, since it holds merges in every
//! project of this machine until the person sets it aside. One file read.

use super::fix::{FixId, vouches_aside};
use super::{Doctor, Row};
use crate::forge::requestvouch;

const NAME: &str = "vouches";

pub(super) fn vouches(d: &Doctor) -> Option<Row> {
    let unread = requestvouch::unread(d.vouches.as_ref()?)?;
    let line = unread
        .line
        .map(|line| format!(" (line {line})"))
        .unwrap_or_default();
    Some(
        Row::warn(
            NAME,
            format!(
                "purlis can't read `{}`{line}. Merges that need a vouch are held.",
                super::short_path(&unread.path)
            ),
            format!(
                "Setting it aside drops every recorded vouch, including every \"not ready\". \
                 Merges that need one are refused until a chat vouches again. To set it aside, \
                 {}.",
                vouches_aside::HOW
            ),
        )
        .fixed_by(FixId::SetVouchesAside),
    )
}
