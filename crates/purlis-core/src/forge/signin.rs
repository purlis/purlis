// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The window's forge calls, sent with the person's purlis sign-in (#1816, ADR 0070 §4, ADR
//! 0077 §6 and §7).
//!
//! **The host hands its sign-ins over once, and only the host can.** The app calls
//! [`hand_over`] with the [`HostScope`] it claimed, which [`HostScope::claim`] refuses inside a
//! chat's process tree, and which the `purlis` binary never claims. From then on, in that
//! process alone, [`Forge::backend`](super::Forge::backend) resolves each call through a
//! [`Resolver`] that holds the sign-in of the host's account, if this machine has one
//! ([`accounts::signed_in_on`]). Where nothing was handed over (the `purlis` binary, any process
//! a chat started) every call takes the forge's CLI, as before.
//!
//! **Who gets the token is still [`route`](super::route::route)'s to say.** Handing over changes
//! which transports exist, not who is sent through them: only a human in the window, on a
//! signed-in account, takes the native transport. A window call that names no account is asked
//! as the host's signed-in account; every other caller is passed on unchanged, so a chat, an
//! MCP call, a trigger and a `purlis` command keep the CLI route.
//!
//! **The token is handed out per request, and read from the keyring once per process.**
//! [`KeyringToken`] takes it from the account's own keyring item each time a request is sent,
//! wipes the `String` it was answered with, and registers the value with
//! [`crate::applog::keep_out`]. The keyring itself is asked once per process: the store
//! [`accounts::keyring_at`] hands out remembers the item for as long as this process runs, so
//! the Keychain asks the person at most once (ADR 0070 §4 as amended 2026-10-18, #2656).
//!
//! **With no account for a host**, the window's calls fall back to `gh`/`glab`, and [`ready`]'s
//! refusal names the purlis sign-in as the fix, so a machine without either CLI is told where to
//! sign in rather than to install one. **A background call there is metered** (#6233, the
//! operator's ruling of 2026-11-12): it is sent as the account the CLI's login is (asked once
//! an hour, [`Window::cli_login`]), so that account's hourly budget admits and counts it as it
//! would a sign-in's. The CLI route has no ETag store: `gh api` keeps none purlis can read.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};

use secrecy::SecretString;

use super::accounts::{self, ForgeAccount, Method};
use super::backend::{Account, Caller, Principal, Surface, Transports};
use super::cli::Cli;
use super::http::TokenSource;
use super::refresh::Refresher;
use super::route::{HostScope, Resolver, SignIn};
use super::transport::Transport;
use super::{Failure, Forge, ForgeError, Kind};

/// Where the person signs in, in the window's words.
pub const SIGN_IN_AT: &str = "Settings › You › Accounts";

/// One account's token, taken from its own keyring item each time a request is sent (the item
/// is read once per process), and renewed first when a browser sign-in's token is about to
/// expire ([`Refresher`], ADR 0077 §3). A token the forge refuses is forgotten, so the next
/// request reads the item again.
pub struct KeyringToken {
    account: ForgeAccount,
    refresher: Arc<Refresher>,
}

impl KeyringToken {
    /// `account`'s token, renewed through `refresher`, which only the host can make.
    pub fn new(account: ForgeAccount, refresher: Arc<Refresher>) -> KeyringToken {
        KeyringToken { account, refresher }
    }
}

impl TokenSource for KeyringToken {
    fn token(&self) -> Result<SecretString, ForgeError> {
        self.refresher.token(&self.account).map_err(|why| {
            let said = unechoed(why.said());
            why.reworded(said)
        })
    }

    fn refused(&self) {
        self.refresher.refused(&self.account);
    }
}

/// What the host handed over: its scope, the config home its accounts are kept in, and, in a
/// test build, the stand-ins its transports are replaced with.
struct Host {
    scope: HostScope,
    config_root: PathBuf,
    cli: Option<Arc<dyn Transport>>,
    #[cfg(any(test, feature = "fenced"))]
    native_through: Option<super::route::NativeThrough>,
    #[cfg(any(test, feature = "fenced"))]
    root: Option<super::http::ApiRoot>,
    /// The account each forge's `gh` or `glab` login is, as last asked ([`Window::cli_login`]).
    cli_logins: Arc<CliLogins>,
}

