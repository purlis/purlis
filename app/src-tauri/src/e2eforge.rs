// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The recorded forge the scenario runs sign in to and list from** (#1818, spec #1810's first
//! seam). Only the `e2e` build has this module.
//!
//! A scenario spec cannot reach github.com, and must not. So in the `e2e` build, when the run's
//! environment names a recording file ([`RECORDED_FORGE`], written by `e2e/recordedForge.ts`),
//! the window's native forge calls and its token sign-in's check are answered from that file
//! instead of over HTTPS, in the `forge_contract` recordings' own format
//! ([`purlis_core::forge::recorded`]). The file is read afresh for every request, so a spec can
//! write it after the app started, and each exchange answers as often as it is asked: the page
//! lists again each time it is drawn.
//!
//! Everything else is the shipped path: the token goes to the account store and its keyring item
//! (the fenced build's stub), the sign-ins are handed over through the host's scope, and every
//! call is routed and metered by the resolver. A call nobody recorded is refused, naming it.
//!
//! **A served forge** (#9501): where the run also names a file ([`SERVED_FORGE`], written by
//! `fake-harness --serve-forge` for `e2e/servedForge.ts`) and that file names a server's root, a
//! call is sent there instead, over the shipped native transport ([`Http`]) with the sign-in's
//! token: the fake forge (`crates/fake-forge`), which keeps state as a forge does, so a push opens
//! a request, its CI runs and a merge closes the issue. The file is read for each call, so a spec
//! starts and ends its server while the app runs, and every other spec keeps the recording.

use std::path::PathBuf;
use std::sync::Arc;

use purlis_core::forge::Kind;
use purlis_core::forge::backend::ForgeBackend;
use purlis_core::forge::http::{ApiRoot, Http, TokenSource};
use purlis_core::forge::oauth::Endpoints;
use purlis_core::forge::pr::Repo;
use purlis_core::forge::recorded::Recorded;
use purlis_core::forge::registration::{Flow, Registration};
use purlis_core::forge::transport::{Call, NoAnswer, Reply, Transport};
use purlis_core::forge::{Forge, ForgeError};

/// The variable a scenario run sets to the file its recorded forge answers from.
/// `e2e/recordedForge.test.ts` holds the spec's spelling to this one.
pub(crate) const RECORDED_FORGE: &str = "PURLIS_E2E_RECORDED_FORGE";

/// The variable a scenario run sets to the file naming its fake forge
/// (`THE_RUNS_FAKE_FORGE` in `e2e/harness.ts`, written by `e2e/fakeGitLab.ts`).
pub(crate) const FAKE_FORGE: &str = "PURLIS_E2E_FAKE_FORGE";

/// The variable a scenario run sets to the file naming its served forge, `{"root": "<url>"}`
/// (`SERVED_FORGE_VARIABLE` in `e2e/harness.ts`), present only while a spec serves one.
pub(crate) const SERVED_FORGE: &str = "PURLIS_E2E_SERVED_FORGE";

/// **A real forge's stand-in on this machine, which a spec names while it runs.** It serves git
/// over smart HTTP and the OAuth side of a browser sign-in. With it named:
///
/// - **Sign in with GitLab** signs in to its host, with the shipped flow, listener and exchange.
///   A shipped build has a registration on gitlab.com alone, and a self-managed GitLab takes a
///   token (ADR 0077): this registration exists only here.
/// - The browser is the spec: the page the flow would open is written to `page` for it to answer.
/// - The window's git names purlis's own credential helper, as a shipped build's does
///   ([`crate::forgeaccounts::window_git`]).
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct BrowserForge {
    /// The forge's server: its host and port, as an account and a clone URL name it.
    host: String,
    /// The root of its OAuth side, on this machine's loopback.
    oauth: String,
    /// The file the page to open is written to.
    page: PathBuf,
}

/// The fake forge a spec names now, read for each ask: `None` before it starts and after it ends.
pub(crate) fn browser_forge() -> Option<BrowserForge> {
    browser_forge_from(purlis_core::envvar::var)
}

fn browser_forge_from(var: impl FnOnce(&str) -> Option<String>) -> Option<BrowserForge> {
    let file = var(FAKE_FORGE).filter(|v| !v.is_empty())?;
    serde_json::from_str(&std::fs::read_to_string(file).ok()?).ok()
}

