// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A held folder is never removed** (A2.3, R-512, D2.6, C50, C53): over every order of a
//! chat's start and a mark, in a fixed order and never by a clock, a folder a started chat
//! stands in is never removed; and while who is open is `unknown` (the host has not answered,
//! as at the open sweep before the chats are back), every folder is kept and no mark is taken.

use purlis_core::dispatchplace::{HostUnknown, OpenChats};
use purlis_core::sweep::{Judge, Mode};

use super::super::super::support;
use super::super::swept_with;
use super::a_start_and_a_mark_never_both_proceed::{interleaved, orders};
use super::{cut, every, marks_in, project_state};

#[test]
fn a_held_folder_is_never_removed() {
    purlis_core::unsteered!();
    for (register, check) in orders() {
        let out = interleaved(register, check);
        assert!(
            !out.started || !out.removed,
            "({register:?}, {check:?}): a held folder was removed: {out:?}"
        );
    }
    // Who is open not known: the person's Remove and the open sweep each keep the folder.
    for mode in [
        Mode::You {
            judge: Judge::Finished,
        },
        Mode::Auto,
    ] {
        let f = support::plane_with_clone("api");
        let path = cut(&f, "done");
        let (_state, records) = project_state(&f);
        let unknown = || OpenChats {
            unknown: true,
            unknown_why: Some(HostUnknown::NotAnswered),
            ..OpenChats::nobody()
        };
        let (swept, said) = swept_with(&f.plane, every(&f), mode.clone(), &records, &unknown);
        assert!(path.is_dir(), "{mode:?}: {said:?}");
        assert!(swept.removed.is_empty(), "{mode:?}: {said:?}");
        assert_eq!(marks_in(&records, "done"), [], "{mode:?}: {said:?}");
    }
}