/// The account a forge CLI's own login is, by forge and host, with when it was asked.
#[derive(Default)]
struct CliLogins(Mutex<HashMap<(Kind, String), (Account, u64)>>);

impl Host {
    /// What renews this host's browser sign-ins before they expire.
    fn refresher(&self) -> Refresher {
        Refresher::new(&self.scope, &self.config_root)
    }
}

/// The host's sign-ins, once handed over. Nothing else in the crate writes it.
static HANDED: RwLock<Option<Arc<Host>>> = RwLock::new(None);

fn handed() -> Option<Arc<Host>> {
    HANDED.read().unwrap_or_else(|e| e.into_inner()).clone()
}

fn set(host: Option<Host>) {
    *HANDED.write().unwrap_or_else(|e| e.into_inner()) = host.map(Arc::new);
}

/// The host hands this process's sign-ins over: from now on the person's calls in the window
/// use the accounts kept under `config_root`. Called once, by the app, as it starts.
pub fn hand_over(scope: HostScope, config_root: &Path) {
    set(Some(Host {
        scope,
        config_root: config_root.to_path_buf(),
        cli: None,
        #[cfg(any(test, feature = "fenced"))]
        native_through: None,
        #[cfg(any(test, feature = "fenced"))]
        root: None,
        cli_logins: Arc::default(),
    }));
}

/// [`hand_over`], with the host's scope claimed here: inside a chat's process tree the claim is
/// refused and nothing is handed over. Whether it was handed over. The app's one way in.
pub fn hand_over_unless_in_a_chat(config_root: &Path) -> bool {
    match HostScope::claim() {
        Some(scope) => {
            hand_over(scope, config_root);
            true
        }
        None => false,
    }
}

/// [`hand_over`], with the CLI route answered by `cli` and the native route by `native`: a
/// recorded forge in this process. Only a test build has it.
#[cfg(any(test, feature = "fenced"))]
pub fn hand_over_for_a_test(
    scope: HostScope,
    config_root: &Path,
    native: super::route::NativeThrough,
    cli: Arc<dyn Transport>,
) {
    set(Some(Host {
        scope,
        config_root: config_root.to_path_buf(),
        cli: Some(cli),
        native_through: Some(native),
        root: None,
        cli_logins: Arc::default(),
    }));
}

/// [`hand_over`], with native calls sent over HTTP to `root` (a recorded forge on this machine's
/// loopback) and the CLI route answered by `cli`. Only a test build has it.
#[cfg(any(test, feature = "fenced"))]
pub fn hand_over_at_root_for_a_test(
    scope: HostScope,
    config_root: &Path,
    root: super::http::ApiRoot,
    cli: Arc<dyn Transport>,
) {
    set(Some(Host {
        scope,
        config_root: config_root.to_path_buf(),
        cli: Some(cli),
        native_through: None,
        root: Some(root),
        cli_logins: Arc::default(),
    }));
}

/// Take the sign-ins back, as if none had been handed over. Only a test build has it.
#[cfg(any(test, feature = "fenced"))]
pub fn take_back() {
    set(None);
}

/// Whether the host handed its sign-ins over and this machine has a signed-in account: whether
/// a forge call the window makes could be sent with one.
pub fn holds_a_sign_in() -> bool {
    handed().is_some_and(|host| {
        accounts::list(
            &host.config_root,
            accounts::keyring_at(&host.config_root).as_ref(),
        )
        .is_ok_and(|all| all.iter().any(|a| a.state == accounts::State::SignedIn))
    })
}

/// This machine's forge accounts, where the host handed its sign-ins over: the accounts the
/// window may ask a forge as. `None` where nothing was handed over (the `purlis` binary, a
/// process a chat started), so nothing there is asked as a purlis account. An accounts file that
/// cannot be read holds none.
pub fn accounts() -> Option<Vec<ForgeAccount>> {
    let host = handed()?;
    Some(
        accounts::list(
            &host.config_root,
            accounts::keyring_at(&host.config_root).as_ref(),
        )
        .unwrap_or_default(),
    )
}

