// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **`AppHeldSinks::context_of`, at its own seam** (#8959; journey J4 makes its push gate's
//! context with no window): for the project the window holds, the held acts' context is made of
//! that project, the config root, the chats' sessions and the object caches' folder, linked to
//! the project held, and put in place: from then on the project's held acts have a sink, and read
//! the second sign-in a held CI-file push waits on through it. What is left of `context_of` is
//! the lookup of the project in the window's `Planes` and of the config root.

use std::sync::Arc;

use purlis_core::forge::proxy::ChatId;
use purlis_core::heldact::HeldContext as _;

use super::*;
use crate::forgeroute::ChatSession;

/// The route's sessions: run `run-a` is chat 5.
struct Sessions(std::path::PathBuf);

impl crate::forgeroute::SessionOfRun for Sessions {
    fn session(&self, run: &str) -> Option<ChatSession> {
        (run == "run-a").then(|| ChatSession::new(&self.0, 5))
    }

    fn is_open(&self, session: &ChatSession) -> bool {
        *session == ChatSession::new(&self.0, 5)
    }
}

#[test]
fn a_projects_held_acts_read_the_context_made_for_it_from_the_moment_it_is_put_in_place() {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let planes = planes_on(&host);
    let id = planes.open(&plane.root);
    let held = planes.held(&id).expect("held");
    assert!(
        crate::forgewiring::sink_of(&held).is_none(),
        "no context, no sink"
    );
    assert!(!held.held_acts().checks_sign_ins());

    let config = tempfile::tempdir().unwrap();
    let caches = tempfile::tempdir().unwrap();
    let context = crate::forgewiring::context_in(
        &held,
        held.root(),
        config.path().to_owned(),
        Arc::new(Sessions(held.root().to_path_buf())),
        Arc::new(crate::forgewiring::Quarantines::default()),
        Some(caches.path().to_owned()),
    );

    let (project, config_root, cache_parent, of) = context.made_of();
    assert_eq!(project, held.root());
    assert_eq!(config_root, config.path());
    assert_eq!(cache_parent.as_deref(), Some(caches.path()));
    assert!(
        of.is_some_and(|of| Arc::ptr_eq(&of, &held)),
        "linked to the project held"
    );
    assert_eq!(context.session(&ChatId::new("run-a")), Some(5));
    assert_eq!(context.session(&ChatId::new("run-b")), None);
    assert!(context.attended(), "the window holds the project");
    assert!(
        crate::forgewiring::sink_of(&held).is_some(),
        "the project's held acts have a sink"
    );
    assert!(held.held_acts().checks_sign_ins());
}
