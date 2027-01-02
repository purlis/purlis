// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The desktop's routes in front of a stand-in forge** (#8288, #8734): the seams a test that
//! drives the window's own path to a runner gives [`super::install_for_a_test`]. The forge is
//! `crates/fake-forge` behind the app's own listener ([`super::prod::CoreListenerTo`], journey
//! J4's), the person's sign-in is a token in memory, the project records the one repository
//! `acme/app`, served from the clone the test names, and the runners' pairings are read from the
//! machine store the test's pools were added in, as the app reads them. A project the window
//! holds has its own merge stance, held acts and record too ([`seams_of_a_project`]). On unix,
//! where the listener the tests put before a forge is built.

#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use purlis_core::forge::Forge;
use purlis_core::forge::createdbranches::{
    AtMerge, CreatedBranch, HeadToMerge, NameHold, OwnedTip,
};
use purlis_core::forge::http::TokenSource;
use purlis_core::forge::proxy::listener::{
    Upstream, UpstreamError, UpstreamRequest, UpstreamResponse,
};
use purlis_core::forge::proxy::{AllowedRepo, Credential, ForgeRepoId, Kind, TokenKind};
use purlis_core::forge::transport::Transport;

use super::{Credentials, Recorded, Repos, Seams, SignInFailure};

/// The person's sign-in, which only the stand-in forge may see.
pub(crate) const SIGN_IN: &str = "StandInFORGEtoken-8288";

/// The person's account on `github.com`.
pub(crate) const ACCOUNT: &str = "01STANDINACCOUNT";

/// The forge's id of `acme/app`.
pub(crate) const REPO_ID: u64 = 41;

/// **Which of the fake's repositories the project records**: `acme/app` on its GitHub, or
/// `group/proj` on its GitLab, both read from the one bare repository.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct OnTheFake {
    pub(crate) kind: purlis_core::forge::Kind,
    pub(crate) host: &'static str,
    pub(crate) path: &'static str,
    /// The forge's id of it.
    pub(crate) repo_id: u64,
}

impl OnTheFake {
    pub(crate) const GITHUB: Self = Self {
        kind: purlis_core::forge::Kind::GitHub,
        host: "github.com",
        path: "acme/app",
        repo_id: REPO_ID,
    };
    pub(crate) const GITLAB: Self = Self {
        kind: purlis_core::forge::Kind::GitLab,
        host: "gitlab.com",
        path: "group/proj",
        repo_id: 42,
    };

    /// It as the run's proxy is given it.
    fn allowed(self) -> AllowedRepo {
        let kind = match self.kind {
            purlis_core::forge::Kind::GitHub => Kind::GitHub,
            purlis_core::forge::Kind::GitLab => Kind::GitLab,
        };
        let repo = AllowedRepo::new(kind, self.host, 443, self.path, "main")
            .expect("the fake's repository is a repo")
            .with_forge_id(ForgeRepoId::for_a_test(self.repo_id));
        match kind {
            Kind::GitHub => repo.with_node_id("R_acme_app"),
            Kind::GitLab => repo,
        }
    }
}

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
            at: OnTheFake::GITHUB,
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
            at: OnTheFake::GITHUB,
            clone: clone.to_path_buf(),
            owned_under: Some(config.to_path_buf()),
        }),
        held: Arc::new(LetsPushesBy),
        ..seams(fake, Refusing::Nothing, clone, config)
    }
}

/// **[`seams`], of a project the window holds** (#10642): `listener` in front of `fake`, `held` as
/// the project's held acts and push gate, `merges` as how its merges run, its one repository `at`
/// served from the clone beside it, the administrator's pin as the app reads it, the record of its
/// chats' branches the app's own under `config`, and what a request names asked of `fake`, as the
/// run's sign-in. The forge fails to take as many of the comments purlis posts as `comments` says.
pub(crate) fn seams_of_a_project(
    fake: &Arc<fake_forge::FakeForge>,
    listener: Arc<super::prod::CoreListenerKeeping>,
    (clone, at): (&Path, OnTheFake),
    config: &Path,
    held: Arc<dyn super::HeldSinks>,
    merges: super::MergesOf,
    comments: Arc<FailsComments>,
) -> Seams {
    let over = Arc::new(CommentsFail {
        fake: crate::mergeholds::journey::OverTheFake(Arc::clone(fake)),
        fails: comments,
    });
    Seams {
        listener,
        recorded: Arc::new(ItsRecord {
            served: OneRepo {
                at,
                clone: clone.to_path_buf(),
                owned_under: None,
            },
            record: super::prod::ConfirmedRecorded::new(config.to_path_buf()),
        }),
        held,
        merges,
        pin: Arc::new(|project| Arc::new(purlis_core::forge::pin::PolicyPin::of(project))),
        lookup: Arc::new(move |credentials| {
            let over = Arc::clone(&over);
            Arc::new(super::objects::ForgeLookup::over(
                credentials,
                Arc::new(move |_: &Forge, tokens: Arc<dyn TokenSource>| {
                    // Asked for as the forge's own transport would, so a run with no sign-in
                    // reads nothing here either.
                    tokens.token()?;
                    Ok(Arc::clone(&over) as Arc<dyn Transport>)
                }),
            ))
        }),
        ..seams(fake, Refusing::Nothing, clone, config)
    }
}

/// How many of the next comments sent the forge answers with a 502.
pub(crate) type FailsComments = std::sync::atomic::AtomicUsize;