/// Whether `caller` is the person in the window: the one caller a sign-in is for.
fn the_person_in_the_window(caller: &Caller) -> bool {
    !caller.is_a_chat()
        && caller.surface() == Surface::Window
        && *caller.principal() == Principal::Human
}

fn account_of(account: &ForgeAccount) -> Account {
    Account {
        kind: account.kind,
        host: account.host.clone(),
        login: account.login.clone(),
    }
}

/// The host's signed-in account on `forge`'s host, or `None`. An accounts file that cannot be
/// read holds no sign-in purlis can use, so the call takes the CLI and says so if that fails.
fn signed_in(host: &Host, forge: &Forge) -> Option<ForgeAccount> {
    accounts::signed_in_on(&host.config_root, forge.kind, &forge.host)
        .ok()
        .flatten()
}

/// The [`Connection`](super::readiness::Connection) a window read of `forge` as `caller` really
/// takes, from the account [`Window::for_caller`] would ask as: the first signed in on the host,
/// where the host handed its sign-ins over and `caller` is the person in the window. Its
/// [`Method`] says what the credential is ([`Connection::of_method`]): purlis's own OAuth
/// sign-in, an imported CLI login, or a pasted token. With no such account the read goes over the
/// CLI's login. A readiness check carries this, so it never reads another app's credential as
/// purlis's sign-in.
pub fn connection(forge: &Forge, caller: &Caller) -> super::readiness::Connection {
    connection_in(handed().as_deref(), forge, caller)
}

fn connection_in(
    host: Option<&Host>,
    forge: &Forge,
    caller: &Caller,
) -> super::readiness::Connection {
    let method = host
        .filter(|_| the_person_in_the_window(caller))
        .and_then(|host| signed_in(host, forge))
        .map(|account| account.method);
    super::readiness::Connection::of_method(method)
}

/// The transports `forge`'s calls take in this process, where the host handed its sign-ins
/// over; `None` where it did not, and every call takes the CLI.
pub(super) fn transports(forge: &Forge) -> Option<Arc<dyn Transports>> {
    let host = handed()?;
    let cli = host.cli.clone();
    Some(window_over(
        &host,
        forge,
        cli,
        crate::netlog::Feature::Forge,
    ))
}

/// `forge`'s backend for a call that may be sent only with the person's purlis sign-in, and
/// never through `gh` or `glab` under whatever login the CLI holds: `purlis report` filing on
/// purlis's own tracker under the reporter's own account (#806, ADR 0059).
///
/// Refused, before anything is sent, unless the host handed its sign-ins over, `caller` is the
/// person in the window, and an account is signed in on `forge`'s host. The backend's CLI
/// route refuses every call, so a call the router would send to the CLI is refused too rather
/// than sent under another identity (ADR 0070 ruling 7). A `purlis` command and a chat hold no
/// sign-in (ADR 0070 ruling 5), so they are always refused here.
///
/// Each call it sends is listed in the network log as `feature`'s (#1873): a report's calls are
/// purlis's own tracker's, not a forge client's.
pub fn signed_in_backend(
    forge: &Forge,
    caller: &Caller,
    feature: crate::netlog::Feature,
) -> Result<Box<dyn super::ForgeBackend>, ForgeError> {
    Ok(forge.backend_for(signed_in_transports(forge, caller, feature)?))
}

/// [`signed_in_backend`]'s transport itself, for a forge module whose calls are not a backend's
/// (a signing key, [`super::signingkeys`]): refused as that one is, and its CLI route refusing
/// every call.
pub(super) fn signed_in_transport(
    forge: &Forge,
    caller: &Caller,
    feature: crate::netlog::Feature,
) -> Result<Arc<dyn Transport>, ForgeError> {
    signed_in_transports(forge, caller, feature)?.for_caller(caller)
}

/// The window's transports for `forge` with its CLI route refusing every call, for `caller`
/// alone where it is the person in the window and an account is signed in on `forge`'s host.
fn signed_in_transports(
    forge: &Forge,
    caller: &Caller,
    feature: crate::netlog::Feature,
) -> Result<Arc<dyn Transports>, ForgeError> {
    let host = handed()
        .filter(|host| the_person_in_the_window(caller) && signed_in(host, forge).is_some());
    let Some(host) = host else {
        return Err(ForgeError::of(
            Failure::Auth,
            format!(
                "purlis sends this only with its own sign-in to {} on {}, which is the app's, \
                 for the person in its window ({SIGN_IN_AT})",
                forge.kind.display(),
                forge.host
            ),
        ));
    };
    let refused: Arc<dyn Transport> = Arc::new(NoCliRoute);
    Ok(window_over(&host, forge, Some(refused), feature))
}

