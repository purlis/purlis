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

/// Says which repo is read ahead.
struct Ahead(&'static str, std::sync::mpsc::Sender<&'static str>);

impl BaseObjects for Ahead {
    fn fetch(&self, _: &Path, _: &HeadSha) -> Result<(), String> {
        Err("no push is read here".to_owned())
    }

    fn warm(&self) {
        self.1.send(self.0).unwrap();
    }
}

struct Unasked;

impl WorkflowTransports for Unasked {
    fn with(&self, _: &Forge, _: &Secret) -> Result<Arc<dyn Transport>, String> {
        Err("no CI file is sent here".to_owned())
    }
}

/// Until a repo is read once, each push to it is refused. One the token no longer reads is passed.
#[test]
fn a_gate_reads_each_repo_of_the_token_ahead_of_any_push() {
    crate::unsteered!();
    let config = tempfile::tempdir().unwrap();
    let repo = |path: &str, repo_id| credential::HostRepo {
        path: path.to_owned(),
        repo_id,
        default_branch: "main".to_owned(),
        node_id: None,
    };
    let given = credential::Given {
        project: "01JGFJJZ000000000000000000".to_owned(),
        kind: "github".to_owned(),
        host: "github.com".to_owned(),
        // Of a fine-grained token's shape, and worth nothing.
        token: credential::Token::new(format!("{}{}", "github_pat_", "a".repeat(82))),
        repos: vec![
            repo("acme/app", 7),
            repo("acme/gone", 8),
            repo("acme/site", 9),
        ],
    };
    let project = given.project.clone();
    credential::set(config.path(), given).unwrap();
    let (says, heard) = std::sync::mpsc::channel();
    let says = Mutex::new(says);
    let gate = HostGate::reaching(
        config.path(),
        &project,
        config.path(),
        "a-chat",
        Arc::new(move |served, _| {
            let path = match served.repo_id {
                7 => "acme/app",
                9 => "acme/site",
                _ => return Err("the forge has no such repo".to_owned()),
            };
            let forge = Forge {
                kind: served.kind,
                host: served.host.clone(),
            };
            let api = Arc::new(Now(served.repo_id));
            let held = held_forge(forge, api, Arc::new(NoClone), Arc::new(Unasked), None);
            let ahead = Ahead(path, says.lock().unwrap().clone());
            Ok((held, Box::new(ahead)))
        }),
    );

    gate.warm();

    let next = || heard.recv_timeout(Duration::from_secs(10));
    assert_eq!(next(), Ok("acme/app"));
    assert_eq!(next(), Ok("acme/site"));
}
