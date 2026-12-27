// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The diagnostic log (#647): what the app notices and nobody asked to see, kept in a file.
//!
//! An app started from the Dock or a desktop launcher has a standard error that goes nowhere,
//! so every `eprintln!` it made was lost: a chat that would not start, a plane that could not
//! be watched, a record that was not written. They are `tracing` events now, and [`install`]
//! sends them to `charter.<YYYY-MM-DD>.log` in the app's log directory and, unchanged, to
//! standard error. One file a day, the newest seven kept. `docs/plane-format.md` records the
//! store: Machine, device-bound, transient (ADR 0069), beside `panics.log`.
//!
//! **The `charter` binary has a terminal and no log file.** [`install_for_a_terminal`] sends
//! the core's warnings there, as the message alone, so one raised under the CLI is not lost.
//! Its `info` and every library's events are not shown there: a command's terminal holds its
//! answer.
//!
//! **`purlis serve` is a service, and its standard error is its log** (#2753): the journal of the
//! service that runs it, or its container's log. [`widen_for_a_service`] lets through there what
//! the app's file keeps (charter's `info` and up, a library's warnings), redacted the same way.
//! It is not a store of purlis's: whatever runs the service keeps it.
//!
//! **Output is not a log.** What a `charter` command prints to its terminal on purpose is that
//! command's answer, replayed against the recorded fixtures (ADR 0046), and it never goes
//! through here. Only diagnostics do, and `clippy.toml` refuses `eprintln!` in this crate and
//! the app so a new one cannot slip back to standard error alone.
//!
//! **No secrets.** Every event is held whole and checked before it is written, to the file
//! and to standard error alike (`what_it_holds`: `secretshape::found`, `secretshape::leaks` a
//! line at a time, a field named for a token or a secret, a forge token the process holds and a
//! vault value it read or stored, `secrets::seen`). An event that looks like it
//! holds a credential or personal data is replaced by a line naming the kind. Callers still say a chat's number and
//! never its token: this is the net under that rule, not a licence to break it.
//!
//! **Not the audit and not telemetry** (O1, ADR 0075). Nothing reads this file but a person, and
//! `purlis report diagnostics`, which copies out of it only the `purlis::step` lines' words of
//! the step contract, into a file of the person's that it sends nowhere
//! ([`crate::diagnostics`], #7865).

use std::borrow::Cow;
use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use regex::Regex;
use tracing::Level;
use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::Layer as _;
use tracing_subscriber::filter::{LevelFilter, Targets};
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::{Registry, reload};

/// The directory the log is kept in: `$CHARTER_LOG_DIR` when it is set, else the app's own log
/// directory, where `panics.log` already is.
pub fn dir() -> Option<PathBuf> {
    dir_from(crate::envvar::var_os("PURLIS_LOG_DIR"))
}

fn dir_from(named: Option<OsString>) -> Option<PathBuf> {
    match named.filter(|named| !named.is_empty()) {
        Some(named) => Some(PathBuf::from(named)),
        None => app_log_dir(),
    }
}

/// The app's bundle identifier, which names its log folder: `dev.purlis.app` (RN-9).
pub(crate) const APP: &str = crate::names::BUNDLE_ID.write;

/// Tauri's `app_log_dir` for the app's identifier, worked out without Tauri: the core never
/// depends on it, and the app wants its log before Tauri has started. The old identifier's
/// folder while rename-local has not moved the logs from there yet ([`log_dir_for`]).
pub fn app_log_dir() -> Option<PathBuf> {
    log_dir_for(APP)
}

/// The log folder Tauri gives the app whose identifier is `identifier`.
pub fn log_dir_named(identifier: &str) -> Option<PathBuf> {
    if cfg!(target_os = "macos") {
        Some(dirs::home_dir()?.join("Library/Logs").join(identifier))
    } else {
        Some(dirs::data_local_dir()?.join(identifier).join("logs"))
    }
}

/// The log folder of the app whose identifier is `identifier`, under any name it has had
/// (`names::BUNDLE_ID`, a scenario build's suffix kept): the purlis one when it is there, else
/// the old one that is, else `identifier`'s own — the folder Tauri would name (V93e, RN-5).
pub fn log_dir_for(identifier: &str) -> Option<PathBuf> {
    let own = log_dir_named(identifier)?;
    let Some(rest) = crate::names::BUNDLE_ID.strip(identifier) else {
        return Some(own);
    };
    let found = crate::names::BUNDLE_ID
        .spellings()
        .filter_map(|id| log_dir_named(&format!("{id}{rest}")))
        .find(|dir| dir.is_dir());
    Some(found.unwrap_or(own))
}

