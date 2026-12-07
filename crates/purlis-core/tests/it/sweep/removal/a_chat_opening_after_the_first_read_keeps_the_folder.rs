// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A chat opening after the first read keeps the folder** (R-070): who is open is read again
//! for each folder before its mark, so a chat that opens in a folder after the run's reading
//! keeps it, with no mark taken; a host that did not answer keeps it the same way (fail
//! closed), and so does a chat with no id beside a claim whose chat is not open by its id
//! (#8867).

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use purlis_core::dispatchplace::{HostUnknown, OpenChats};
use purlis_core::sweep::{Memory, StepKind};

use super::super::super::support;
use super::super::swept_with;
use super::{claimed_by_a_chat_not_open, cut, every, kinds_of, standing_in, you};

/// Runs a Remove of the one folder `done`, `later` saying who is open from the second ask on
/// (the run's reading asks first); whether it was kept, the steps of its marks, and what was
/// said.
fn opened_later(later: fn(&Path) -> OpenChats) -> (bool, Vec<StepKind>, String) {
    opened_later_claimed(later, false)
}

/// [`opened_later`], the folder first `claimed` by a chat no app names as open where asked.
fn opened_later_claimed(
    later: fn(&Path) -> OpenChats,
    claimed: bool,
) -> (bool, Vec<StepKind>, String) {
    let f = support::plane_with_clone("api");
    let done = cut(&f, "done");
    if claimed {
        claimed_by_a_chat_not_open(&f, "done");
    }
    let records = Memory::new().unwrap();
    let asks = AtomicUsize::new(0);
    let open = || {
        if asks.fetch_add(1, Ordering::SeqCst) == 0 {
            OpenChats::nobody()
        } else {
            later(&done)
        }
    };
    let (swept, said) = swept_with(&f.plane, every(&f), you(), &records, &open);
    let said = format!("{}\n{swept:?}", said.join("\n"));
    assert!(asks.load(Ordering::SeqCst) >= 2, "asked again: {said}");
    (
        done.is_dir() && swept.removed.is_empty(),
        kinds_of(&records, "done"),
        said,
    )
}

#[test]
fn a_chat_opening_after_the_first_read_keeps_the_folder() {
    purlis_core::unsteered!();
    let (kept, marks, said) = opened_later(standing_in);
    assert!(kept, "{said}");
    assert_eq!(marks, [], "kept at step 2, before any mark: {said}");
}

#[test]
fn a_sweep_keeps_a_claimed_folder_when_a_chat_with_no_id_opens_after_the_first_read() {
    // The claim's chat is not open by id, so the first read finds nothing holding it; the chat
    // with no id that opens after may be the one that claimed it.
    purlis_core::unsteered!();
    let (kept, marks, said) = opened_later_claimed(
        |_| OpenChats {
            unnamed: true,
            ..OpenChats::nobody()
        },
        true,
    );
    assert!(kept, "{said}");
    assert_eq!(marks, [], "{said}");
}

#[test]
fn a_sweep_removes_an_unclaimed_folder_beside_a_chat_with_no_id() {
    // #8867: a chat with no id open held every folder, so prune removed none. It holds only a
    // folder it stands in or a claim could name it the holder of: neither is so here.
    purlis_core::unsteered!();
    let (kept, marks, said) = opened_later(|_| OpenChats {
        unnamed: true,
        ..OpenChats::nobody()
    });
    assert!(!kept, "{said}");
    assert_eq!(
        marks,
        [
            StepKind::Marked,
            StepKind::GitRemoving,
            StepKind::Branch,
            StepKind::Removed
        ],
        "{said}"
    );
}

#[test]
fn a_sweep_keeps_a_folder_when_the_host_stops_answering_after_the_first_read() {
    purlis_core::unsteered!();
    let (kept, marks, said) = opened_later(|_| OpenChats {
        unknown: true,
        unknown_why: Some(HostUnknown::NotAnswered),
        ..OpenChats::nobody()
    });
    assert!(kept, "{said}");
    assert_eq!(marks, [], "{said}");
}

#[test]
fn a_sweep_removes_the_folder_when_nobody_opens_it() {
    // The control: the same run, nobody opening, removes it.
    purlis_core::unsteered!();
    let (kept, marks, said) = opened_later(|_| OpenChats::nobody());
    assert!(!kept, "{said}");
    assert_eq!(
        marks,
        [
            StepKind::Marked,
            StepKind::GitRemoving,
            StepKind::Branch,
            StepKind::Removed
        ],
        "{said}"
    );
}