/// The CLI route of [`signed_in_backend`]: every call and login check refused, unsent.
struct NoCliRoute;

impl NoCliRoute {
    const SAID: &'static str =
        "purlis sends this only with its own sign-in, never through gh or glab";
}

impl Transport for NoCliRoute {
    fn send(
        &self,
        _forge: &Forge,
        _call: &super::transport::Call,
    ) -> Result<super::transport::Reply, super::transport::NoAnswer> {
        Err(super::transport::NoAnswer::Refused(Self::SAID.to_string()))
    }

    fn check_auth(&self, _forge: &Forge) -> Result<(), ForgeError> {
        Err(ForgeError::of(Failure::Auth, Self::SAID))
    }
}

/// The window's transports for `forge` under `host`'s sign-ins, the CLI route answered by `cli`
/// when one is given and by the forge's own CLI otherwise, the native calls listed in the
/// network log as `feature`'s.
fn window_over(
    host: &Host,
    forge: &Forge,
    cli: Option<Arc<dyn Transport>>,
    feature: crate::netlog::Feature,
) -> Arc<dyn Transports> {
    let mut resolver = Resolver::new(forge.kind, &forge.host)
        .etags_in(&host.config_root)
        .budgets_in(&host.config_root)
        .listed_as(feature);
    let cli = cli.unwrap_or_else(|| Arc::new(Cli::default()));
    resolver = resolver.cli_over(cli.clone());
    #[cfg(any(test, feature = "fenced"))]
    if let Some(native) = &host.native_through {
        resolver = resolver.native_through(native.clone());
    }
    #[cfg(any(test, feature = "fenced"))]
    if let Some(root) = &host.root {
        resolver = resolver.at_root(root.clone());
    }
    // Every account signed in on this host, so a window call that names one of them (the repo
    // list asks as each, #1818) is sent as that one; a call that names none is asked as the
    // first.
    let every = accounts::every_signed_in_on(&host.config_root, forge.kind, &forge.host)
        .unwrap_or_default();
    let refresher = Arc::new(host.refresher());
    for account in &every {
        resolver = resolver.signed_in(
            &host.scope,
            account_of(account),
            SignIn {
                tokens: Arc::new(KeyringToken {
                    account: account.clone(),
                    refresher: refresher.clone(),
                }),
                imported_from_cli: account.method == Method::Import,
            },
        );
    }
    Arc::new(Window {
        resolver,
        account: every.first().map(account_of),
        forge: forge.clone(),
        cli,
        cli_logins: host.cli_logins.clone(),
    })
}

/// One forge's transports in the window's process: the resolver, the account a window call
/// that names none is asked as, and the CLI route with the logins it was found signed in as.
struct Window {
    resolver: Resolver,
    account: Option<Account>,
    forge: Forge,
    cli: Arc<dyn Transport>,
    cli_logins: Arc<CliLogins>,
}

impl Window {
    /// **The account this forge's `gh` or `glab` is signed in as** (#6233, the operator's ruling
    /// of 2026-11-12): asked of the CLI once an hour (`user`) and counted on that account's
    /// meter, so a background call on the CLI route spends the same hourly budget a sign-in of
    /// that login would. `None` when the CLI does not answer it.
    fn cli_login(&self) -> Option<Account> {
        use super::budget::Clock as _;
        let key = (self.forge.kind, self.forge.host.to_ascii_lowercase());
        let now = super::budget::SystemClock::new().now();
        {
            let known = self.cli_logins.0.lock().unwrap_or_else(|e| e.into_inner());
            if let Some((account, at)) = known.get(&key)
                && now < at.saturating_add(super::budget::WINDOW)
            {
                return Some(account.clone());
            }
        }
        let call = super::transport::Call::get("user", super::STATUS_TIMEOUT);
        let reply = self.cli.send(&self.forge, &call).ok()?;
        let field = match self.forge.kind {
            Kind::GitHub => "login",
            Kind::GitLab => "username",
        };
        let said: serde_json::Value = serde_json::from_str(&reply.out).ok()?;
        let login = said.get(field)?.as_str()?.trim();
        if !reply.ok() || login.is_empty() {
            return None;
        }
        let account = Account {
            kind: self.forge.kind,
            host: self.forge.host.clone(),
            login: login.to_owned(),
        };
        self.resolver.meter(&account).record(Some(&reply));
        self.cli_logins
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(key, (account.clone(), now));
        Some(account)
    }
}