/// How many daily files are kept, today's among them: a week is long enough to look back at
/// what went wrong before somebody noticed, and short enough that nobody has to clean up.
pub(crate) const DAYS_KEPT: usize = 7;

/// Sends every diagnostic this process raises to the log in [`dir`] and to standard error, from
/// now on. The app calls it first, before anything that could have something to say.
///
/// A log that cannot be opened is not a reason to stop: standard error still gets every
/// event, which is what the app had before, and the first thing it says is why the file is
/// missing. Called a second time, it changes nothing.
pub fn install() {
    let file = dir()
        .ok_or_else(|| std::io::Error::other("no home directory to keep it under"))
        .and_then(|dir| daily_file(&dir));
    let (file, missing) = match file {
        Ok(file) => (Some(file), None),
        Err(why) => (None, Some(why)),
    };
    // The core's answers, read from their spans into the slow log (FS-M1a, #7893).
    // And its half of each key's way to the screen, held in memory for a typing line.
    let subscriber = subscriber_to(file, std::io::stderr)
        .with(crate::slowlog::answers::installed())
        .with(crate::slowlog::keys::installed());
    if tracing::subscriber::set_global_default(subscriber).is_ok() {
        redaction_made_ready_beside_the_launch();
        if let Some(why) = crate::slowlog::answers::writer_unstarted() {
            tracing::warn!("purlis: the answer log's writer did not start: {why}");
        }
        if let Some(why) = missing {
            tracing::warn!(
                "purlis: no log file ({why}); what the app notices goes to standard error alone"
            );
        }
    }
}

/// Waits until the log's redaction rules are built ([`what_it_holds`]), building them on this
/// thread if nothing has yet. For a process that must log within a deadline from its first
/// event, as a test that stands in for the app does: the app builds them beside its launch
/// ([`install`]), long before a hook connects.
pub fn redaction_ready() {
    let _ = what_it_holds("purlis: the log's redaction is made ready");
}

/// Builds the redaction's rules ([`what_it_holds`]) on a thread of their own, now, instead of
/// inside the first event the app logs.
///
/// Every event is asked whether it holds a secret before it is written, and the scan's rules —
/// some eighty patterns and two prefilter sets — are compiled on first use. That first use was
/// whichever event the launch logged first, on the thread that logged it: about 300 ms of a
/// debug build's launch, paid twice on a Linux session whose portal is silent (once before the
/// launch starts again in place, once after), and measured as a red cold start on main (run
/// 38203858940). Here it runs beside the launch's own work; an event logged before it is done
/// waits for the same rules rather than building them again (`OnceLock`). Nothing about what
/// is redacted changes.
fn redaction_made_ready_beside_the_launch() {
    let _ = std::thread::Builder::new()
        .name("purlis-log-redaction".into())
        .spawn(|| {
            let _ = what_it_holds("purlis: the log's redaction is made ready");
            #[cfg(test)]
            tests::RULES_BUILT.store(true, std::sync::atomic::Ordering::SeqCst);
        });
}

/// Sends the core's warnings to standard error alone, from now on: what the `charter` binary
/// installs. A command's terminal is where a person running it looks, and its output there is
/// the command's answer (ADR 0046), so only charter's own warnings join it, never its `info`
/// and never a library's. Called a second time, it changes nothing.
pub fn install_for_a_terminal() {
    let (subscriber, widening) = terminal_widening(std::io::stderr);
    if tracing::subscriber::set_global_default(subscriber).is_ok() {
        let _ = WIDENING.set(widening);
    }
}

/// Lets through on standard error, from now on, what the app's file keeps: charter's `info` and
/// up, and a library's warnings (#2753). What `purlis serve` calls as it starts, after
/// [`install_for_a_terminal`]: a runner's host has no terminal and no file of purlis's, and its
/// standard error is the service's journal or its container's log. Redacted the same way.
pub fn widen_for_a_service() {
    SERVICE.store(true, std::sync::atomic::Ordering::SeqCst);
    if let Some(widening) = WIDENING.get() {
        let _ = widening.reload(what_a_log_keeps());
    }
}

/// Whether this process logs as a service ([`widen_for_a_service`]).
static SERVICE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// **Whether this process is a host that logs as a service** (#2838): `purlis serve`, whose
/// standard error is a runner's journal, which names a program but never a vault.
pub fn is_a_service() -> bool {
    SERVICE.load(std::sync::atomic::Ordering::SeqCst) || service_here()
}