/// The fake, but for the comments it fails to take.
struct CommentsFail {
    fake: crate::mergeholds::journey::OverTheFake,
    fails: Arc<FailsComments>,
}

impl Transport for CommentsFail {
    fn send(
        &self,
        forge: &Forge,
        call: &purlis_core::forge::transport::Call,
    ) -> Result<purlis_core::forge::transport::Reply, purlis_core::forge::transport::NoAnswer> {
        use std::sync::atomic::Ordering::SeqCst;
        let fails = call.path().ends_with("/comments")
            && self
                .fails
                .try_update(SeqCst, SeqCst, |left| left.checked_sub(1))
                .is_ok();
        if fails {
            return Ok(purlis_core::forge::http::reply_of_for_a_test(
                call,
                502,
                "{}".to_owned(),
                Vec::new(),
            ));
        }
        self.fake.send(forge, call)
    }

    fn check_auth(&self, forge: &Forge) -> Result<(), purlis_core::forge::ForgeError> {
        self.fake.check_auth(forge)
    }
}

/// **[`OneRepo`]'s repository, with the app's own record of the chats' branches**
/// ([`super::prod::ConfirmedRecorded`]): which chat pushed what, whose name is held, and which
/// running task's branch its parent merges. The sweep that frees ended chats' names
/// ([`Recorded::free_ended`]) is left out: it reads this machine's keyring and asks github.com.
struct ItsRecord {
    served: OneRepo,
    record: super::prod::ConfirmedRecorded,
}

impl Recorded for ItsRecord {
    fn repos(&self, project: &Path) -> Repos {
        self.served.repos(project)
    }
    fn serving_clones(&self, project: &Path) -> Vec<(String, String, PathBuf)> {
        self.served.serving_clones(project)
    }
    fn account(&self, project: &Path, host: &str) -> Option<String> {
        self.served.account(project, host)
    }
    fn own_tip(
        &self,
        project: &Path,
        chat: &str,
        host: &str,
        repo_id: u64,
        branch: &str,
    ) -> Option<OwnedTip> {
        self.record.own_tip(project, chat, host, repo_id, branch)
    }
    fn standing(
        &self,
        project: &Path,
        chat: &str,
        head: &HeadToMerge<'_>,
        open: &[purlis_core::reopen::Chat],
    ) -> AtMerge {
        self.record.standing(project, chat, head, open)
    }
    fn own_branches(&self, project: &Path, chat: &str, host: &str, repo_id: u64) -> Vec<String> {
        self.record.own_branches(project, chat, host, repo_id)
    }
    fn record_created(&self, project: &Path, chat: &str, created: &[CreatedBranch]) {
        self.record.record_created(project, chat, created);
    }
    fn forget_created(&self, project: &Path, chat: &str, gone: &[CreatedBranch]) {
        self.record.forget_created(project, chat, gone);
    }
    fn name_hold(
        &self,
        project: &Path,
        chat: &str,
        host: &str,
        repo_id: u64,
        branch: &str,
    ) -> Option<NameHold> {
        self.record.name_hold(project, chat, host, repo_id, branch)
    }
    fn branch_owner(&self, host: &str, repo_id: u64, branch: &str) -> Option<String> {
        self.record.branch_owner(host, repo_id, branch)
    }
    fn given_away(
        &self,
        project: &Path,
        open: &[purlis_core::reopen::Chat],
        chat: &str,
        at: (&str, u64, &str),
    ) -> Option<String> {
        self.record.given_away(project, open, chat, at)
    }
    fn holds_head(
        &self,
        project: &Path,
        chat: &str,
        host: &str,
        repo_id: u64,
        branch: &str,
        oid: &str,
    ) -> bool {
        self.record
            .holds_head(project, chat, host, repo_id, branch, oid)
    }
    fn vouch(
        &self,
        project: &Path,
        open: &[purlis_core::reopen::Chat],
        chat: &str,
        head: &HeadToMerge<'_>,
        said: &super::vouching::Said<'_>,
    ) -> Result<super::vouching::Vouched, super::vouching::NotVouched> {
        self.record.vouch(project, open, chat, head, said)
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

    /// It holds no chats, so no vouch counts.
    fn open_chats(&self, _: &Path) -> Option<Vec<purlis_core::reopen::Chat>> {
        None
    }
}

/// **[`seams`], with a listener that binds nothing** (#10230): for a test of which chats keep a
/// route, that sends nothing through one. `clone` is the project's one repository's.
pub(crate) fn seams_nothing_is_sent_through(clone: &Path) -> Seams {
    Seams {
        listener: Arc::new(BindsNothing),
        credentials: Arc::new(SignedIn),
        recorded: Arc::new(OneRepo {
            at: OnTheFake::GITHUB,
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

/// **The project's record of its repositories**: the stand-in's one, served from the
/// workspace's clone, where the app reads its confirmed clones.
struct OneRepo {
    at: OnTheFake,
    clone: PathBuf,
    /// The machine store whose record says which branches a chat owns: none, and no chat owns any.
    owned_under: Option<PathBuf>,
}

impl Recorded for OneRepo {
    fn repos(&self, _: &Path) -> Repos {
        Repos {
            allowed: vec![self.at.allowed()],
            left_out: Vec::new(),
        }
    }
    fn serving_clones(&self, _: &Path) -> Vec<(String, String, PathBuf)> {
        vec![(
            self.at.host.to_owned(),
            self.at.path.to_owned(),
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
        (host == self.at.host).then(|| ACCOUNT.to_owned())
    }
}
