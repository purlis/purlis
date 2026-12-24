// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;
use crate::forge::transport::{Call, NoAnswer, Reply};

/// A forge whose one repo has this id now.
struct Now(u64);

impl Transport for Now {
    fn send(&self, _: &Forge, _: &Call) -> Result<Reply, NoAnswer> {
        let repo = format!(
            r#"{{"id":{},"full_name":"acme/app","default_branch":"main"}}"#,
            self.0
        );
        let mut reply = Reply::of(0, repo, String::new());
        reply.status = Some(200);
        Ok(reply)
    }

    fn check_auth(&self, _: &Forge) -> Result<(), ForgeError> {
        Ok(())
    }
}

/// A repo made at the path of one that was renamed is not sent the chat's code.
#[test]
fn a_push_goes_only_where_the_forge_still_has_the_very_repo_the_token_was_given_for() {
    let forge = Forge {
        kind: Kind::GitHub,
        host: "github.com".to_owned(),
    };
    let served = Served {
        kind: Kind::GitHub,
        host: "github.com".to_owned(),
        port: 443,
        path: "acme/app".to_owned(),
        repo_id: 7,
    };

    still_the_one(&Now(7), &forge, &served).unwrap();
    let why = still_the_one(&Now(8), &forge, &served).unwrap_err();
    assert!(why.contains("another repo"), "{why}");
}

/// The pushes they hold may be ones it refused for a secret.
#[test]
fn a_host_that_ended_mid_push_leaves_no_quarantine_to_the_next_and_a_live_one_stays() {
    crate::unsteered!();
    let config = tempfile::tempdir().unwrap();
    let left = quarantines(config.path()).join("quarantine-left");
    std::fs::create_dir_all(&left).unwrap();
    let gate = || HostGate::new(config.path(), "a", config.path(), "b", Path::new("/purlis"));

    gate();
    assert!(!left.exists());

    std::fs::create_dir_all(&left).unwrap();
    gate();
    assert!(left.exists(), "another run's of this host");
}