impl BrowserForge {
    /// Its registration and endpoints. Leaked: a spec signs in a handful of times in a run, and
    /// a [`Registration`] is the static a shipped one is.
    pub(crate) fn registration(&self) -> (&'static Registration, Endpoints) {
        let registration = Box::leak(Box::new(Registration {
            kind: Kind::GitLab,
            host: Box::leak(self.host.clone().into_boxed_str()),
            client_id: "purlise2eclient",
            flow: Flow::Pkce,
        }));
        (registration, Endpoints::at(Kind::GitLab, &self.oauth))
    }

    /// Has the spec play the browser on `page`, written whole (#6197): a file beside it, renamed
    /// into place, so the spec reads the last page or the next one and never a part of either.
    /// Written in place, the file exists empty before it is filled, which is how #5546's and
    /// #6192's clones spec read an empty page.
    pub(crate) fn open(&self, page: &str) -> Result<(), String> {
        purlis_core::layer::write_whole(&self.page, page)
    }
}

/// The forge this run stands in for the real ones, or `None` when its environment names no
/// recording.
pub(crate) fn stand_in() -> Option<StandIn> {
    stand_in_from(purlis_core::envvar::var)
}

fn stand_in_from(var: impl Fn(&str) -> Option<String>) -> Option<StandIn> {
    let recorded = var(RECORDED_FORGE).filter(|v| !v.is_empty())?;
    Some(StandIn {
        recorded: PathBuf::from(recorded),
        served: var(SERVED_FORGE)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from),
    })
}

/// Where the window's push to `url` goes: the served forge, while the run serves one
/// ([`StandIn::push_route`]).
pub(crate) fn push_route(url: &str) -> Option<String> {
    stand_in()?.push_route(url)
}

/// The backend the window's command calls on `repo` take (the push's request, as
/// `Caller::command`, which would otherwise ask the forge's CLI): the served forge's, while the
/// run serves one ([`StandIn::served_backend`]).
pub(crate) fn served_backend(repo: &Repo) -> Option<Box<dyn ForgeBackend>> {
    stand_in()?.served_backend(repo)
}

/// **The run's stand-in forge**: the server its served-forge file names while it names one,
/// else the recording.
#[derive(Clone)]
pub(crate) struct StandIn {
    recorded: PathBuf,
    served: Option<PathBuf>,
}

impl StandIn {
    /// The transport a sign-in's calls take, its token read from `tokens` where they go to a
    /// served forge.
    pub(crate) fn with_tokens(&self, tokens: Arc<dyn TokenSource>) -> Arc<dyn Transport> {
        Arc::new(Answering {
            stand_in: self.clone(),
            tokens,
        })
    }

    /// **Where a push to `url` goes while a forge is served**: `https://<host>/<path>` at the
    /// server's `<root>/<host>/<path>`, as it serves it; `None` while none is served, or for a URL
    /// that is not `https`. A route, not the run's git config: a push refuses a clone whose git
    /// config rewrites where pushes go (`url.<base>.pushInsteadOf`), as it should.
    pub(crate) fn push_route(&self, url: &str) -> Option<String> {
        let rest = url.strip_prefix("https://")?;
        let root = self.served_root()?;
        Some(format!("{}/{rest}", root.trim_end_matches('/')))
    }

    /// **`repo`'s backend over the served forge**, while one is served: every caller's calls go to
    /// it, with a stand-in token, which the served forge takes as it takes any (it is told to
    /// expect none). `None` while none is served, so a call is never sent to the CLI by it.
    pub(crate) fn served_backend(&self, repo: &Repo) -> Option<Box<dyn ForgeBackend>> {
        self.served_root()?;
        Some(
            repo.forge
                .backend_over(self.with_tokens(Arc::new(ServedToken))),
        )
    }

    /// The served forge's root, while its file names one.
    fn served_root(&self) -> Option<String> {
        let text = std::fs::read_to_string(self.served.as_ref()?).ok()?;
        let named: Served = serde_json::from_str(&text).ok()?;
        Some(named.root)
    }
}

/// What the served-forge file holds.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Served {
    /// The server's root, such as `http://127.0.0.1:53817`.
    root: String,
}

/// The token a command's call to the served forge carries: the served forge checks none, and the
/// person's sign-in is the window's alone.
struct ServedToken;

