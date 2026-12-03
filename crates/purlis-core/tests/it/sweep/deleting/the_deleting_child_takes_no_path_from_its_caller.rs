// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **B-6: the child takes no path**: its one argument is the mark's id. A state folder passed
//! beside it, a path alone, or an id that is no ULID is refused; given the id alone it finds the
//! clone's `<state>` and the project's state folder itself, and a state whose `root` names
//! another project is refused.

use std::ffi::OsString;

use purlis_core::sweep::child::{self, Refused};
use purlis_core::sweep::deleter::HeldWalk;
use purlis_core::sweep::{Ended, Limits};

use super::Bench;

#[test]
fn the_deleting_child_takes_no_path_from_its_caller() {
    purlis_core::unsteered!();
    let bench = Bench::new(&["done"]);
    let (_, mark) = bench.remove("done");
    let id = OsString::from(mark.to_string());
    let run = |args: &[OsString]| {
        child::run(
            Some(&bench.data),
            args,
            &HeldWalk::new(),
            &Limits::default(),
            jiff::Timestamp::now(),
        )
    };

    for args in [
        vec![id.clone(), bench.state.clone().into_os_string()],
        vec![bench.state.clone().into_os_string()],
        vec![OsString::from("not-a-ulid")],
        vec![],
    ] {
        let out = run(&args);
        assert_eq!(out.code, child::USAGE, "{args:?}: {}", out.said);
        assert!(bench.entry(mark, "done").is_dir(), "{args:?}");
    }
    assert!(matches!(child::mark_of(std::slice::from_ref(&id)), Ok(m) if m == mark));

    let found = child::find(&bench.data, mark).unwrap();
    assert_eq!(found.state, bench.state);
    assert_eq!(found.plane, bench.plane);
    assert_eq!(found.project_state, bench.project_state);

    // A state whose root names another project: refused, nothing deleted.
    let root = bench.state.join(purlis_core::appstate::ROOT_FILE);
    let was = std::fs::read_to_string(&root).unwrap();
    std::fs::write(&root, "/somewhere/else\n").unwrap();
    assert!(matches!(
        child::find(&bench.data, mark),
        Err(Refused::NotThisProject { .. })
    ));
    assert_eq!(run(std::slice::from_ref(&id)).code, child::REFUSED);
    assert!(bench.entry(mark, "done").is_dir());
    std::fs::write(&root, was).unwrap();

    let out = run(&[id]);
    assert!(matches!(out.ended, Some(Ended::Deleted(_))), "{out:?}");
}