impl Transports for Window {
    fn for_caller(&self, caller: &Caller) -> Result<Arc<dyn Transport>, ForgeError> {
        let the_person = caller.account().is_none() && the_person_in_the_window(caller);
        let resolved = match &self.account {
            Some(account) if the_person => self
                .resolver
                .for_caller(&caller.clone().as_account(account.clone())),
            // No sign-in: a background call takes the CLI as its login's own account, so that
            // account's meter admits and counts it (#6233). The CLI route keeps no ETag store.
            None if the_person && caller.priority() == super::backend::Priority::Background => {
                match self.cli_login() {
                    Some(login) => self.resolver.for_caller(&caller.clone().as_account(login)),
                    None => self.resolver.for_caller(caller),
                }
            }
            _ => self.resolver.for_caller(caller),
        };
        match resolved {
            Ok(transport) => Ok(Arc::new(Unechoed(transport))),
            Err(why) => {
                let said = unechoed(why.said());
                Err(why.reworded(said))
            }
        }
    }
}

/// `said` with every token this process holds taken out ([`accounts::unechoed`]): what each
/// answer and refusal of the window's forge calls goes through, so a forge or a transport that
/// quoted a token back never has it repeated.
fn unechoed(said: &str) -> String {
    accounts::unechoed(said.to_string(), &SecretString::from(""))
}

/// A transport whose answers and refusals go through [`unechoed`].
struct Unechoed(Arc<dyn Transport>);

impl Transport for Unechoed {
    fn send(
        &self,
        forge: &Forge,
        call: &super::transport::Call,
    ) -> Result<super::transport::Reply, super::transport::NoAnswer> {
        use super::transport::NoAnswer;
        match self.0.send(forge, call) {
            Ok(mut reply) => {
                reply.out = unechoed(&reply.out);
                reply.err = unechoed(&reply.err);
                Ok(reply)
            }
            Err(NoAnswer::Timeout(why)) => Err(NoAnswer::Timeout(unechoed(&why))),
            Err(NoAnswer::Missing(why)) => Err(NoAnswer::Missing(unechoed(&why))),
            Err(NoAnswer::Unsent(why)) => Err(NoAnswer::Unsent(unechoed(&why))),
            Err(NoAnswer::Refused(why)) => Err(NoAnswer::Refused(unechoed(&why))),
            Err(NoAnswer::HeldBack { said, reset }) => Err(NoAnswer::HeldBack {
                said: unechoed(&said),
                reset,
            }),
        }
    }

    fn check_auth(&self, forge: &Forge) -> Result<(), ForgeError> {
        self.0.check_auth(forge).map_err(|why| {
            let said = unechoed(why.said());
            why.reworded(said)
        })
    }
}

/// Whether `forge` can be asked as `caller`, before a call that needs a login: the window's
/// [`Forge::check_auth`].
///
/// Where the host handed its sign-ins over and `caller` is the person in the window, a
/// signed-in account is enough, with no CLI asked at all. Otherwise the CLI is asked, as
/// [`Forge::check_auth`] asks it; in the window, its refusal names the purlis sign-in as the
/// fix. Where nothing was handed over this is [`Forge::check_auth`], word for word.
pub fn ready(forge: &Forge, caller: &Caller) -> Result<(), ForgeError> {
    let Some(host) = handed() else {
        return forge.check_auth();
    };
    if the_person_in_the_window(caller) && signed_in(&host, forge).is_some() {
        return Ok(());
    }
    let cli: Arc<dyn Transport> = host.cli.clone().unwrap_or_else(|| Arc::new(Cli::default()));
    cli.check_auth(forge)
        .map_err(|why| sign_in_instead(forge, why))
}