#[cfg(test)]
thread_local! {
    static SERVICE_HERE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(test)]
fn service_here() -> bool {
    SERVICE_HERE.with(std::cell::Cell::get)
}

#[cfg(not(test))]
fn service_here() -> bool {
    false
}

/// A test's: this thread logs as a service does, or no longer.
#[cfg(test)]
pub(crate) fn as_a_service_on_this_thread(service: bool) {
    SERVICE_HERE.with(|here| here.set(service));
}

/// How the app's log's filter is changed while Settings › Diagnostics' detailed remote log is on
/// (#7864, [`crate::detailedlog`]).
static KEEPING: OnceLock<reload::Handle<Targets, Registry>> = OnceLock::new();

/// **Lets the steps of a remote start through at `debug`, or no longer** (#7864): what
/// [`crate::detailedlog`]'s switch calls. Only `purlis::step`: the rest is kept as before. A
/// process with no log of the app's ([`install`] not called) has nothing to change.
pub fn keep_step_detail(on: bool) {
    if let Some(keeping) = KEEPING.get() {
        let _ = keeping.reload(crate::detailedlog::kept(on));
    }
}

/// How [`install_for_a_terminal`]'s filter is widened for a service.
static WIDENING: OnceLock<reload::Handle<Targets, Registry>> = OnceLock::new();

/// charter's warnings, and nothing else, to `screen`.
#[cfg(test)]
fn terminal_only(
    screen: impl for<'a> MakeWriter<'a> + Send + Sync + 'static,
) -> impl tracing::Subscriber + Send + Sync {
    terminal_widening(screen).0
}

/// charter's warnings to `screen`, and the handle that widens them to [`what_a_log_keeps`].
/// A refused step's line (`purlis::step` at `warn`, #7864) is the log's, never a command's
/// answer, so it is kept off until a service widens the filter.
fn terminal_widening(
    screen: impl for<'a> MakeWriter<'a> + Send + Sync + 'static,
) -> (
    impl tracing::Subscriber + Send + Sync,
    reload::Handle<Targets, Registry>,
) {
    let (filter, widening) = reload::Layer::new(
        Targets::new()
            .with_target("purlis", Level::WARN)
            .with_target("purlis::step", LevelFilter::OFF),
    );
    (
        tracing_subscriber::registry()
            .with(filter)
            .with(terminal(screen)),
        widening,
    )
}

/// What a log keeps: charter's own crates (`purlis_core`, `purlis_app_lib`, `purlis_host`) at
/// `info`, so what purlis did is there to read; everything it links at `warn`, so a library's
/// routine chatter is not.
pub(crate) fn what_a_log_keeps() -> Targets {
    Targets::new()
        .with_target("purlis", Level::INFO)
        .with_default(Level::WARN)
}

/// The message alone, as `eprintln!` printed it, redacted: what a person running charter from
/// a terminal, and a CI log, has always read. The time and the level are the file's.
fn terminal<S>(
    screen: impl for<'a> MakeWriter<'a> + Send + Sync + 'static,
) -> impl tracing_subscriber::Layer<S> + Send + Sync
where
    S: tracing::Subscriber + for<'a> tracing_subscriber::registry::LookupSpan<'a>,
{
    tracing_subscriber::fmt::layer()
        .with_ansi(false)
        .without_time()
        .with_level(false)
        .with_target(false)
        .with_writer(Redacting(screen))
        .with_filter(no_spans())
}

/// One warning, raised here on purpose so a test can watch where a core diagnostic goes in the
/// process that links this crate. Only a debug build has it.
#[cfg(debug_assertions)]
#[doc(hidden)]
pub fn warn_on_purpose() {
    tracing::warn!("purlis: a warning purlis-core raised on purpose, for a test");
}

/// One `info` line, raised here on purpose so a test can watch whether a process that links
/// this crate keeps the core's `info` (#2753). Only a debug build has it.
#[cfg(debug_assertions)]
#[doc(hidden)]
pub fn inform_on_purpose() {
    tracing::info!("purlis: an info line purlis-core raised on purpose, for a test");
}

/// **A named timeout expired** (FS-M1a, #7893): `name`, this code's own word for what waited,
/// gave up after `after`. Written to this log at `info`, so a slow moment the slow log holds can
/// be matched to the deadline that ended it: on 2026-11-27 a 30 s wait could have been git's
/// read or the session host's answer, and nothing said which.
pub fn expired(name: &'static str, after: std::time::Duration) {
    tracing::info!(
        timeout = name,
        after_ms = u64::try_from(after.as_millis()).unwrap_or(u64::MAX),
        "purlis: a timeout expired: {name}, after {} ms",
        after.as_millis()
    );
}