impl TokenSource for ServedToken {
    fn token(&self) -> Result<purlis_core::forgewire::SecretString, ForgeError> {
        Ok("served-forge".to_owned().into())
    }
}

struct Answering {
    stand_in: StandIn,
    tokens: Arc<dyn TokenSource>,
}

impl Transport for Answering {
    fn send(&self, forge: &Forge, call: &Call) -> Result<Reply, NoAnswer> {
        let Some(root) = self.stand_in.served_root() else {
            return Replayed(self.stand_in.recorded.clone()).send(forge, call);
        };
        Http::new(
            forge.kind,
            ApiRoot::served_at(forge.kind, &forge.host, &root),
            Arc::clone(&self.tokens),
        )
        .map_err(|why| NoAnswer::Missing(format!("the run's served forge at {root}: {why}")))?
        .send(forge, call)
    }

    fn check_auth(&self, _forge: &Forge) -> Result<(), ForgeError> {
        Ok(())
    }
}

/// A forge answering from the recording in its file, read for each request.
struct Replayed(PathBuf);

impl Transport for Replayed {
    fn send(&self, forge: &Forge, call: &Call) -> Result<Reply, NoAnswer> {
        let text = std::fs::read_to_string(&self.0).map_err(|err| {
            NoAnswer::Missing(format!(
                "the run's recorded forge {} could not be read: {err}",
                self.0.display()
            ))
        })?;
        Recorded::parse(&text)
            .map_err(NoAnswer::Missing)?
            .send(forge, call)
    }

