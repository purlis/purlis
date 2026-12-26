// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The desktop's routes in front of a stand-in forge** (#8288, #8734): the seams a test that
//! drives the window's own path to a runner gives [`super::install_for_a_test`]. The forge is
//! `crates/fake-forge` behind the app's own listener ([`super::prod::CoreListenerTo`], journey
//! J4's), the person's sign-in is a token in memory, the project records the one repository
//! `acme/app`, served from the clone the test names, and the runners' pairings are read from the
//! machine store the test's pools were added in, as the app reads them. On unix, where the
//! listener the tests put before a forge is built.

#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use purlis_core::forge::proxy::listener::{
    Upstream, UpstreamError, UpstreamRequest, UpstreamResponse,
};
use purlis_core::forge::proxy::{AllowedRepo, Credential, ForgeRepoId, Kind, TokenKind};

use super::{Credentials, Recorded, Repos, Seams, SignInFailure};

/// The person's sign-in, which only the stand-in forge may see.
pub(crate) const SIGN_IN: &str = "StandInFORGEtoken-8288";

/// The person's account on `github.com`.
const ACCOUNT: &str = "01STANDINACCOUNT";

/// The forge's id of `acme/app`.
pub(crate) const REPO_ID: u64 = 41;

/// What the stand-in forge refuses, where it refuses anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refusing {
    Nothing,
    /// `gh api user`: as a forge refuses an ended sign-in.
    Gh,
    /// Git's push to the repository: as a forge refuses a sign-in that may not push there.
    Push,
}

/// **The routes' seams over `fake`**, refusing what `refusing` says, the project's one repository
/// served from `clone`, the runners' pairings read from the machine store at `config`.
pub(crate) fn seams(
    fake: &Arc<fake_forge::FakeForge>,
    refusing: Refusing,
    clone: &Path,
    config: &Path,
) -> Seams {
    fake.expect_token(SIGN_IN);
    Seams {
        listener: Arc::new(super::prod::CoreListenerTo(Arc::new(Refuses {
            fake: Arc::clone(fake),
            refusing,
        }))),
        credentials: Arc::new(SignedIn),
        recorded: Arc::new(OneRepo {
            clone: clone.to_path_buf(),
            owned_under: None,
        }),
        runner_link: Arc::new(super::pairings::DesktopPairings::from_store(config)),
        ..Seams::stubs()
    }
}

/// **[`seams`], with a chat's push let by** (#10313): the gate that reads a push for CI files
/// passes every one, and a chat owns the branches the record under `config` says are its own, as
/// the app reads it. For a test of what a runner's chat pushes, not of that gate.
pub(crate) fn seams_that_push(
    fake: &Arc<fake_forge::FakeForge>,
    clone: &Path,
    config: &Path,
) -> Seams {
    Seams {
        recorded: Arc::new(OneRepo {
            clone: clone.to_path_buf(),
            owned_under: Some(config.to_path_buf()),
        }),
        held: Arc::new(LetsPushesBy),
        ..seams(fake, Refusing::Nothing, clone, config)
    }
}

/// A project that holds no acts, and whose pushes are not read for CI files.
struct LetsPushesBy;

impl super::HeldSinks for LetsPushesBy {
    fn sink(
        &self,
        _: &Path,
        _: Arc<dyn super::SessionOfRun>,
    ) -> Option<Box<dyn purlis_core::forge::proxy::HeldSink>> {
        None
    }
    fn push_gate(
        &self,
        _: &Path,
        _: Arc<dyn super::SessionOfRun>,
        _: Arc<purlis_core::forge::proxy::ForgeProxy>,
    ) -> Option<Arc<dyn super::PushGate>> {
        Some(Arc::new(purlis_core::forge::proxy::listener::ForwardAll))
    }
}

/// **[`seams`], with a listener that binds nothing** (#10230): for a test of which chats keep a
/// route, that sends nothing through one. `clone` is the project's one repository's.
pub(crate) fn seams_nothing_is_sent_through(clone: &Path) -> Seams {
    Seams {
        listener: Arc::new(BindsNothing),
        credentials: Arc::new(SignedIn),
        recorded: Arc::new(OneRepo {
            clone: clone.to_path_buf(),
            owned_under: None,
        }),
        ..Seams::stubs()
    }
}

/// A listener that is said to be bound, and is not.
struct BindsNothing;