/// What every day's log file is named from: `charter.<YYYY-MM-DD>.log`.
pub(crate) const FILE_PREFIX: &str = "charter";

/// The file in `dir` that today's events go to.
///
/// **Blocking, on purpose.** `tracing-appender`'s non-blocking writer hands lines to a thread
/// and loses whatever it still holds when the process ends without dropping its guard, which
/// is how this app ends: an abort on a panic (`crate::panicend`), and `std::process::exit` on a second launch. The
/// app says little, so a write on the thread that said it costs nothing anyone can notice.
fn daily_file(dir: &Path) -> std::io::Result<RollingFileAppender> {
    RollingFileAppender::builder()
        .rotation(Rotation::DAILY)
        .filename_prefix(FILE_PREFIX)
        .filename_suffix("log")
        .max_log_files(DAYS_KEPT)
        .build(dir)
        .map_err(std::io::Error::other)
}

/// Every event that passes the filter, to `file` when there is one and to `screen`.
fn subscriber_to(
    file: Option<RollingFileAppender>,
    screen: impl for<'a> MakeWriter<'a> + Send + Sync + 'static,
) -> impl tracing::Subscriber + for<'a> tracing_subscriber::registry::LookupSpan<'a> + Send + Sync {
    let (kept, keeping) = reload::Layer::new(crate::detailedlog::kept(false));
    let _ = KEEPING.set(keeping);
    tracing_subscriber::registry()
        .with(kept)
        .with(file.map(|file| {
            tracing_subscriber::fmt::layer()
                .with_ansi(false)
                .with_writer(Redacting(file))
                .with_filter(no_spans())
        }))
        .with(terminal(screen))
}

/// **Events alone, never a span** (FS-M1a, #7893): what the fmt layers are filtered to, so an
/// event inside the app's `answer` span reads as it did before there was one, with no
/// `answer{…}:` scope before it, and no span's fields are formatted into a string as it opens.
/// The answer spans are read by [`crate::slowlog::answers`] alone.
fn no_spans<S>() -> impl tracing_subscriber::layer::Filter<S> + Send + Sync {
    tracing_subscriber::filter::filter_fn(|meta| !meta.is_span())
}

/// A writer that holds each event whole and lets it through only once it has been asked
/// whether it looks like it holds a credential.
///
/// `fmt` formats an event into one buffer and writes it with one `write_all`, but nothing
/// promises that, so the event is collected here and judged on drop, when it is complete.
struct Redacting<M>(M);

impl<'a, M: MakeWriter<'a>> MakeWriter<'a> for Redacting<M> {
    type Writer = Held<M::Writer>;

    fn make_writer(&'a self) -> Self::Writer {
        Held {
            event: Vec::new(),
            to: self.0.make_writer(),
        }
    }
}

/// One event on its way to `to`.
struct Held<W: Write> {
    event: Vec<u8>,
    to: W,
}

impl<W: Write> Write for Held<W> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.event.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<W: Write> Drop for Held<W> {
    fn drop(&mut self) {
        let event = String::from_utf8_lossy(&self.event);
        let said = redacted(&event);
        // A log that cannot be written is let go: there is nowhere left to say so.
        let _ = self.to.write_all(said.as_bytes());
        let _ = self.to.flush();
    }
}

/// `event`, or in its place a line naming the kind of credential it looks like it holds.
///
/// The whole event goes, and not the one line: an event can span lines (a PEM block's body
/// is lines of base64 no rule recognises), and a log is read to find out what happened, which
/// a timestamp without its message does not say anyway.
fn redacted(event: &str) -> Cow<'_, str> {
    match what_it_holds(event) {
        Some(kind) => Cow::Owned(format!(
            "[redacted: an event that looks like it holds {kind}]\n"
        )),
        None => Cow::Borrowed(event),
    }
}

