// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A merge the forge route holds reaches the window through the project's own `Held`**
//! (#9728, #9752): the route hands the app a pinned enqueue as `ProjectContext::merge` does
//! (`mergeholds::handed` on the project's `Held`), the app reads the request from the fake forge
//! (`crates/fake-forge`) and raises its ask, and the ask is in the registry the ✋, the window's
//! Asks and the notifier read, named in the chat's 403 as its row there draws it.
//!
//! The project, its chat, its rate and its Chat log are the app's own; only the forge the
//! project reads requests from is the fake (`MergeHolds::forge_over_for_a_test`).

use std::sync::Arc;

use fake_forge::FakeForge;
use purlis_core::heldact::Requested;
use purlis_core::hookwire::{Answer, MergeAsk};
use purlis_core::mergehold::{HeadSha, LandAs, Repo};
use serde_json::{Value, json};

use super::*;
use crate::mergeholds::journey::{OverTheFake, git};

#[test]
fn a_held_enqueue_the_route_hands_over_is_in_the_windows_asks_through_the_projects_held() {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, chat) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    // The project's clone of the fake's `acme/app`, which its inventory lists.
    let clone = held.root().join("repos").join("app");
    std::fs::create_dir_all(&clone).unwrap();
    git(&clone, &["init", "-q"]);
    git(
        &clone,
        &["remote", "add", "origin", "https://github.com/acme/app.git"],
    );
    let inventory = purlis_core::inventory::path(held.root());
    std::fs::create_dir_all(inventory.parent().unwrap()).unwrap();
    let row = json!({"path_with_namespace": "acme/app", "forge": "github",
                     "web_url": "https://github.com/acme/app"});
    std::fs::write(inventory, json!({"repos": [row]}).to_string()).unwrap();
    let forge_dir = tempfile::tempdir().unwrap();
    let fake = FakeForge::new(&std::fs::canonicalize(forge_dir.path()).unwrap());
    fake.merge_queue().require("main");
    let over = Arc::new(OverTheFake(fake.clone()));
    held.merge_holds().forge_over_for_a_test(over.clone());
    // A pull request into main, worked out clean.
    let head = fake.push_from_elsewhere("parser", "parser.rs", "fn parse() {}\n");
    let body = json!({"head": "parser", "base": "main", "title": "Add the parser"});
    let (status, out) = over.ask(
        "POST",
        "https://api.github.com/repos/acme/app/pulls",
        Some(&body),
    );
    assert_eq!(status, 201, "{out}");
    let number = serde_json::from_str::<Value>(&out).unwrap()["number"]
        .as_u64()
        .unwrap();
    let url = format!("https://api.github.com/repos/acme/app/pulls/{number}");
    over.ask("GET", &url, None);
    fake.clock().advance(std::time::Duration::from_secs(1));
    over.ask("GET", &url, None);
    let Requested::Merge(request) = Requested::land_of(
        Repo::try_from("acme/app").unwrap(),
        number,
        LandAs::Enqueue,
        HeadSha::try_from(head.clone()).unwrap(),
    ) else {
        unreachable!("a land is a merge request")
    };
    let ask = MergeAsk {
        chat,
        request: request.clone(),
        cwd: clone.display().to_string(),
    };

    let answered = crate::mergeholds::handed(&held.weak(), &ask, None);
    let said = crate::mergeholds::route_said(&request, &answered);

    assert!(matches!(answered, Answer::MergeHeld { .. }), "{answered:?}");
    let row = format!(
        "Enqueue request {number} of acme/app at {} in the merge queue?",
        &head[..12]
    );
    let asks = crate::asking::counted(&held).asks;
    let listed = asks
        .iter()
        .find(|one| one.session == chat && one.says == row)
        .unwrap_or_else(|| panic!("the held enqueue is not in Asks: {asks:?}"));
    assert!(
        said.ends_with(&format!("The ask in Asks reads: \"{}\"", listed.says)),
        "the 403 names the ask the window lists: {said}"
    );
    assert!(
        fake.merge_queue().entries("main").is_empty(),
        "nothing is queued before the person presses"
    );
}