impl super::Listener for BindsNothing {
    fn bind(
        &self,
        run: &str,
        dir: &Path,
        proxy: Arc<purlis_core::forge::proxy::ForgeProxy>,
        _push: Arc<dyn super::PushGate>,
    ) -> std::io::Result<super::Bound> {
        Ok(super::Bound {
            socket: dir.join("nothing.sock"),
            egress_url: "http://127.0.0.1:9/".to_owned(),
            ca: dir.join("ca.pem"),
            ca_pem: "PEM".to_owned(),
            door: std::net::SocketAddr::from(([127, 0, 0, 1], 9)),
            handoff: purlis_core::sandbox::egress::handoff::Secret::random()?,
            hosts: proxy.terminable_hosts(&purlis_core::forge::proxy::ChatId::new(run)),
            guard: Box::new(()),
        })
    }
    fn ready(&self) -> bool {
        true
    }
}

/// Whether `value`, an `Authorization` header's, carries the person's sign-in.
pub(crate) fn carries_the_sign_in(value: &str) -> bool {
    fake_forge::authorization_carries(value, SIGN_IN)
}

/// The stand-in forge, refusing what the case says: `fake-forge` answers everything else.
struct Refuses {
    fake: Arc<fake_forge::FakeForge>,
    refusing: Refusing,
}

impl Upstream for Refuses {
    fn send(&self, request: UpstreamRequest) -> Result<UpstreamResponse, UpstreamError> {
        let refused = match self.refusing {
            Refusing::Gh if request.url.ends_with("api.github.com/user") => Some(401),
            Refusing::Push if request.url.contains("service=git-receive-pack") => Some(403),
            Refusing::Nothing | Refusing::Gh | Refusing::Push => None,
        };
        let Some(status) = refused else {
            return self.fake.send(request);
        };
        let body = br#"{"message":"Refused by the stand-in forge"}"#.to_vec();
        Ok(UpstreamResponse {
            status,
            headers: vec![
                ("Content-Type".into(), "application/json".into()),
                ("Content-Length".into(), body.len().to_string()),
            ],
            body: Box::new(std::io::Cursor::new(body)),
        })
    }
}

/// The person's sign-in, in memory, where the app reads its keyring.
struct SignedIn;

impl Credentials for SignedIn {
    fn credential(&self, _: &str, account: &str) -> Result<Credential, SignInFailure> {
        Ok(Credential {
            token_kind: TokenKind::Oauth,
            secret: purlis_core::secrets::keyring::Secret::new(SIGN_IN.to_owned()),
            account: Some(account.to_owned()),
        })
    }
    fn check(&self, _: &str, _: &str) -> Result<(), SignInFailure> {
        Ok(())
    }
}

/// **The project's record of its repositories**: the stand-in's `acme/app`, served from the
/// workspace's clone, where the app reads its confirmed clones.
struct OneRepo {
    clone: PathBuf,
    /// The machine store whose record says which branches a chat owns: none, and no chat owns any.
    owned_under: Option<PathBuf>,
}

impl Recorded for OneRepo {
    fn repos(&self, _: &Path) -> Repos {
        Repos {
            allowed: vec![
                AllowedRepo::new(Kind::GitHub, "github.com", 443, "acme/app", "main")
                    .expect("acme/app is a repo")
                    .with_node_id("R_acme_app")
                    .with_forge_id(ForgeRepoId::for_a_test(REPO_ID)),
            ],
            left_out: Vec::new(),
        }
    }
    fn serving_clones(&self, _: &Path) -> Vec<(String, String, PathBuf)> {
        vec![(
            "github.com".to_owned(),
            "acme/app".to_owned(),
            self.clone.clone(),
        )]
    }
    fn own_tip(
        &self,
        project: &Path,
        chat: &str,
        host: &str,
        repo_id: u64,
        branch: &str,
    ) -> Option<purlis_core::forge::createdbranches::OwnedTip> {
        purlis_core::forge::createdbranches::owned_tip_for(
            self.owned_under.as_deref()?,
            &purlis_core::scaffold::planefile::id_to_hold_by(project).ok()?,
            chat,
            host,
            repo_id,
            branch,
            &|_| false,
        )
    }
    fn account(&self, _: &Path, host: &str) -> Option<String> {
        (host == "github.com").then(|| ACCOUNT.to_owned())
    }
}
