// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::sync::{Arc, Mutex};

use super::*;

/// **A pool that fails to warm leaves the next one to warm** (#7866): each is tried.
#[test]
fn a_pool_that_does_not_warm_leaves_the_next_to_warm() {
    let image = purlis_core::dockerpool::Image::pinned(
        "ghcr.io/purlis/purlis-runner@sha256:\
         0000000000000000000000000000000000000000000000000000000000000000",
    )
    .unwrap();
    let pools: Vec<Pool> = ["first", "second"]
        .into_iter()
        .map(|name| Pool::new(name, image.clone(), purlis_core::runners::Set::default()).unwrap())
        .collect();
    let tried = Arc::new(Mutex::new(Vec::new()));
    warm_each(&pools, &|pool| {
        tried.lock().unwrap().push(pool.name().to_owned());
        Err("the machine did not answer".to_owned())
    });
    assert_eq!(*tried.lock().unwrap(), ["first", "second"]);
}