    fn check_auth(&self, _forge: &Forge) -> Result<(), ForgeError> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RECORDING: &str = r#"{"source": "a scenario's forge", "exchanges": [
        {"call": {"endpoint": {"rest": {"method": null, "path": "user"}}, "fields": []},
         "reply": {"code": 0, "out": "{\"login\": \"octocat\"}", "err": "", "status": 200}}]}"#;

    #[test]
    fn a_fake_forge_is_named_only_while_its_file_says_so() {
        let dir = tempfile::tempdir().expect("a directory");
        let file = dir.path().join("fake.json");
        let named =
            || browser_forge_from(|name| (name == FAKE_FORGE).then(|| file.display().to_string()));
        assert!(named().is_none());
        std::fs::write(
            &file,
            r#"{"host": "git.example.test:8443", "oauth": "http://127.0.0.1:9", "page": "/p"}"#,
        )
        .expect("written");
        let (registration, endpoints) = named().expect("named").registration();
        assert_eq!(registration.host, "git.example.test:8443");
        assert_eq!(endpoints.token, "http://127.0.0.1:9/oauth/token");
        assert!(browser_forge_from(|_| None).is_none());
    }

    #[test]
    fn the_page_to_open_is_replaced_whole_never_rewritten_under_a_reader() {
        use std::io::Read;
        let dir = tempfile::tempdir().expect("a directory");
        let forge = BrowserForge {
            host: "git.example.test:8443".into(),
            oauth: "http://127.0.0.1:9".into(),
            page: dir.path().join("page"),
        };
        forge.open("http://127.0.0.1:9/first").expect("opened");
        // A spec reading the page as the next sign-in writes its own (#6197).
        let mut reading = std::fs::File::open(&forge.page).expect("the page");
        forge.open("http://127.0.0.1:9/second").expect("opened");
        let mut read = String::new();
        reading.read_to_string(&mut read).expect("read");
        assert_eq!(read, "http://127.0.0.1:9/first");
        assert_eq!(
            std::fs::read_to_string(&forge.page).expect("the page"),
            "http://127.0.0.1:9/second"
        );
        let beside: Vec<_> = std::fs::read_dir(dir.path())
            .expect("listed")
            .map(|entry| entry.expect("an entry").file_name())
            .collect();
        assert_eq!(beside, ["page"]);
    }

    struct NoToken;

    impl TokenSource for NoToken {
        fn token(&self) -> Result<purlis_core::forgewire::SecretString, ForgeError> {
            Ok(purlis_core::forgewire::SecretString::from("unused"))
        }
    }

    #[test]
    fn a_recorded_exchange_answers_every_time_it_is_asked_and_nothing_else_does() {
        let dir = tempfile::tempdir().expect("a directory");
        let file = dir.path().join("forge.json");
        let forge =
            stand_in_from(|name| (name == RECORDED_FORGE).then(|| file.display().to_string()))
                .expect("named")
                .with_tokens(Arc::new(NoToken));
        let github = Forge::default_of(Kind::GitHub);
        let user = Call::get("user", std::time::Duration::from_secs(5));
        // Written after the app started: read when asked, not when made.
        assert!(forge.send(&github, &user).is_err());
        std::fs::write(&file, RECORDING).expect("written");
        for _ in 0..2 {
            let reply = forge.send(&github, &user).expect("answered");
            assert!(reply.out.contains("octocat"));
        }
        let other = Call::get("user/repos", std::time::Duration::from_secs(5));
        assert!(forge.send(&github, &other).is_err());
    }

    #[test]
    fn a_served_forge_is_asked_only_while_its_file_names_a_root_and_the_recording_else() {
        let dir = tempfile::tempdir().expect("a directory");
        let recorded = dir.path().join("forge.json");
        let served = dir.path().join("served.json");
        std::fs::write(&recorded, RECORDING).expect("written");
        let stand_in = stand_in_from(|name| match name {
            RECORDED_FORGE => Some(recorded.display().to_string()),
            SERVED_FORGE => Some(served.display().to_string()),
            _ => None,
        })
        .expect("named");
        let forge = stand_in.with_tokens(Arc::new(NoToken));
        let github = Forge::default_of(Kind::GitHub);
        let user = Call::get("user", std::time::Duration::from_secs(5));
        assert_eq!(stand_in.served_root(), None);
        assert!(
            forge
                .send(&github, &user)
                .expect("recorded")
                .out
                .contains("octocat")
        );

        // Port 9 on loopback is discard: nothing answers, and the recording is not asked.
        std::fs::write(&served, r#"{"root": "http://127.0.0.1:9"}"#).expect("written");
        assert_eq!(
            stand_in.served_root().as_deref(),
            Some("http://127.0.0.1:9")
        );
        assert!(
            forge.send(&github, &user).is_err(),
            "a served forge that does not answer is not answered by the recording"
        );

        assert_eq!(
            stand_in
                .push_route("https://github.com/acme/app.git")
                .as_deref(),
            Some("http://127.0.0.1:9/github.com/acme/app.git"),
            "a push goes to the served forge"
        );
        assert_eq!(
            stand_in.push_route("git@github.com:acme/app.git"),
            None,
            "only an https URL is routed"
        );

        std::fs::remove_file(&served).expect("the server ended");
        assert!(
            forge
                .send(&github, &user)
                .expect("recorded again")
                .out
                .contains("octocat")
        );
        assert!(
            stand_in_from(|name| (name == SERVED_FORGE).then(|| "x".to_owned())).is_none(),
            "a run with no recording has no stand-in at all"
        );
    }

    #[test]
    fn a_commands_backend_is_the_served_forges_only_while_one_is_served() {
        let dir = tempfile::tempdir().expect("a directory");
        let recorded = dir.path().join("forge.json");
        let served = dir.path().join("served.json");
        let stand_in = stand_in_from(|name| match name {
            RECORDED_FORGE => Some(recorded.display().to_string()),
            SERVED_FORGE => Some(served.display().to_string()),
            _ => None,
        })
        .expect("named");
        let repo = Repo {
            forge: Forge::default_of(Kind::GitHub),
            path: "acme/app".to_owned(),
        };
        assert!(stand_in.served_backend(&repo).is_none(), "none served yet");
        std::fs::write(&served, r#"{"root":"http://127.0.0.1:9"}"#).expect("written");
        assert!(stand_in.served_backend(&repo).is_some(), "served");
    }

    #[test]
    fn a_push_is_routed_nowhere_while_no_forge_is_served() {
        let dir = tempfile::tempdir().expect("a directory");
        let recorded = dir.path().join("forge.json");
        let served = dir.path().join("served.json");
        let stand_in = stand_in_from(|name| match name {
            RECORDED_FORGE => Some(recorded.display().to_string()),
            SERVED_FORGE => Some(served.display().to_string()),
            _ => None,
        })
        .expect("named");
        assert_eq!(stand_in.push_route("https://github.com/acme/app.git"), None);
    }

    #[test]
    fn a_run_that_names_no_recording_has_no_stand_in() {
        assert!(stand_in_from(|_| None).is_none());
        assert!(stand_in_from(|_| Some(String::new())).is_none());
    }
}
