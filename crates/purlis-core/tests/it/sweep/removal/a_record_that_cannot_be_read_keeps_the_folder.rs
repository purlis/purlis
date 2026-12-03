// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A record that cannot be read keeps the folder** (fail closed, D26.11): where whether
//! another removal has the folder cannot be read at step 3, under the claims lock, no mark is
//! taken, nothing moves, and the removal is refused with why.

use std::sync::atomic::{AtomicUsize, Ordering};

use purlis_core::dispatchplace::OpenChats;
use purlis_core::sweep::{Because, Memory, Removal};

use super::super::super::support;
use super::super::swept_with;
use super::{cut, every, kinds_of, you};

#[test]
fn a_record_that_cannot_be_read_keeps_the_folder() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let done = cut(&f, "done");
    let records = Memory::new().unwrap();
    let asks = AtomicUsize::new(0);
    // The run reads as it always does; from the ask just before its mark, the records do not.
    let open = || {
        if asks.fetch_add(1, Ordering::SeqCst) == 1 {
            records.unreadable();
        }
        OpenChats::nobody()
    };
    let (swept, said) = swept_with(&f.plane, every(&f), you(), &records, &open);
    let said = format!("{}\n{swept:?}", said.join("\n"));
    assert!(done.is_dir(), "{said}");
    assert!(swept.removed.is_empty(), "{said}");
    assert!(
        swept.proposed.iter().any(|(at, how)| at.piece == "done"
            && matches!(how, Removal::Proposed(Because::StateUnwritable(_)))),
        "{said}"
    );
    assert_eq!(kinds_of(&records, "done"), [], "{said}");
}