/// The kind of secret or personal data `event` looks like it holds, or `None`. Three nets, the
/// widest charter has:
///
/// - [`crate::secretshape::found_as_read`]: what a plane save refuses, a credential assignment
///   included, as written and through its escapes (#1315).
/// - [`crate::secretshape::leaks`] and [`crate::secretshape::escaped_leaks`], a line at a
///   time: what an agent's commit is scanned for, which adds gitleaks' vendor shapes and
///   personal data (an email address, a card number, an ID number).
/// - A field named for a token or a secret (`access_token=`, `client_secret:`, a JSON
///   `"auth_token":`). `found`'s assignment rule keeps Python's word boundary, so it does not
///   see `token` inside `access_token`, and it has to stay Python's for the plane save. A log
///   is not code, so this rule needs no such care.
fn what_it_holds(event: &str) -> Option<&'static str> {
    if holds_a_value_kept_out(event) {
        return Some("a forge token purlis holds");
    }
    // A vault value this process read or stored, whatever its shape (#1872). Fails closed as
    // the memory of them does: where one could not be remembered, every event is redacted.
    if crate::secrets::seen::holds(event) {
        return Some("a vault value purlis read");
    }
    if let Some((_, kind)) = crate::secretshape::found_as_read(None, event) {
        return Some(kind);
    }
    if let Some(leak) = event.lines().find_map(|line| {
        crate::secretshape::leaks(line)
            .into_iter()
            .chain(
                crate::secretshape::escaped_leaks(line)
                    .into_iter()
                    .map(|(leak, _)| leak),
            )
            .next()
    }) {
        return Some(leak.kind);
    }
    secret_named_field()
        .is_match(event)
        .then_some("a field named for a token or a secret")
}

/// The values this process holds that no event may carry, whatever their shape: a forge token
/// with no prefix (a GitLab OAuth token, a GHES or self-managed token) is nothing the shape rules
/// above recognise, so the value itself is checked for (#1814). Each is a [`SecretString`],
/// wiped when the process lets go of it.
static KEPT_OUT: std::sync::Mutex<Vec<secrecy::SecretString>> = std::sync::Mutex::new(Vec::new());

/// Values shorter than this are not kept out: a short one would redact ordinary words.
const SHORTEST_KEPT_OUT: usize = 8;

/// From now on, an event that holds `value` anywhere is replaced by a line naming the kind,
/// here and on standard error. Called with every forge token this process signs in with or
/// reads ([`crate::forge::accounts`]). Kept for the life of the process: a token signed out of
/// can still work at its forge.
pub fn keep_out(value: &secrecy::SecretString) {
    use secrecy::ExposeSecret;
    if value.expose_secret().len() < SHORTEST_KEPT_OUT {
        return;
    }
    let mut kept = KEPT_OUT.lock().unwrap_or_else(|e| e.into_inner());
    if !kept
        .iter()
        .any(|have| have.expose_secret() == value.expose_secret())
    {
        kept.push(value.clone());
    }
}

/// How many values [`keep_out`] was given, and the length in bytes of the longest (#1872): what
/// a caller that keeps a masked text keys it by, and how much of a cut text's end it masks.
/// Values are only ever added, so the count changes whenever what is kept out does.
pub fn kept_out_extent() -> (usize, Option<usize>) {
    use secrecy::ExposeSecret;
    let kept = KEPT_OUT.lock().unwrap_or_else(|e| e.into_inner());
    (
        kept.len(),
        kept.iter().map(|value| value.expose_secret().len()).max(),
    )
}

/// Whether `text` holds a value [`keep_out`] was given: what an error path checks before it
/// says anything, as the log does before it writes.
pub fn holds_a_value_kept_out(text: &str) -> bool {
    use secrecy::ExposeSecret;
    KEPT_OUT
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .any(|value| text.contains(value.expose_secret()))
}

/// `text` with every value [`keep_out`] was given replaced by `[a token purlis holds]`.
pub fn without_values_kept_out(text: &str) -> String {
    use secrecy::ExposeSecret;
    let kept = KEPT_OUT.lock().unwrap_or_else(|e| e.into_inner());
    let mut said = text.to_string();
    for value in kept.iter() {
        if said.contains(value.expose_secret()) {
            said = said.replace(value.expose_secret(), "[a token purlis holds]");
        }
    }
    said
}

/// `<anything>token` or `<anything>secret`, an optional closing quote, `:` or `=`, then a value
/// of six characters or more: the same length `found`'s assignment rule asks for.
fn secret_named_field() -> &'static Regex {
    static FIELD: OnceLock<Regex> = OnceLock::new();
    FIELD.get_or_init(|| {
        Regex::new(r#"(?i)[a-z0-9_-]*(?:token|secret)["']?\s*[:=]\s*["']?[^\s"']{6}"#)
            .expect("a pattern this module wrote")
    })
}

#[cfg(test)]
mod tests;