/// `why`, the CLI's refusal, preceded by the fix the window offers: the purlis sign-in.
fn sign_in_instead(forge: &Forge, why: ForgeError) -> ForgeError {
    let said = format!(
        "purlis is not signed in to {} on {}: sign in in {SIGN_IN_AT}. ({})",
        forge.kind.display(),
        forge.host,
        why.said()
    );
    why.reworded(said)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forge::Kind;

    #[test]
    fn only_a_human_in_the_window_is_the_person_a_sign_in_is_for() {
        assert!(the_person_in_the_window(&Caller::window()));
        assert!(the_person_in_the_window(&Caller::window().background()));
        for other in [
            Caller::command(),
            Caller::trigger(),
            Caller::chat("c1"),
            Caller::mcp("c1"),
        ] {
            assert!(!the_person_in_the_window(&other), "{other:?}");
        }
    }

    /// The connection a readiness read takes, through [`connection_in`] and a real accounts file.
    mod the_connection_a_read_takes {
        use super::*;
        use crate::forge::readiness::Connection;

        fn host_with(method: Option<&str>) -> (tempfile::TempDir, Host) {
            let dir = tempfile::tempdir().unwrap();
            if let Some(method) = method {
                let file = accounts::path(dir.path());
                std::fs::create_dir_all(file.parent().unwrap()).unwrap();
                let account = serde_json::json!({
                    "id": "A1", "kind": "github", "host": "github.com", "login": "octo",
                    "method": method, "state": "signed-in"});
                std::fs::write(
                    file,
                    serde_json::json!({"version": 1, "accounts": [account]}).to_string(),
                )
                .unwrap();
            }
            let host = Host {
                scope: HostScope::for_a_test(),
                config_root: dir.path().to_path_buf(),
                cli: None,
                native_through: None,
                root: None,
                cli_logins: Arc::default(),
            };
            (dir, host)
        }

        fn taken(method: Option<&str>, caller: &Caller) -> Connection {
            let (_dir, host) = host_with(method);
            connection_in(Some(&host), &Forge::default_of(Kind::GitHub), caller)
        }

        #[test]
        fn purlis_own_device_and_pkce_sign_ins_are_a_sign_in() {
            assert_eq!(taken(Some("device"), &Caller::window()), Connection::SignIn);
            assert_eq!(taken(Some("pkce"), &Caller::window()), Connection::SignIn);
        }

        #[test]
        fn an_imported_cli_login_is_the_cli_and_never_a_sign_in() {
            assert_eq!(taken(Some("import"), &Caller::window()), Connection::Cli);
        }

        #[test]
        fn a_pasted_token_is_pasted_never_the_headless_token() {
            assert_eq!(taken(Some("pat"), &Caller::window()), Connection::Pasted);
        }

        #[test]
        fn no_account_means_the_cli_login() {
            assert_eq!(taken(None, &Caller::window()), Connection::Cli);
            assert_eq!(
                connection_in(None, &Forge::default_of(Kind::GitHub), &Caller::window()),
                Connection::Cli
            );
        }

        #[test]
        fn a_chat_or_a_command_is_never_the_person_so_has_no_sign_in() {
            for other in [Caller::command(), Caller::chat("c1"), Caller::trigger()] {
                assert_eq!(taken(Some("device"), &other), Connection::Cli, "{other:?}");
            }
        }

        #[test]
        fn a_signed_out_account_is_no_sign_in() {
            let (dir, host) = host_with(Some("device"));
            let file = accounts::path(dir.path());
            let text = std::fs::read_to_string(&file)
                .unwrap()
                .replace("signed-in", "signed-out");
            std::fs::write(&file, text).unwrap();
            assert_eq!(
                connection_in(
                    Some(&host),
                    &Forge::default_of(Kind::GitHub),
                    &Caller::window()
                ),
                Connection::Cli
            );
        }
    }

    #[test]
    fn the_clis_refusal_in_the_window_names_the_sign_in_and_keeps_its_kind() {
        let forge = Forge::default_of(Kind::GitHub);
        let why = ForgeError::transport(
            "purlis could not find gh on PATH — install it and log in (`gh auth login`)",
        );
        let said = sign_in_instead(&forge, why);
        assert_eq!(said.failure(), &Failure::Transport);
        assert!(
            said.said()
                .starts_with("purlis is not signed in to GitHub on github.com")
        );
        assert!(said.said().contains(SIGN_IN_AT), "{said}");
        assert!(said.said().contains("could not find gh"), "{said}");
    }

    /// The window's background calls on the `gh` route, with no purlis sign-in (#6233, the
    /// operator's ruling of 2026-11-12): metered as the `gh` login's own account.
    mod on_the_gh_route {
        use std::sync::Mutex;
        use std::time::Duration;

        use super::*;
        use crate::forge::backend::Priority;
        use crate::forge::budget::{self, Clock as _, HOURLY_ALLOWANCE, Meter, SystemClock};
        use crate::forge::transport::{Call, NoAnswer, Reply};

        /// `gh` signed in as `octo`: `user` answers its login, anything else an empty list.
        #[derive(Default)]
        struct Gh(Mutex<Vec<String>>);

        impl Transport for Gh {
            fn send(&self, _forge: &Forge, call: &Call) -> Result<Reply, NoAnswer> {
                self.0.lock().unwrap().push(call.path().to_owned());
                let out = if call.path() == "user" {
                    r#"{"login":"octo","id":1}"#
                } else {
                    "[]"
                };
                Ok(Reply::of(0, out.into(), String::new()))
            }
            fn check_auth(&self, _forge: &Forge) -> Result<(), ForgeError> {
                Ok(())
            }
        }

        fn host(config_root: &Path, gh: Arc<Gh>) -> Host {
            Host {
                scope: HostScope::for_a_test(),
                config_root: config_root.to_path_buf(),
                cli: Some(gh),
                native_through: None,
                root: None,
                cli_logins: Arc::default(),
            }
        }

        fn octo() -> Account {
            Account {
                kind: Kind::GitHub,
                host: "github.com".into(),
                login: "octo".into(),
            }
        }

        fn send(host: &Host, caller: &Caller) -> Result<Reply, NoAnswer> {
            let forge = Forge::default_of(Kind::GitHub);
            let transports = window_over(
                host,
                &forge,
                host.cli.clone(),
                crate::netlog::Feature::Forge,
            );
            let transport = transports.for_caller(caller).expect("a transport");
            transport.send(
                &forge,
                &Call::get("repos/acme/api/milestones", Duration::from_secs(5)),
            )
        }

        fn sent_as_octo(config_root: &Path) -> u32 {
            budget::kept(config_root, SystemClock::new().now())
                .iter()
                .find(|u| u.account.contains("octo"))
                .map_or(0, |u| u.sent)
        }

        #[test]
        fn a_background_call_is_counted_against_the_gh_login_s_own_hour() {
            let home = tempfile::tempdir().unwrap();
            let gh = Arc::new(Gh::default());
            let host = host(home.path(), gh.clone());
            let background = Caller::window().background();
            assert_eq!(background.priority(), Priority::Background);
            send(&host, &background).unwrap();
            send(&host, &background).unwrap();
            // Its login is asked once, and counted; then each call.
            assert_eq!(sent_as_octo(home.path()), 3);
            let asked = gh.0.lock().unwrap().clone();
            assert_eq!(
                asked.iter().filter(|p| *p == "user").count(),
                1,
                "{asked:?}"
            );
        }

        #[test]
        fn a_background_call_waits_once_the_gh_login_s_hour_is_spent() {
            let home = tempfile::tempdir().unwrap();
            let gh = Arc::new(Gh::default());
            let host = host(home.path(), gh.clone());
            let meter = Meter::kept_in(home.path(), &octo(), Arc::new(SystemClock::new()));
            for _ in 0..HOURLY_ALLOWANCE {
                meter.record(None);
            }
            let held = send(&host, &Caller::window().background());
            assert!(matches!(held, Err(NoAnswer::HeldBack { .. })), "{held:?}");
            assert!(
                !gh.0.lock().unwrap().iter().any(|p| p != "user"),
                "nothing but the login was asked"
            );
            // A call a person waits on is never held back.
            assert!(send(&host, &Caller::window()).is_ok());
        }
    }
}
