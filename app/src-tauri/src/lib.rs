// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The app's Rust side: what the UI can ask the core to do, as commands generated into
//! TypeScript by `tauri-specta`, so no shape is written by hand on either side.

// First, so its macros are defined for everything below.
#[macro_use]
mod ipc_commands;

/// `tauri::generate_context!`, with its arguments, in the one place that allows it: Tauri's own
/// expansion prints with `eprintln!`, which `clippy.toml` refuses in this crate (#647). The
/// allow is for Tauri's code, not charter's. Above every module, so each of them can use it.
///
/// **Every input the expansion reads is one rustc is told of** (#7737): Tauri reads the config
/// `tauri build --config` merges in (the `TAURI_CONFIG` variable) and the capabilities and
/// permissions tauri-build left in `OUT_DIR` with plain reads, which rustc's dep-info never
/// names. sccache keys a compile on what dep-info names, so it answered the window bench's build
/// with an app compiled under the e2e capability before `set_focus` was added to it (run
/// 46275248229). Included below, they are inputs of this crate like its sources.
macro_rules! tauri_context {
    ($($arg:tt)*) => {{
        #[allow(clippy::disallowed_macros)]
        let context = tauri::generate_context!($($arg)*);
        context
    }};
}

/// What `tauri_context!`'s expansion reads, included so rustc's dep-info names it (#7737).
const _: [&[u8]; 4] = [
    include_bytes!("../tauri.conf.json"),
    include_bytes!(concat!(env!("OUT_DIR"), "/tauri-config.json")),
    include_bytes!(concat!(env!("OUT_DIR"), "/capabilities.json")),
    include_bytes!(concat!(env!("OUT_DIR"), "/acl-manifests.json")),
];

mod about;
mod activity;
mod agentidentity;
mod alerts;
#[cfg(test)]
mod anystep;
mod arrived;
mod artifact_links;
mod artifact_places;
mod artifact_search;
mod artifactdiscuss;
mod artifacts;
mod asking;
mod asknotify;
mod askoutcome;
mod askplaces;
mod askrules;
mod askwrites;
mod atlimit;
mod autohibernate;
mod autosave;
mod awayrunners;
mod blockedsave;
mod branchwatch;
mod brokered;
mod browserfiles;
mod browserlimits;
mod browserneedsyou;
mod browserproof;
mod browsers;
mod buildslots;
mod carriedmerges;
mod changes;
mod chatbrowsers;
mod chatcard;
mod chatevents;
mod chatlisting;
mod chatmoves;
mod chatpush;
mod chats;
mod clipath;
mod clonevouch;
#[cfg(unix)]
mod codeseed;
mod createproject;
mod curation;
mod gitlabaccess;
// Each chat's finishes, for its finish rows (R-241, R-178, T1-31).
mod finishedturns;
// A block's Tell the chat… (T1-33, Q267): purlis's own line, typed through T1-36's way in.
mod blockways;
mod dispatchlost;
mod heldacts;
mod heldlost;
mod layout;
mod mergeholds;
mod pane_links;
mod questiontrail;
// A chat's Chat log (R-224, T1-27).
mod chatlog;
// The Devices view (#2052).
mod clusterpools;
mod devices;
mod diagnostics;
mod diskwait;
mod dispatchaway;
mod dispatched;
mod dispatches;
mod dispatchgrants;
mod dispatchlimits;
mod dispatchunattended;
mod dockerpools;
mod doctor;
mod doing;
#[cfg(feature = "e2e")]
mod e2eforge;
mod editortab;
#[cfg(unix)]
mod nativefollow;
#[cfg(unix)]
mod nativehosts;
// The browser engine's first download, shown as it goes (#2207).
mod enginedownload;
// When the browser engine cannot make its sandbox here (#2835).
mod enginesandbox;
mod extensions;
mod filewatch;
mod findfiles;
mod finished;
mod firstrun;
mod firsttask;
mod folderback;
mod foldersapply;
mod forgeaccounts;
mod forgepkce;
#[cfg(feature = "forge-wiring")]
mod forgeroute;
#[cfg(feature = "forge-wiring")]
mod forgewiring;

/// **The forge route is on** (one login, ADR 0128, slice K): the feature is declared and is a
/// default one, so every build of the app has it. Ungated, so a build with the feature off (a
/// deliberate `--no-default-features`) runs it too and says so.
#[cfg(test)]
mod forge_wiring_is_on_by_default {
    #[test]
    fn the_apps_manifest_declares_the_feature_and_a_default_turns_it_on() {
        let manifest = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"))
            .expect("the app's manifest");
        assert!(
            manifest.contains("\nforge-wiring = ["),
            "the feature is declared"
        );
        let defaults: Vec<&str> = manifest
            .lines()
            .filter(|line| line.trim_start().starts_with("default"))
            .filter(|line| line.contains('='))
            .collect();
        assert!(
            defaults.iter().any(|line| line.contains("forge-wiring")),
            "no default feature turns the forge route on: {defaults:?}"
        );
    }
}
mod getproject;
mod gitbroker;
mod goingaway;
mod handoff;
mod harnessdecls;
mod harnessicon;
mod heard;
mod hibernation;
mod homefacts;
mod homepush;
mod hooks;
mod host;
mod hostforge;
mod inboxupdates;
mod machineprofiles;
mod mainwatch;
mod onelogin;
mod personaskills;
mod policypress;
mod regenerate;
mod routergrade;
mod scriptless;
mod signingsetup;
mod signinsended;
mod signinwatch;
mod skillchange;
mod skilldrafts;
mod skillfiles;
mod skillgrade;
mod skillhistory;
mod skillpublish;
mod skillrun;
mod skillset;
mod skillsources;
mod skillstudio;
mod slowlog;
mod useskill;
// Called on Linux alone, where the session bus can be missing; its tests run everywhere.
#[cfg(all(test, unix))]
mod behaviour;
mod detailedlog;
mod freshkept;
#[cfg(unix)]
mod hostedasks;
mod hostedconfinement;
#[cfg(unix)]
mod hostedsessions;
mod hostfailing;
mod hostlost;
#[cfg(unix)]
mod hostsaving;
mod humanedits;
mod inputlanes;
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod instance;
mod ipc;
mod killswitch;
mod kubectl;
mod lifecycle;
mod live;
mod lockpress;
mod lockshown;
mod lockwarning;
mod loginasks;
#[cfg(unix)]
mod loginitems;
mod mcpfailed;
mod measure;
mod memories;
mod mergeseen;
mod mergewatch;
pub mod nativecrash;
mod nativewindow;
mod navguard;
mod network;
mod notheld;
mod notknown;
mod off_the_main_thread;
mod oldplugins;
mod onboarding;
mod opener;
mod overlimit;
#[cfg(unix)]
pub mod ownbuild;
mod panels;
mod panics;
mod passon;
mod pasteread;
mod pausing;
mod personas;
mod phonefollows;
mod phonereads;
mod phones;
mod phonescreens;
mod phonestart;
mod piecefiles;
mod pin;
mod pinproposals;
mod planes;
mod planewatch;
mod poolchange;
mod poolconnection;
#[cfg(unix)]
mod pooldisks;
mod poolfollow;
mod poolprofiles;
mod poolsetuptab;
mod poolsignin_confirm;
mod poolstatus;
mod pooltools;
mod poolwarm;
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod portal;
mod prerequisites;
mod projectready;
mod projectsettings;
mod proposals;
mod readiness;
mod readonly;
mod rebrief;
mod reconnecting;
mod references;
mod remotequestion;
mod removalasks;
mod repolist;
mod reportconsent;
mod reportdrafts;
// Read by tests alone until an act of the Repos view is built (F2.1, #8152).
#[cfg(test)]
mod personcommands;
mod reposacts;
mod reposevents;
mod reposmodel;
mod requestends;
mod restored;
mod restoring;
#[cfg(unix)]
mod routedsessions;
#[cfg(unix)]
mod runnercode;
mod runnerdispatches;
mod runnerfiles;
mod runnerlinks;
mod runnerlog;
mod runnerresume;
mod runnerwrites;
mod sandboxchoose;
mod sandboxing;
mod savefix;
mod saving;
mod screenfit;
mod searchfiles;
mod secretasks;
mod secretasksteps;
mod secretfills;
#[cfg(unix)]
mod separating;
#[cfg(unix)]
mod sessionhost;
mod sessions;
mod setaside;
mod settings;
mod silence;
mod slowstart;
mod smartclose;
mod specimen;
mod staleclones;
mod startanyway;
mod startkept;
mod startnotes;
mod startstep;
mod starttiming;
mod statecache;
mod stopping;
#[cfg(test)]
mod storythemes;
mod stuck;
mod sweeper;
mod syscontrast;
mod tabwindows;
mod taskblocks;
mod taskbrief;
mod taskchanges;
mod taskdisk;
mod tasksused;
mod themedrafts;
mod themegallery;
mod themewatch;
mod thismachine;
mod todos;
mod turnfeed;
mod typingtimed;
mod unicoderule;
mod unstarted;
mod updates;
mod usage;
mod usagedata;
mod vaultroute;
mod vaults;
mod vaultswaiting;
mod views;
mod waitback;
mod waitends;
mod waitstarts;
mod watchset;
mod windowevents;
mod windowprefs;
mod windows;
mod workcache;
mod workitem;
mod worklinks;
mod workmodel;
mod workspaces;
mod workspacewrites;
mod workstart;
mod worktrees;
mod yoursandbox;

use std::path::PathBuf;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use purlis_core::engine::Size;
use purlis_core::harness::Harness;
use purlis_core::reopen::{Chat, Fresh, Reopened};
use tauri::Emitter;
use tauri::Manager;
use tauri::ipc::Channel;
use tauri_specta::{Builder, collect_commands};

use hooks::Moved;
use lifecycle::Quitting;
use planes::{Launch, PlaneId, Planes, Restoring, Showing};

/// The command-line binary a hook runs, or none when the app cannot find one.
///
/// Its own directory first, because the app and the binary are built and shipped together —
/// the one on `PATH` may be an older install, or the Python charter, and a hook pointed at
/// either would be answering a different program's idea of these events. `CHARTER_BINARY`
/// overrides it, which is how a scenario test points the hooks at the binary it just built.
///
/// Beside the app, `purlis` first — the command line itself — and then `charter`, the alias
/// that runs it (RN-3), so a build that carries only the old name still arms its hooks.
///
/// It must EXIST: arming a hook at a path that is not there would put an error in the
/// harness's log on every single event, which is worse than the chats reading `unknown`.
pub(crate) fn charter_binary() -> Option<PathBuf> {
    let named = purlis_core::envvar::var_os("PURLIS_BINARY").map(PathBuf::from);
    let dir = std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.to_owned()));
    let beside = purlis_core::cliname::INSTALLED
        .iter()
        .filter_map(move |name| Some(dir.as_ref()?.join(name)));
    named.into_iter().chain(beside).find(|path| path.is_file())
}

/// The shims a shell tab finds first on its `PATH`, written under the app's data directory to
/// run `binary` (ADR 0062). None where they cannot be: a shell tab is then a plain shell, which
/// is what it was before there were any, and the reason is said unless it is the platform's.
fn shell_tab_shims<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    binary: &std::path::Path,
) -> Option<purlis_core::shellguard::Shims> {
    let dir = app.path().app_data_dir().ok()?.join("shims");
    let shims = purlis_core::shellguard::Shims::at(&dir);
    match shims.write(binary) {
        Ok(()) => Some(shims),
        Err(why) if why.kind() == std::io::ErrorKind::Unsupported => None,
        Err(why) => {
            tracing::warn!(
                "purlis: no shell shims at {} ({why}); a harness started in a shell will not be \
                 warned about",
                dir.display()
            );
            None
        }
    }
}

/// The git hooks a harness chat commits through (SQ-16), written under the app's data directory
/// to run `binary`. None where they cannot be: a chat's commits are then not scanned, and the
/// reason is said unless it is the platform's.
fn chat_git_hooks<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    binary: &std::path::Path,
) -> Option<purlis_core::githooks::GitHooks> {
    let dir = app
        .path()
        .app_data_dir()
        .ok()?
        .join(purlis_core::hoststart::GIT_HOOKS);
    let hooks = purlis_core::githooks::GitHooks::at(&dir);
    match hooks.write(binary) {
        Ok(()) => Some(hooks),
        Err(why) if why.kind() == std::io::ErrorKind::Unsupported => None,
        Err(why) => {
            tracing::warn!(
                "purlis: no git hooks at {} ({why}); a chat's commits will not be scanned \
                 for secrets",
                dir.display()
            );
            None
        }
    }
}

/// What the app ships that a chat is armed with, found once at launch.
///
/// A property of this build and not of a project, so every plane arms with the same one.
#[derive(Debug, Clone)]
#[cfg_attr(not(test), derive(Default))]
pub(crate) struct Shipped {
    /// The `charter` every hook runs ([`charter_binary`]).
    pub binary: Option<PathBuf>,
    /// The Claude Code plugin a chat loads (`purlis_core::plugin`), inside the bundle.
    pub plugin: Option<PathBuf>,
    /// The shims a shell tab finds first on its `PATH` (ADR 0062), written at launch under the
    /// app's data directory — none where they could not be written, or off unix.
    pub shims: Option<purlis_core::shellguard::Shims>,
    /// The git hooks every harness chat commits through (SQ-16), written at launch under the
    /// app's data directory — none where they could not be written, or off unix.
    pub git_hooks: Option<purlis_core::githooks::GitHooks>,
}

/// **In the tests, a build that ships its binary and plugin**: a stand-in `purlis` that does
/// nothing, and an empty plugin folder.
///
/// A Claude Code chat starts sandboxed in every project, at the floor where the project has not
/// turned the full sandbox on (#2071), and a sandboxed chat is refused where the app cannot arm
/// its harness with its own binary. Every build the person runs ships one; so does every test's,
/// unless a test says otherwise by naming its own `Shipped`. The stand-in is never the test
/// binary itself: a hook run with it would start the tests again.
#[cfg(test)]
impl Shipped {
    /// A build that ships nothing: no binary, no plugin, no shims and no git hooks.
    pub(crate) fn nothing() -> Self {
        Self {
            binary: None,
            plugin: None,
            shims: None,
            git_hooks: None,
        }
    }
}

#[cfg(test)]
impl Default for Shipped {
    fn default() -> Self {
        static SHIPPED: std::sync::OnceLock<(tempfile::TempDir, PathBuf, PathBuf)> =
            std::sync::OnceLock::new();
        let (_, binary, plugin) = SHIPPED.get_or_init(|| {
            // Beside this test's own program, as an install is beside the app: outside every
            // plane and every temp folder a sandboxed chat writes, where its kit is refused.
            let beside = std::env::current_exe()
                .ok()
                .and_then(|exe| exe.parent().map(std::path::Path::to_path_buf))
                .expect("this test's own folder");
            let dir = tempfile::tempdir_in(beside).expect("a folder for the stand-in binary");
            let binary = stand_in::program(dir.path(), "purlis", "#!/bin/sh\nexit 0\n");
            let plugin = dir.path().join("plugin");
            std::fs::create_dir_all(&plugin).expect("a folder for the stand-in plugin");
            (dir, binary, plugin)
        });
        Self {
            binary: Some(binary.clone()),
            plugin: Some(plugin.clone()),
            shims: None,
            git_hooks: None,
        }
    }
}

/// What rename-local moves the harness plugin with at launch (RN-8): this app's `charter` and
/// its bundled plugin on the build that brings the installed plugin up to date on its own
/// (`plugin_install::refreshes_on_its_own`). A development build hands no bundle, so it only
/// keeps Claude Code's registration pointing at the copy the move carried (D-RN8-13). A fenced
/// build touches no harness's configuration at all.
#[cfg(not(feature = "e2e"))]
fn plugin_to_move(app: &tauri::AppHandle) -> Option<purlis_core::plugin_install::Machine> {
    use purlis_core::plugin_install as install;
    if purlis_core::fence::FENCED {
        return None;
    }
    let binary = charter_binary().or_else(|| std::env::current_exe().ok())?;
    let binary = binary.canonicalize().unwrap_or(binary);
    let bundle = install::refreshes_on_its_own(false, cfg!(debug_assertions))
        .then(|| bundled_plugin(app))
        .flatten();
    install::Machine::from_env(binary, bundle).ok()
}

/// Re-run `charter plugin install` for each harness whose installed copy runs this app's
/// `charter` and is out of date (`purlis_core::plugin_install::refresh` has the rule), on a
/// thread of its own. Said on standard error, as `charter plugin install` says it; a harness
/// with nothing to do says nothing.
fn refresh_installed_plugin(binary: PathBuf, plugin: PathBuf) {
    use purlis_core::plugin_install as install;
    if !install::refreshes_on_its_own(purlis_core::fence::FENCED, cfg!(debug_assertions)) {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("charter-plugin-refresh".into())
        .spawn(move || {
            // Resolved, as the `charter` that installed the copy named itself: a hook's path
            // compared with an unresolved one would call every copy somebody else's.
            let binary = binary.canonicalize().unwrap_or(binary);
            let machine = match install::Machine::from_env(binary, Some(plugin)) {
                Ok(machine) => machine,
                Err(why) => {
                    tracing::warn!("purlis: the installed plugin was not checked: {why}");
                    return;
                }
            };
            let outcomes = install::refresh(&machine);
            if !outcomes.is_empty() {
                let said = if install::failed(&outcomes) {
                    "could not bring the installed plugin fully up to date with this app; \
                     `purlis plugin install` says why"
                } else {
                    "brought the installed plugin up to date with this app"
                };
                // One event, without the newline `render` ends on: the log adds its own.
                tracing::info!(
                    "purlis: {said}\n{}",
                    install::render(&outcomes, false).trim_end()
                );
            }
        });
}

/// The host's event log, opened once for the process (FD-9). A machine with no data home, or
/// one whose data home is refused, runs without it and says why: every chat still works, and
/// only the record of its hook calls is missing.
///
/// **Never opened by the window where chats run in the session host** (#2003, #2005): the host
/// writes it, and the window hands it every write (`where_chats_run`), so the device has one
/// writer.
fn events() -> Option<hooks::Events> {
    // The session host writes it: the window only says where it is.
    if cfg!(unix) {
        if let Some(dir) = purlis_core::eventlog::Recorder::dir_on_this_machine() {
            let _ = EVENT_LOG.set(Ok(dir));
        }
        return None;
    }
    // Where there is no session host the window still holds the log, though no chat runs.
    let opened = purlis_core::eventlog::Recorder::open();
    let _ = EVENT_LOG.set(match &opened {
        Ok(recorder) => Ok(recorder.dir().to_path_buf()),
        Err(why) => Err(EventLogRefused {
            kind: why.kind(),
            why: why.to_string(),
        }),
    });
    match opened {
        Ok(recorder) => Some(hooks::Events::here(recorder)),
        Err(why) => {
            tracing::warn!("purlis: no event log ({why}); hook calls are not recorded");
            None
        }
    }
}

/// What opening the event log answered: its directory, or why there is none. The doctor's
/// `event log` row reads it.
pub(crate) static EVENT_LOG: std::sync::OnceLock<Result<std::path::PathBuf, EventLogRefused>> =
    std::sync::OnceLock::new();

/// Why the event log was not opened, kept for the doctor's row: the kind picks the repair.
#[derive(Debug, Clone)]
pub(crate) struct EventLogRefused {
    pub kind: std::io::ErrorKind,
    pub why: String,
}

/// Where the bundled plugin is, or none when this build has none.
///
/// Tauri's resource directory: `Contents/Resources` in a macOS bundle, `/usr/lib/charter` in a
/// `.deb` and an AppImage, and the directory the executable is in for a development build.
/// It must hold the plugin's manifest: `--plugin-dir` pointed at a directory that is not one
/// would start every chat with an error.
fn bundled_plugin(app: &tauri::AppHandle) -> Option<PathBuf> {
    plugin_in(&app.path().resource_dir().ok()?)
}

/// [`bundled_plugin`], for the window's session host, which has no window to ask: the same
/// resources folder, as Tauri finds it beside this program (#2171).
pub(crate) fn bundled_plugin_here() -> Option<PathBuf> {
    let package = tauri::PackageInfo {
        name: PRODUCT_NAME.to_owned(),
        version: env!("CARGO_PKG_VERSION").parse().ok()?,
        authors: env!("CARGO_PKG_AUTHORS"),
        description: env!("CARGO_PKG_DESCRIPTION"),
        crate_name: env!("CARGO_PKG_NAME"),
    };
    plugin_in(&tauri::utils::platform::resource_dir(&package, &tauri::Env::default()).ok()?)
}

/// The app's name as `tauri.conf.json`'s `productName` says it: where Linux packages put its
/// resources.
const PRODUCT_NAME: &str = "purlis";

/// The plugin in the resources folder `resources`, where it is there whole.
fn plugin_in(resources: &std::path::Path) -> Option<PathBuf> {
    let dir = resources.join(PLUGIN_DIR);
    dir.join(".claude-plugin")
        .join("plugin.json")
        .is_file()
        .then_some(dir)
}

/// The plugin's directory, in the repository beside `tauri.conf.json` and in the bundle's
/// resources alike.
pub(crate) const PLUGIN_DIR: &str = "plugin";

/// What the window is sent whenever a chat moves.
///
/// **Whether to interrupt the person is not this move's to say** (#1694, I-7): a move can
/// bring an ask or take one away, so the asks notifier reads the registry again
/// (`asknotify::moved`), and only an ask it has not told before raises a notification; a move
/// that interrupts (`Moved::interrupts`) says the chat waits anew. A chat waiting on its
/// background agents is not in the queue (#1626), so it raises none.
fn told(app: &tauri::AppHandle, moved: Moved) {
    asknotify::moved(app, &moved);
    // A page on `purlis.chats` is a reader of the board too (#6235).
    chatlisting::moved(&moved.plane, moved.session);
    artifacts::live::chats_moved(app, &moved.plane, moved.session);
    if let Some(batches) = app.try_state::<chatevents::Batches>() {
        batches.tell(chatevents::ChatEvent::Moved(moved));
    }
}

/// The event a second launch sends the window: the directory it was run in, for the window to
/// open as a project.
///
/// The window and not the core, deliberately. Opening a plane is gated (ADR 0035) and the gate
/// ends in a dialog, so the one caller that can carry it through is the one with a window.
/// This handler resolving the plane and opening it here would be the second resolver and the
/// second gate — the `resolve`-against-`command_root` split that cost M2.16 a day, and the
/// `plane_root`-against-`find_root` split ADR 0034 was written to close.
pub(crate) const SECOND_LAUNCH: &str = "open-plane";

/// A second launch arrived: its directory goes to the window, which takes it through the same
/// opener every other path uses and opens it **as another project tab**.
///
/// Until tabs existed the window could only say so on screen — it already held a project, and
/// a second one had nowhere to go. That was the last of ADR 0033's "hands its plane to the
/// process already running" still unspent.
///
/// A directory charter cannot say anything about is not sent. The second process has already
/// exited by then, so there is nobody to tell and nothing on screen would explain a message
/// about a directory the operator is no longer standing in.
fn second_launch(app: &tauri::AppHandle, cwd: &str) {
    if cwd.is_empty() {
        return;
    }
    // To the main window alone: every window would otherwise open it as a tab of its own.
    // If another window already holds that project, the main window's open finds so and
    // raises that window instead (`show_window_holding`).
    let _ = app.emit_to(windows::MAIN, SECOND_LAUNCH, cwd);
}

/// A view a pane has open, and what its terminal has to match to show the session as it is:
/// the size the screen was drawn for, so what was wrapped stays wrapped, and how much history
/// the core is keeping, so the pane keeps the same.
#[derive(serde::Serialize, specta::Type)]
struct Watching {
    view: u32,
    columns: u16,
    rows: u16,
    scrollback: u32,
    /// What Shift+Enter sends: the newline of the harness the session runs
    /// (`Chats::newline`: a built-in's or a declared harness's), or none for a shell, which
    /// keeps the terminal's own Enter.
    newline: Option<String>,
    /// How many lines of history the session keeps above those the view was drawn with
    /// (#4742): what the pane asks for, with a larger `history`, as the person scrolls up.
    older: u32,
}

/// When this process started, as close to it as the app can see.
static STARTED: LazyLock<Instant> = LazyLock::new(Instant::now);

/// Says how far the launch has got, when `CHARTER_LAUNCH_LOG` is set.
///
/// A desktop app that hangs on the way up has nothing to show for it — no window, and on
/// some desktops not even an icon — and the interesting part happens before any of the app
/// can report anything. This is the thread to pull: each step, with the time it was
/// reached. Silent unless the variable is set, which nothing but a person debugging does.
fn reached(step: &str) {
    if launch_log_on() {
        tracing::info!(
            "charter-launch {:>5} ms  {step}",
            STARTED.elapsed().as_millis()
        );
    }
}

/// Whether the launch log ([`reached`]) is on: `PURLIS_LAUNCH_LOG` is set.
fn launch_log_on() -> bool {
    purlis_core::envvar::var_os("PURLIS_LAUNCH_LOG").is_some()
}

/// How many CSS pixels of the leading edge macOS's window controls occupy.
///
/// The close, minimise and zoom buttons sit at x = 20, 40 and 60 and are 12 px across, so the
/// group ends at 72; this is that, rounded up to the next multiple of six so a title bar that
/// starts here is not one pixel off the last button. The window's own gutter is added on top
/// of it in `App.css` rather than folded in, because the gutter is the same on every platform
/// and this is not.
///
/// **A constant and not a measurement, because there is nothing to measure.** `NSWindow` gives
/// no public geometry for the button group, and the number has been 20/40/60 since Big Sur.
/// It is here rather than in the stylesheet so that the fact it is macOS's — not charter's —
/// is written where `cfg!(target_os)` decides it.
const MACOS_WINDOW_CONTROLS: u32 = 78;

/// What the operating system has already spent of the window's own title bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct TitleBarRoom {
    /// Whether charter's bar is drawn UNDERNEATH the system's window controls.
    ///
    /// True only where `tauri.conf.json`'s `titleBarStyle: "Overlay"` is honoured, which is
    /// macOS alone — every other platform ignores the key and keeps drawing its own title bar
    /// above the webview, so charter's bar is a row inside the window rather than the title
    /// bar itself, and nothing is reserved.
    pub overlaid: bool,
    /// How many CSS pixels at the leading edge the system's controls occupy, or zero.
    pub reserved: u32,
}

/// Where charter's title bar may start.
///
/// **Asked of the binary and never sniffed from a user agent.** The one fact that decides this
/// is whether `titleBarStyle: "Overlay"` in `tauri.conf.json` was honoured, and that is a
/// property of the target this binary was built for — which `cfg!` knows exactly and a
/// `navigator.userAgent` string only guesses at. It is also why this is a command rather than
/// a stylesheet constant: one frontend bundle is built per target by the same CI job that
/// builds the binary, but nothing in the bundle is told which target it landed in.
///
/// The window asks once, after the first frame, and the bar shifts right by
/// [`MACOS_WINDOW_CONTROLS`] when the answer lands. That settle is deliberate: the alternative
/// is awaiting an IPC round trip before `createRoot().render()`, which puts a command between
/// the process starting and the first frame — the one thing `main.tsx` is written to avoid
/// (ADR 0026's 2 s cold start). A title bar that finishes placing itself a millisecond after
/// it is drawn is the same settle the project strip, the workspace strip and the status line
/// all already have.
#[tauri::command]
#[specta::specta]
fn title_bar_room() -> TitleBarRoom {
    let overlaid = cfg!(target_os = "macos");
    TitleBarRoom {
        overlaid,
        reserved: if overlaid { MACOS_WINDOW_CONTROLS } else { 0 },
    }
}

/// Whether the first frame has been reported, so a webview reload is not a second launch.
static FIRST_FRAME: AtomicBool = AtomicBool::new(false);

/// The window says its first frame is on screen, which is where cold start ends.
///
/// It answers with the one line to put on screen when that took longer than the limit, with the
/// relaunch it suggests for Copy command (NO-4), and with nothing when it did not. An operator
/// who launched charter from an icon has no standard error to read, and a start that took half a
/// minute with no window has to say why somewhere they can see it (charter-app#24). Only the
/// first call is answered: a webview that reloads has not started the process again.
///
/// `CHARTER_BENCH_LOG` — which only `tools/bench.mjs` sets — also prints the number here.
#[tauri::command]
#[specta::specta]
fn first_frame() -> Option<slowstart::SlowStart> {
    let took = STARTED.elapsed();
    if purlis_core::envvar::var_os("PURLIS_BENCH_LOG").is_some() {
        println!("charter-bench first-frame {}", took.as_millis());
    }
    if FIRST_FRAME.swap(true, Ordering::SeqCst) {
        return None;
    }
    slowstart::why(took, std::env::consts::OS)
}

/// What this launch had to go on, and the plane it opened — or the fact that it opened none.
///
/// **Never an error.** The working directory is a HINT: it is resolved once, at startup, to
/// decide which plane the first window opens, and after that a window's plane is explicit and
/// the working directory is never consulted again. A launch that resolved no plane leaves the
/// app running and holding nothing, which is a state the window draws rather than a failure
/// it reports.
#[tauri::command]
#[specta::specta]
fn plane_at_launch(launch: tauri::State<'_, Launch>) -> Launch {
    (*launch).clone()
}

/// Every plane this process is holding, by id.
///
/// There can be none, and none is an ordinary state: it is what an app launched outside any
/// plane comes up in, and what it returns to when the last project is closed.
#[tauri::command]
#[specta::specta]
fn open_planes(planes: tauri::State<'_, Planes>) -> Vec<PlaneId> {
    planes.open_now()
}

/// Lets go of a plane: its record is written, its sessions are ended, and its hook socket is
/// released. Every window drawing it is told `plane-closed` and takes its tab out, whoever
/// asked (#1242).
///
/// **Nothing of the plane on disk goes.** Closing a project is the app letting go of it, and
/// a plane closed here can be opened again — by this process or another — with everything
/// still in it.
///
/// Its opposite is `opener::open_plane`, which is gated: opening a plane runs what its record
/// names, so it happens behind the operator's yes (ADR 0035). Closing one needs no gate — it
/// only ever does less.
#[tauri::command]
#[specta::specta]
async fn close_plane(app: tauri::AppHandle, plane: PlaneId) -> Result<(), String> {
    // Off the window's thread (#1949): its record is written and its chats are ended. The close
    // holds the project's turn throughout, so an open of it waits until it has let go.
    crate::answer("close_plane", "letting go of the project", move || {
        use tauri::Manager as _;
        let root = app
            .state::<Planes>()
            .held(&plane)
            .ok()
            .map(|held| held.root().to_path_buf());
        app.state::<Planes>().closing(&plane)?.finish();
        // The browsers the window started in it end with it (#2012): none is left with no tab.
        if let Some(root) = root {
            browsers::let_go_of(&app, &root);
        }
        Ok(())
    })
    .await
}

/// One chat the app has open, as the UI draws it and as the quit warning lists it.
#[derive(serde::Serialize, specta::Type)]
struct OpenChat {
    session: u32,
    /// How much its sandbox holds (#2071): `full`, `floor`, or `none` for a chat that runs
    /// with no sandbox; `null` for a shell, or a chat still to start. Its tab draws it.
    #[specta(optional)]
    sandbox: Option<String>,
    /// Why it runs with no sandbox where the floor could not be applied here (#2071, Q2): what
    /// its tab's sandbox mark says beside `none`. `null` for any other chat.
    #[specta(optional)]
    sandbox_why: Option<String>,
    /// **How many sites only its browser reaches** (#2364): its browser sites, for this chat
    /// alone and for every chat here on this machine, that policy leaves in force. Its tab's
    /// sandbox mark says the count; its Network view lists them. `null` where there is none.
    #[specta(optional)]
    browser_sites: Option<u32>,
    /// Its id (ADR 0066), which it keeps across a launch where `session` does not: what the
    /// window keys what it keeps of a chat beyond this launch by, such as the Chats list's
    /// folds (#1687). `null` for a chat that has no id yet.
    #[specta(optional)]
    id: Option<String>,
    name: String,
    cwd: Option<String>,
    /// The harness it runs, by the word the plane calls it — or none for a shell.
    harness: Option<String>,
    /// Whether it is the chat to show: at a launch, the one that was in front at the quit.
    in_front: bool,
    /// The chat its tab shows in place of it, by session, where the person switched the tab
    /// to a task below it (#1486). The window shows it only where that chat is open and below
    /// this one.
    #[specta(optional)]
    shows: Option<u32>,
    /// How many tasks it may have running at once, by the limits in force for it now (#1491,
    /// V100-26): its row says `6 of 6 tasks` at that number. Only for a chat that has a task
    /// open, in a list of rows (`dispatched::RunningLimits`); `null` otherwise.
    #[specta(optional)]
    tasks_limit: Option<u32>,
    /// How many tasks it has running against `tasks_limit`, as a dispatch from it would be
    /// decided: its own tasks that still owe a report, one still starting included. Sent with
    /// the limit, so the window says `6 of 6 tasks` exactly when a seventh would be refused.
    #[specta(optional)]
    tasks_running: Option<u32>,
    /// Where its last dispatch was refused for a limit that a slot frees, and no slot has
    /// freed since (#1498, V100-54): the number that binds and the sentence that says which
    /// limit and where it is changed. Its row says "at its task limit" while it is set.
    #[specta(optional)]
    at_limit: Option<atlimit::AtLimit>,
    /// How many of its dispatches wait until this machine has memory to spare (#1617): its row
    /// says "1 dispatch waits on memory" beside the Dispatches tab's *Not started* list, which
    /// names them. Only in a list of rows, and only where one waits; `null` otherwise.
    #[specta(optional)]
    waiting_on_memory: Option<u32>,
    /// The chat whose tab it has a pane in, by session, where it is not its tab's own chat
    /// (#1489). The window puts a task back beside the session that asked for it, where that
    /// session has a tab; any other chat comes back as a tab of its own.
    #[specta(optional)]
    beside: Option<u32>,
    /// The conversation it was resumed by, where it was. The UI says which happened.
    resumed: Option<String>,
    /// The requests its tasks opened that are still open as far as purlis knows, where it was
    /// resumed or came back at a launch (#10653). `null` where there is none.
    #[specta(optional)]
    requests_open: Option<Vec<waitback::RequestOpen>>,
    /// Why it is a new chat rather than the one it was, where it is.
    fresh: Option<String>,
    /// What a Resume from a session record had to guess because the record could not say it —
    /// its profile, its directory — or none (SI-8e).
    guessed: Option<String>,
    /// Why what it was doing could not be taken from the session host as it was reattached
    /// (#2006), where it could not: its tab says so until the Notice is dismissed.
    #[specta(optional)]
    untaken: Option<String>,
    /// The harness profile it started on, where it started on one.
    profile: Option<String>,
    /// The pool whose runner it runs on (#2048), or `null` for this machine: its tab offers
    /// Move here, and a chat here Move to runner.
    #[specta(optional)]
    pool: Option<String>,
    /// The workspace it works in, or `null` at the project's root (#3453): its tab's move names
    /// the other chats of its workspace, which move with it.
    #[specta(optional)]
    workspace: Option<String>,
    /// Whether Move here brings back a clone its runner's chat made there (#3811): its runner
    /// names the clones it holds (session protocol 1.51). `null` for a chat here, and for one on
    /// a runner before 1.51, whose Move here row says such a clone stays there.
    #[specta(optional)]
    clones_come_back: Option<bool>,
    /// Whether its row offers Hibernate (SC-4a, #7630): its harness resumes a conversation by
    /// id and its session host can hibernate a chat (session protocol 1.96). `null` otherwise:
    /// a shell, a harness that cannot, or a host that would refuse it.
    #[specta(optional)]
    hibernates: Option<bool>,
    /// Why its row's Hibernate is greyed, where it is (#7877): one of the core's reasons it may
    /// not be hibernated (SC-4c, #7632), today `on_a_runner` alone, whose link refuses the act.
    /// `null` for a chat offered Hibernate, and for one offered none.
    #[specta(optional)]
    hibernate_greyed: Option<crate::hibernation::Why>,
    /// **Why it may never be started on its conversation again** (#8486), where it may not:
    /// its row offers no Restart chat, and its ended band no Resume. `runner_gone_before_this_launch`
    /// also has no program, so its pane says how it ended in place of a terminal. `null` for
    /// every other chat.
    #[specta(optional)]
    unresumable: Option<chats::Unresumable>,
    /// The persona it adopted.
    persona: Option<String>,
    /// What its harness cannot tell charter, said on the chat — none where it tells all.
    unreported: Option<String>,
    /// `true` where it can't tell the person it needs them (#4759): its harness's card says no
    /// to hooks or to reporting a wait, or it has no adapter
    /// ([`purlis_core::harness_card::reports_asks`]). A task that started so keeps the faint hand on its row.
    /// `null` where it can.
    #[specta(optional)]
    cant_report_asks: Option<bool>,
    /// Its harness's card at a glance, which its header draws (HP-19) — none for a shell.
    card: Option<HarnessGlance>,
    /// Whether the operator pinned it (ADR 0039). It rides the plane's own app
    /// record, so a pinned chat comes back pinned at the next launch.
    pinned: bool,
    /// The name the operator gave it, or none — then its tab says the default, `<persona>
    /// <N>` (charter-app#254). Charter's label only: `name` is still what its harness was
    /// started with.
    label: Option<String>,
    /// Where a handoff opened it from, where one did: the note its tab's tooltip and its header
    /// draw, `↳ from steward 3 · ops` (charter-app#258). Never the parent's number.
    from: Option<HandedFromNote>,
    /// Set for a chat a launch has registered and not started yet (`restoring.rs`): its tab is
    /// drawn in its place, as restoring, under the number it will start as, and
    /// `chat-restored` says when it has. `null` for a chat that is open.
    #[specta(optional)]
    restoring: Option<RestoringChat>,
    /// `true` for a one-job program (#4761): a terminal editor opened from a file or a forge
    /// login, drawn as a split beside a pane and gone when it exits. It has no sidebar row and
    /// is never recorded. `null` for every other chat.
    #[specta(optional)]
    one_job: Option<bool>,
    /// **What the Skill studio started it for** (#5185): its header's chip, which opens the
    /// skill's page, and the skill page's line while it runs. `null` for every other chat.
    #[specta(optional)]
    studio: Option<skilldrafts::StudioLink>,
    /// `true` for a chat another chat started and announced that the person has not looked at
    /// yet (#4759): a handoff, or a task that can't report asks. Its sidebar row
    /// says "new" until it has been on screen. `null` for every other chat.
    #[specta(optional)]
    unseen: Option<bool>,
}

/// What the window is told of a chat a launch has still to start, beyond its tab.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct RestoringChat {
    /// The workspace its folder is in, or `null` for one in none: where its tab is filed
    /// until it has started and the sidebar lists it (ADR 0036).
    pub workspace: Option<String>,
}

/// Where a chat another chat started came from, as the window draws it: its note, and its
/// place in the project's tree of chats (#1447).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct HandedFromNote {
    /// The chat it came from, by the name the operator saw it under.
    pub name: String,
    /// The workspace it came from, or `plane root` for a chat that handed off from there
    /// (SI-1b) — `purlis_core::active::Place::word`, drawn as it is.
    pub workspace: String,
    /// That chat's number: what the Chats section nests a task under while it is open, and
    /// names a handoff's row by (#1492). Never drawn; the note says the name.
    pub chat: u32,
    /// Whether a dispatch started it as a task, which owes that chat a report; a handoff, where
    /// the work moved, is not one.
    pub task: bool,
    /// Whether it has a tab. A handoff always has one; a task chat has none until the person
    /// opens it from the Chats section (`open_chat_tab`).
    pub tab: bool,
    /// Whether, as a task, it has sent its one report. purlis ends its program once that
    /// turn is over, and it is a finished row from then (#1485); until then it is listed as
    /// the open chat it is, marked reported.
    pub reported: bool,
    /// Whether, as a task, it ended without a report, and purlis told the chat that asked
    /// that it failed.
    pub unreported: bool,
    /// How it ended, as a task, in its dispatch record's word (`done`, `blocked`, `failed`,
    /// `cancelled`, `stopped`): its own report's, or the one purlis wrote in its place, which
    /// is `stopped` for a task the person stopped (#1484). None for a task that still owes its
    /// report, and where no record says how.
    #[specta(optional)]
    pub outcome: Option<String>,
    /// Whether, as a task, the person asked for it themselves from that chat's tab (#1492,
    /// V100-70): its row and its breadcrumb say `asked by you`. The app's own record of how it
    /// was started, never a word a chat said.
    #[specta(optional)]
    pub by_person: Option<bool>,
    /// Whether the chat it came from is one a launch could not start, which waits in the list
    /// of chats that did not start (#1513): it has not closed, and its row says so. Absent for
    /// a chat whose asker is open, or closed.
    #[specta(optional)]
    pub asker_waiting: Option<bool>,
    /// The number of the request it waits on, as a task that reported while that request was
    /// open (`Owed::Waiting`). Absent for every other chat.
    #[specta(optional, type = Option<u32>)]
    pub request: Option<u64>,
    /// What its dispatch record says of that wait (#10654), where it keeps one. Absent for every
    /// chat that waits on no request.
    #[specta(optional)]
    pub waiting: Option<WaitingNote>,
}

/// What a waiting task's dispatch record says of its wait, as its row and its Update say it
/// (#10654).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct WaitingNote {
    /// The dispatch record's id: what its finished row is keyed by once it ends.
    pub id: String,
    /// The repo its request is in, or `null` where the record says none.
    pub repo: Option<String>,
    /// When it last reported, UTC, or `null` where the record keeps no report of it.
    pub reported: Option<String>,
}

impl HandedFromNote {
    /// The note for a chat started `from` another, which the window draws as a tab or not.
    pub fn of(from: &purlis_core::reopen::HandedFrom, tab: bool) -> Self {
        Self {
            name: from.name.clone(),
            workspace: from.workspace.word().to_owned(),
            chat: from.chat,
            task: from.mode == purlis_core::reopen::Mode::Task,
            tab,
            reported: from.mode == purlis_core::reopen::Mode::Task && from.report.reported(),
            unreported: from.mode == purlis_core::reopen::Mode::Task
                && from.report == purlis_core::reopen::Owed::Failed,
            // What the project's own records say of it, which a list of rows asks for
            // ([`with_task_standing`]): not the chat's record, so not read here.
            outcome: None,
            by_person: (from.mode == purlis_core::reopen::Mode::Task && from.by_person)
                .then_some(true),
            asker_waiting: None,
            request: (from.mode == purlis_core::reopen::Mode::Task)
                .then(|| from.report.request())
                .flatten(),
            // As its outcome is: from its dispatch record, for a list of rows.
            waiting: None,
        }
    }
}

/// Chat `open` as the window draws it, with its id (ADR 0066) from `held`'s record of it: the
/// key the window keeps a chat's folds by across a launch (#1687).
fn drawn_of(held: &planes::Held, open: chats::Open) -> OpenChat {
    let id = held.chats().chat_at(open.session).and_then(|at| at.id);
    let browser_sites = browser_sites_of(held, open.session);
    let pool = held.chats().pool_of(open.session);
    let clones_come_back = held.chats().clones_come_back(open.session).then_some(true);
    let (hibernates, hibernate_greyed) = match crate::hibernation::offered(held, open.session) {
        crate::hibernation::Offer::None => (None, None),
        crate::hibernation::Offer::Hibernate => (Some(true), None),
        crate::hibernation::Offer::Greyed(why) => (None, Some(why.into())),
    };
    OpenChat {
        id,
        browser_sites,
        pool,
        clones_come_back,
        hibernates,
        hibernate_greyed,
        unresumable: held.chats().unresumable(open.session),
        requests_open: held.tasks().requests_open(open.session),
        ..OpenChat::from(open)
    }
}

/// How many sites only chat `session`'s browser reaches ([`OpenChat::browser_sites`]): none
/// for a chat its sandbox holds nothing of, whose browser is given none.
fn browser_sites_of(held: &planes::Held, session: u32) -> Option<u32> {
    held.chats().confines_now(session)?;
    let count = held
        .browser_sites_in_force()
        .of_chat(&held.browsers().chat_sites(), session);
    u32::try_from(count).ok().filter(|count| *count > 0)
}

/// `drawn` with how it stands as a task beyond its own record (#1484): how it ended, by its
/// dispatch's record, and whether it has a question open with the chat that dispatched it, by
/// what the app remembers of the messages between them. A chat that is not a task is as it was.
///
/// For the rows a window lists, so the Chats list and the explorer say the same of a task. The
/// records are asked only for a task whose report is settled: sent, or written in its place
/// (a task the person stopped is told from one that died by its record's word).
fn with_task_standing(
    held: &planes::Held,
    outcomes: &mut dispatches::Outcomes<'_>,
    mut drawn: OpenChat,
) -> OpenChat {
    let session = drawn.session;
    // Its asker waits to start, and has not closed (#1513).
    if let Some(from) = drawn.from.as_mut() {
        from.asker_waiting = held.chats().waits_to_start(from.chat).then_some(true);
    }
    if let Some(from) = drawn.from.as_mut().filter(|from| from.task)
        && (from.reported || from.unreported)
    {
        from.outcome = outcomes.of_task(session).map(str::to_owned);
        if from.request.is_some() {
            from.waiting = outcomes.waiting_of(session);
        }
    }
    drawn
}

/// One workspace as the sidebar draws it: what it is for, how many todos it still means to do,
/// and the chats working in it.
#[derive(serde::Serialize, specta::Type)]
struct SidebarWorkspace {
    name: String,
    /// Where the workspace is, so a chat can be started in it.
    path: String,
    vision: String,
    /// How many open todos it has. A count, never their titles: the sidebar is every
    /// workspace's summary, and its answer must not grow with every workspace's todos (#5501).
    /// The titles are the workspace's panels' (`workspace_panels`), read for the one in front.
    open_todos: u32,
    chats: Vec<OpenChat>,
    /// Its colour as its `workspace.json` holds it — a palette name or `#rrggbb` — or `null`
    /// (charter-app#281). Here because every workspace tab draws its own, whether or not it is
    /// in front, and the sidebar is already the one read of every workspace.
    colour: Option<String>,
    /// Whether it is LIVE: its charter, memory and todos published with the plane
    /// (charter-app#301). Every place a workspace is drawn marks it.
    live: bool,
}

/// The whole left-hand side: every workspace with its chats, and the focused workspace's
/// persona and todos.
#[derive(serde::Serialize, specta::Type)]
struct Sidebar {
    root: String,
    workspaces: Vec<SidebarWorkspace>,
    /// The plane's personas, and the one a new chat here would adopt.
    personas: Vec<String>,
    persona: Option<String>,
    /// Chats whose directory is in no workspace, so the sidebar can still show them.
    unfiled: Vec<OpenChat>,
}

/// The sidebar, answered from the plane's model (FD-10b, [`purlis_core::planemodel`]).
///
/// The model is read once when the plane is held, and from then on each change the watch
/// names re-reads only what it is part of: a todo closed in `beta` re-reads `beta/todos/`,
/// where this used to list every workspace's todos on every ask. A change nobody could name
/// reads the model again whole, so the plane on disk stays the truth.
///
/// The chats are the ones `Chats` already holds — one model of a chat, not a second derived
/// from the sessions. What files one under a workspace is the directory it works in, because
/// nothing on the plane records a chat: `.charter/frame/` belongs to the tmux frame and the
/// app stays out of it.
///
/// On a blocking thread and never the one that draws (SC-2): the model is behind a lock the
/// watch holds while it applies a change, and a change nobody could name reads every
/// workspace's todos again under it, so a plane with dozens of workspaces would hold the window
/// while it did.
#[tauri::command]
#[specta::specta]
async fn plane_sidebar(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
) -> Result<Sidebar, String> {
    // Resolved here, so a plane that is not open refuses here; the blocking half carries the
    // plane's own handle, which outlives the registry's lock.
    let held = planes.held(&plane)?;
    crate::answer("plane_sidebar", "reading the sidebar", move || {
        sidebar_of(&held)
    })
    .await
}

/// **The app's one door for a blocking answer**: runs `read`, the work of the window command
/// `command`, on a blocking thread, so a command that walks the plane's files never holds the
/// thread that draws the window (SC-2). `what` names it in the one failure this adds: the
/// thread ending without an answer. A caller writes it `crate::answer(…)`, in this file too.
///
/// Every other way a command hands work off the window's thread comes through here, and so:
///
/// - **what it costs is counted** (#7892): the scope the asking thread counts in is carried to
///   the blocking thread ([`purlis_core::forklock::counting`]), which holds nothing outside a
///   test build;
/// - **how long it took is told** (FS-M1a, #7893): an `answer{command, class}` span, its class
///   [`off_the_main_thread::answer_class`]'s, opened as it is asked and entered on the blocking
///   thread, where it records how long the work waited for that thread (`queued_ms`) and how
///   long it took (`work_ms`). The slow log reads it
///   ([`purlis_core::slowlog::answers`]); never an argument of the command.
async fn answer<T: Send + 'static>(
    command: &'static str,
    what: &str,
    read: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let span = tracing::info_span!(
        "answer",
        command,
        class = off_the_main_thread::answer_class(command).name(),
        queued_ms = tracing::field::Empty,
        work_ms = tracing::field::Empty,
    );
    handed_off(span, what, read).await
}

/// **The app's one door for blocking work that answers no command** (FS-M1b, #7897): a
/// watch's or a timer's own look, which no window waits on. It is [`answer`] in all but its
/// span, `background{job}`, which the slow log's answers never read, so it is not told as a
/// command's cost. `job` names the work in that span; `what` in the one failure this adds.
async fn off_the_window_background<T: Send + 'static>(
    job: &'static str,
    what: &str,
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let span = tracing::info_span!(
        "background",
        job,
        queued_ms = tracing::field::Empty,
        work_ms = tracing::field::Empty,
    );
    handed_off(span, what, work).await
}

/// What both doors do: `work` on a blocking thread, in `span`, with the counting scope the
/// asking thread counts in, and the time it waited for its thread and took recorded on `span`.
async fn handed_off<T: Send + 'static>(
    span: tracing::Span,
    what: &str,
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    #[cfg(test)]
    let gate = off_the_main_thread::gate::of(what);
    let counting = purlis_core::forklock::counting::carried();
    let asked = std::time::Instant::now();
    tauri::async_runtime::spawn_blocking(move || {
        span.record("queued_ms", mainwatch::millis(asked.elapsed()));
        let _working = span.enter();
        let began = std::time::Instant::now();
        let done = counting.within(|| {
            purlis_core::forklock::counting::note_a_door();
            // A test holds the work here to see what the window can do while it runs (#1949).
            #[cfg(test)]
            if let Some(gate) = gate {
                gate.wait();
            }
            work()
        });
        span.record("work_ms", mainwatch::millis(began.elapsed()));
        done
    })
    .await
    .map_err(|err| format!("{what} did not finish: {err}"))?
}

/// The sidebar of the plane `held`, from its model ([`planes::Held::sidebar_model`]) and the
/// chats it holds.
fn sidebar_of(held: &planes::Held) -> Result<Sidebar, String> {
    let root = held.root();
    let on_disk = purlis_core::workspaces::Plane::open(root);
    let model = held.sidebar_model();

    let mut filed: std::collections::HashMap<String, Vec<OpenChat>> =
        std::collections::HashMap::new();
    let mut unfiled = Vec::new();
    // The dispatch records, read at most once for the whole list (#1484).
    let mut outcomes = dispatches::Outcomes::of(held);
    // A grade's chats are its own, and never drawn (SK-16).
    let open_now: Vec<chats::Open> = held
        .chats()
        .open_now()
        .into_iter()
        .filter(|open| !held.chats().kept_from_the_window(open.session))
        .collect();
    // The limits' files, read at most once for each place and persona that asked (#1491).
    let mut limits = dispatched::RunningLimits::of(held, &open_now);
    // What waits on memory, counted once for the whole list by the chat that asked (#1617).
    let on_memory = held.held_dispatches().on_memory_by_chat();
    for open in open_now {
        let limit = limits.of_chat(&open);
        let running = limits.running(&open);
        let mut chat = with_task_standing(held, &mut outcomes, drawn_of(held, open));
        chat.tasks_limit = limit;
        chat.tasks_running = running;
        // A session at its token limit says so, with its figure (#1512): from what the clock
        // kept, so no file is read for a row.
        chat.at_limit = atlimit::still(held, chat.session)
            .or_else(|| overlimit::tokens_shown(held, chat.session));
        chat.waiting_on_memory = on_memory.get(&chat.session).copied();
        match chat
            .cwd
            .as_deref()
            .and_then(|c| on_disk.workspace_of(std::path::Path::new(c)))
        {
            Some(name) => filed.entry(name).or_default().push(chat),
            None => unfiled.push(chat),
        }
    }

    let workspaces = model
        .rows()?
        .map(|row| SidebarWorkspace {
            path: row.path.display().to_string(),
            vision: row.vision.clone(),
            open_todos: u32::try_from(row.todos.len()).unwrap_or(u32::MAX),
            chats: filed.remove(&row.name).unwrap_or_default(),
            colour: row.colour.clone(),
            live: model.is_live(&row.name),
            name: row.name.clone(),
        })
        .collect();

    Ok(Sidebar {
        root: root.display().to_string(),
        workspaces,
        personas: model.personas()?,
        persona: model.default_persona().map(str::to_owned),
        unfiled,
    })
}

/// The focused workspace's panels: its repos, its todos and the plane's personas.
///
/// Its own command, separate from the repos below, because everything here is a directory
/// listing and a few small files. The panels paint the moment a workspace is focused, and
/// the part that has to run git arrives after — one command would make the todo list wait
/// for a status read on every clone.
///
/// **It names its plane**, like every other command here. It used to resolve one out of the
/// process's working directory — `plane::resolve`, the singleton ADR 0034 removed — so a
/// window showing a project the launch had not opened drew the workspaces of the one it had.
/// A workspace name means nothing without its project; two projects can both have an `alpha`.
///
/// **Served from the plane's model, per section** (FD-10c, [`purlis_core::planemodel`]): a
/// workspace's clones, todos, memories and session records are read the first time it is
/// focused, and from then on each section again only when a change the watch names is part
/// of it. A memory an agent saves re-reads that workspace's `memory/` and nothing else.
///
/// On a blocking thread: a workspace's first ask reads every todo, memory and session record
/// of it.
#[tauri::command]
#[specta::specta]
async fn workspace_panels(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    workspace: String,
) -> Result<panels::Panels, String> {
    let held = planes.held(&plane)?;
    crate::answer(
        "workspace_panels",
        "reading the workspace's panels",
        move || panels::served(&held, &workspace),
    )
    .await
}

/// The plane root's panels (SI-1, SI-8d): its session records, as the Sessions panel draws them.
/// A command of its own because the plane root is not a workspace, and `workspace_panels` asks
/// for one by name. On a blocking thread, as it reads every record.
#[tauri::command]
#[specta::specta]
async fn plane_root_panels(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
) -> Result<panels::PlaneRootPanels, String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    crate::answer(
        "plane_root_panels",
        "reading the project's sessions",
        move || Ok(panels::plane_root(&root)),
    )
    .await
}

/// One session record, for its view tab (SI-8d): its facts and its text, read by its
/// plane-relative path through `sessionrecord::locate`, which refuses every other path. `null`
/// is a record that is not there any more.
#[tauri::command]
#[specta::specta]
async fn session_record(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    path: String,
) -> Result<Option<panels::SessionRecordView>, String> {
    let held = planes.held(&plane)?;
    crate::answer("session_record", "reading the session record", move || {
        // Its chat, where it is open here: the record's tab opens its Chat log (R-226).
        let mut view =
            panels::session_record(held.root(), &path, &|id| held.chats().session_of_id(id))?;
        // A dispatch that has not ended is running only where its chat is open, which the project
        // this app holds knows and the files do not (#1457).
        if let Some(view) = view.as_mut() {
            view.dispatches = dispatches::made_by(&held, &path);
        }
        Ok(view)
    })
    .await
}

/// Resumes a session from its record (SI-8d): a NEW chat in the record's place, on its harness,
/// given its conversation where it can be, and told the record in its briefing
/// (`purlis_core::sessionresume`). The answer is the chat as the window draws it, whose
/// `resumed` or `fresh` says which happened.
///
/// `instead_of` is the window saying the chat it resumed this record into, by its number, ended
/// before its harness reported a session — the harness could not bring the conversation back —
/// so the same record starts fresh this time, and says so. It is **the same chat**, under its
/// id, in a run that begins `fresh` (ADR 0066), and not a second one. It may already be closed.
#[tauri::command]
#[specta::specta]
#[allow(clippy::too_many_arguments)]
async fn resume_session(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    path: String,
    name: String,
    instead_of: Option<u32>,
    columns: u16,
    rows: u16,
) -> Result<OpenChat, String> {
    let held = planes.held(&plane)?;
    crate::answer("resume_session", STARTING_A_CHAT, move || {
        // A session the person resumes is a chat they start: it waits while a prerequisite is
        // open (ADR 0130 §5).
        prerequisites::hold_a_start(&held, &purlis_core::sandbox::Made::Resume)?;
        let was = instead_of.and_then(|session| held.chats().id_it_had(session));
        let resumed = purlis_core::sessionresume::ready_by(
            held.root(),
            &path,
            &name,
            instead_of.is_some(),
            &|start| {
                held.chats()
                    .ready_where_composed(start, None, was.as_deref())
            },
        )?;
        // A new chat, as having resumed the chat the record is of (ADR 0066, #871).
        let chat = resumed.chat(&name);
        let size = Size { columns, rows };
        let session = match instead_of {
            Some(instead_of) => {
                let started =
                    held.chats()
                        .start_ready_instead_of(instead_of, &chat, &resumed.ready, size)?;
                // The same chat under a new number: its tasks and its waiting reports follow it.
                held.followed(instead_of, started);
                started
            }
            // The reports of the tasks the chat this record is of asked for, kept because it had
            // closed, are handed to the chat that resumes it (#1513, V100-64). Not on a start
            // again after a failed resume: that chat was handed them already.
            None => restored::resuming(&held, &path, chat, |chat| {
                held.chats().start_ready(chat, &resumed.ready, size)
            })?,
        };
        let open = held
            .chats()
            .open_now()
            .into_iter()
            .find(|open| open.session == session)
            .ok_or_else(|| format!("chat {session} ended as it started"))?;
        let mut drawn = drawn_of(&held, open);
        // Which happened, in the words the window's note says after "came back as a new chat:".
        if let Some(why) = &resumed.fresh {
            drawn.resumed = None;
            drawn.fresh = Some(why.said());
        }
        // And what was guessed on the way, said beside it.
        drawn.guessed = (!resumed.notes.is_empty()).then(|| resumed.notes.join("; "));
        Ok(drawn)
    })
    .await
}

/// **Reopen** on a finished task's row (#1485): a NEW chat on the conversation the task ended
/// in, as an ordinary chat with a tab ([`finished::reopen`]). It is no longer a task: it owes
/// nobody a report, and the chat that asked is told nothing. The answer is the chat as the
/// window draws it. The task's row goes; its dispatch record stays.
#[tauri::command]
#[specta::specta]
async fn reopen_finished_task(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    id: String,
    columns: u16,
    rows: u16,
) -> Result<OpenChat, String> {
    let held = planes.held(&plane)?;
    crate::answer("reopen_finished_task", STARTING_A_CHAT, move || {
        let session = finished::reopen(&held, &id, Size { columns, rows })?;
        held.chats()
            .open_now()
            .into_iter()
            .find(|open| open.session == session)
            .map(|open| drawn_of(&held, open))
            .ok_or_else(|| format!("chat {session} ended as it started"))
    })
    .await
}

/// **Reopen** on the card of a closed chat drawn from its chat's record (#6485): the chat whose
/// ULID is `chat` started again on its conversation, as the same chat under a new number
/// ([`chatcard::reopen_closed`]). By its ULID, as more than one record may answer to its number
/// (#7123). The answer is the chat as the window draws it.
#[tauri::command]
#[specta::specta]
async fn reopen_closed_chat(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    chat: String,
    columns: u16,
    rows: u16,
) -> Result<OpenChat, String> {
    let held = planes.held(&plane)?;
    crate::answer("reopen_closed_chat", STARTING_A_CHAT, move || {
        reopened_closed(&held, &chat, Size { columns, rows })
    })
    .await
}

/// [`reopen_closed_chat`]'s work, off the window. The person's Reopen is a chat they start: it
/// waits while a prerequisite of the project is open, before the record is read (ADR 0130 §5).
fn reopened_closed(held: &planes::Held, chat: &str, size: Size) -> Result<OpenChat, String> {
    prerequisites::hold_a_start(held, &purlis_core::sandbox::Made::Window)?;
    let reopened = chatcard::reopen_closed(held, chat, size)?;
    waitback::resumed(held, reopened.now, chat);
    drawn(held, reopened.now).map_err(|_| chatcard::ended_as_it_started(reopened))
}

/// **Resume** on the ended band of a chat the person ended (#5019, spec #4750 story 62): the
/// same chat on its conversation, in a new run ([`crate::chats::Chats::resume_ended`]). The
/// answer is the chat as the window draws it, which takes the pane the ended one was left in.
#[tauri::command]
#[specta::specta]
async fn resume_ended_chat(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    session: u32,
    columns: u16,
    rows: u16,
) -> Result<OpenChat, String> {
    let held = planes.held(&plane)?;
    crate::answer("resume_ended_chat", STARTING_A_CHAT, move || {
        resumed_ended(&held, session, Size { columns, rows })
    })
    .await
}

/// [`resume_ended_chat`]'s work, off the window. The person's Resume is a chat they start: it
/// waits while a prerequisite of the project is open, before the chat is read (ADR 0130 §5).
fn resumed_ended(held: &planes::Held, session: u32, size: Size) -> Result<OpenChat, String> {
    prerequisites::hold_a_start(held, &purlis_core::sandbox::Made::Window)?;
    let started = held.chats().resume_ended(session, size)?;
    finished::resumed_by_the_person(held, started);
    if let Some(id) = held.chats().id_of(started) {
        waitback::resumed(held, started, &id);
    }
    held.chats()
        .open_now()
        .into_iter()
        .find(|open| open.session == started)
        .map(|open| drawn_of(held, open))
        .ok_or_else(|| format!("chat {started} ended as it started"))
}

/// What git says about each of the focused workspace's clones, and what the forge cache
/// last recorded for the branch each is on.
///
/// On a blocking thread and never the one that draws: a status read is bounded at five
/// seconds per clone, and a window that waited on it would miss the 100 ms a workspace
/// switch is allowed. **Nothing here crosses a network** — the forge state comes out of
/// `.charter/cache/glstate.json`, which charter-app reads and never writes.
#[tauri::command]
#[specta::specta]
async fn workspace_repos(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    workspace: String,
) -> Result<panels::RepoStates, String> {
    // Resolved on the thread that asked, so the blocking half carries a path and not a
    // registry handle — and so a plane that is not open refuses here rather than inside a
    // thread whose failure would read as "reading the repos did not finish".
    let root = planes.held(&plane)?.root().to_path_buf();
    crate::answer(
        "workspace_repos",
        "reading the workspace's repos",
        move || panels::repo_states(&root, &workspace),
    )
    .await
}

/// What is wrong in every project this process holds, project by project, for each project's
/// Inbox (`InboxAlerts.tsx`, #1695).
///
/// **Every project, never one**: an alert is about a plane rather than the workspace on
/// screen, and each Inbox names the other projects that have one because alerts cross
/// projects — so the command takes no plane, and cannot be wired to the one in front by
/// mistake.
///
/// On a blocking thread, because the plane-root alert asks git for a status per project and a
/// window that waited on eight of them would miss its frame; each project read beside the
/// others, from its kept standing (H6c).
#[tauri::command]
#[specta::specta]
async fn alerts_everywhere(
    planes: tauri::State<'_, Planes>,
) -> Result<Vec<alerts::PlaneAlerts>, String> {
    // Resolved here, so the blocking half carries paths and not a registry handle. A project
    // let go of between the listing and the lookup is simply not in the answer.
    let held: Vec<(PlaneId, PathBuf)> = planes
        .open_now()
        .into_iter()
        .filter_map(|plane| {
            let root = planes.held(&plane).ok()?.root().to_path_buf();
            Some((plane, root))
        })
        .collect();
    // Each project on a thread of its own (H6c): one busy project's git standing no longer holds
    // every project after it. Answered in the order the projects were listed.
    crate::answer("alerts_everywhere", "reading the alerts", move || {
        Ok(std::thread::scope(|scope| {
            let reading: Vec<_> = held
                .iter()
                .map(|(plane, root)| scope.spawn(move || alerts::of(plane.clone(), root)))
                .collect();
            reading
                .into_iter()
                .map(|one| {
                    one.join()
                        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
                })
                .collect()
        }))
    })
    .await
}

/// A harness's capability card at a glance (HP-19, W10, ADR 0072 §3): what the picker says under
/// the harness that is picked, what a chat's header draws, and what a control that is off for a
/// missing capability says. Every word is `purlis_core::harness_card`'s, read off the harness's
/// declaration and the adapter charter ships for it; the whole card is the `harness` view.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
struct HarnessGlance {
    /// The word a profile's `kind` names: the key its card's view tab opens on.
    name: String,
    /// The product's own name, `Codex`: what a chat's header says.
    title: String,
    /// What the card is labelled: `What Codex can do here`.
    label: String,
    /// One line for each thing it lacks, in the card's order: none where it lacks nothing.
    lines: Vec<String>,
    /// What a control that types a prompt into its chat says while it is off: the card's line
    /// and label — or none where a prompt can be typed in.
    cannot_type: Option<String>,
}

impl From<&purlis_core::harness_card::Card> for HarnessGlance {
    fn from(card: &purlis_core::harness_card::Card) -> Self {
        Self {
            name: card.name.clone(),
            title: card.title.clone(),
            label: card.label(),
            lines: card.lines(),
            cannot_type: card.lacks(purlis_core::harness_card::READY_TO_TYPE),
        }
    }
}

/// One row of the profile picker: what it runs, where charter read it, and what pressing
/// Enter on it would do.
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
struct ProfileRow {
    name: String,
    kind: String,
    /// The environment and the command as one line a person reads, already contained: a
    /// profile is a file a chat can write, and a control byte in it must never redraw a row.
    shown: String,
    /// `built-in` or `charter.local.toml`.
    source: String,
    /// The row the picker starts on. It launches nothing by itself.
    is_default: bool,
    /// `new` or `changed` when this profile's command must be shown and approved before it
    /// runs; absent when charter has already recorded running exactly this.
    approval: Option<String>,
    /// Whether charter can type a prompt into a chat on it once its harness has started
    /// (`Harness::ready_to_type`): what a surface that types one, such as the first task
    /// (FR-28), offers it by.
    ready_to_type: bool,
    /// The card of the harness its `kind` names, at a glance (HP-19), or none for a kind this
    /// project has no declaration of.
    harness: Option<HarnessGlance>,
    /// What the sandbox does for a chat on it, where the project turned the sandbox on: the
    /// picker shows it beside "Start without the sandbox" (ADR 0067 §7, ruling V78 a). Null
    /// where the project has not, or the kind is no harness.
    sandbox: Option<sandboxing::SandboxAhead>,
    /// The model a chat on it runs (ADR 0087 as amended by #2036): the harness's default, until
    /// a model can be chosen. Always sent; optional in the window's type so a picker drawn from an
    /// older answer says nothing of it.
    #[specta(optional)]
    model: Option<String>,
    /// What a chat on it is billed to: its sign-in kind in words and its label, or its name
    /// (#2036). Always sent; optional for the same reason.
    #[specta(optional)]
    billed_to: Option<String>,
    /// What it is drawn with (#2922): its glyph or its own SVG, and its kind's monogram. Always
    /// sent; optional for the same reason.
    #[specta(optional)]
    icon: Option<harnessicon::HarnessIconRow>,
}

/// Everything the picker draws, read from the plane when it is opened.
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
struct StartOptions {
    profiles: Vec<ProfileRow>,
    /// The person's own SVG icons the rows name (#2922), each once, by its file name: what a
    /// row's `icon.own` refers to. All of them together are held to one budget, and a row whose
    /// file is past it shows its monogram. Always sent; optional in the window's type so a
    /// picker drawn from an older answer reads it as none.
    #[specta(optional)]
    own_icons: Option<std::collections::BTreeMap<String, harnessicon::SvgIcon>>,
    /// Profiles charter read and will not use, by name and reason, so a row that is missing
    /// is never merely missing.
    refused: Vec<(String, String)>,
    personas: Vec<String>,
    /// The plane's `[persona] default`, which is the persona row the picker starts on.
    persona: Option<String>,
    /// Each persona's own profile, by the persona's name, where its definition names one the
    /// project offers (#1445): the harness row the picker moves to when that persona is
    /// picked. The person can still pick another.
    persona_profiles: std::collections::BTreeMap<String, String>,
    /// Each persona's one-line description (`agent-description`, else `description`), by the
    /// persona's name, where it declares one (#1460): shown under its row. Always sent; optional
    /// in the window's type so a picker drawn from an older answer reads it as none.
    #[specta(optional)]
    persona_descriptions: Option<std::collections::BTreeMap<String, String>>,
    /// Set when git would carry `charter.local.toml`: every declared profile is refused
    /// until it is fixed, and this is the one fix for that state.
    ignore_fix: Option<String>,
    /// The doctor's fix id for that state (`local-ignore`), where one ignore line cures it, so
    /// the picker offers the fix the doctor row does (NO-8). Null for a file git already
    /// tracks: that needs the operator's `git rm --cached`, which charter never runs.
    ignore_fix_id: Option<doctor::DoctorFix>,
    /// Whether this plane declares no profiles of its own. The built-ins still start, and
    /// the picker says so rather than looking empty or broken.
    declares_none: bool,
    /// The number the next chat started in this plane would take (#3376, audit R30): the Name
    /// field's placeholder says `steward 10` by it. One past the highest this plane has dealt,
    /// read as the picker opens, so a chat started elsewhere meanwhile can take it first: it
    /// is what the field suggests, never what the core deals. Always sent; optional in the
    /// window's type so a picker drawn from an older answer says the number in words.
    #[specta(optional)]
    next_number: Option<u32>,
}

/// The facts of one picker row that take a moment to read (#4736): whether its command waits
/// for an approval, what the sandbox does for a chat on it (a compile per harness and its
/// program's check), and what it is billed to. [`start_details`] answers them after
/// [`start_options_first`], by the row's name, and the picker draws the row as pending until
/// then.
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
struct RowDetails {
    /// The profile's name: the row these are of.
    name: String,
    /// As [`ProfileRow::approval`].
    approval: Option<String>,
    /// As [`ProfileRow::sandbox`].
    sandbox: Option<sandboxing::SandboxAhead>,
    /// As [`ProfileRow::billed_to`].
    billed_to: Option<String>,
}

/// What the picker draws: every profile this machine has, every one charter will not use,
/// and the plane's personas.
///
/// Read fresh on every ask: what a fix in the picker reads to draw what is true after it, and
/// what every other caller reads. The dialog's own two answers ([`start_options_first`],
/// [`start_details`]) are kept per project instead, and the plane watch is what drops them
/// (#4737): `charter.local.toml` is a file the operator edits by hand and a chat can write.
///
/// **Off the main thread**: a sandboxed project's picker asks each approved Claude Code
/// profile's program its `--version` (ruling V87g), which can take seconds, and the window
/// must not freeze for it.
#[tauri::command]
#[specta::specta]
async fn start_options(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
) -> Result<StartOptions, String> {
    let held = planes.held(&plane)?;
    let root = held.root().to_path_buf();
    let mut options = crate::answer("start_options", "reading the profiles", move || {
        start_options_in(&root)
    })
    .await?;
    options.next_number = Some(held.chats().next_number());
    Ok(options)
}

/// **The picker's first answer** (#4736): what [`start_options`] answers, without what takes a
/// moment to read: every row's approval, sandbox and billing are none here, and
/// [`start_details`] answers them. The dialog opens on this, at once, and fills its rows in as
/// the details arrive. A start pressed before then goes through every gate it does today: the
/// window waits for the details, and the core's start asks them again.
///
/// **Kept per project** (#4737), with [`start_details`]: an open with nothing changed is
/// served from what the last one read ([`planes::Held::kept_start_first`]), and a change to
/// the profiles, the personas, the sandbox or the installed harnesses drops it first.
#[tauri::command]
#[specta::specta]
async fn start_options_first(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
) -> Result<StartOptions, String> {
    let held = planes.held(&plane)?;
    let kept = std::sync::Arc::clone(&held);
    let by_phase = ByPhase::of("startOptionsFirst", &held);
    let mut options = crate::answer("start_options_first", "reading the profiles", move || {
        by_phase.time(|| {
            kept.kept_start_first(|| {
                start_first_stamped(kept.root(), purlis_core::profiles::for_launch)
            })
        })
    })
    .await?;
    options.next_number = Some(held.chats().next_number());
    Ok(options)
}

/// Milliseconds since 1970 by this machine's clock: 0 for a clock set before then.
fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| {
            u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
        })
}

/// **An answer timed by phase** (h19, #10977), and written to the slow log with its phases where
/// it took a second or more: its time in line for a blocking thread first, then each phase its
/// work passed through ([`purlis_core::opening::phase`]). Made as the command is asked.
pub(crate) struct ByPhase {
    command: &'static str,
    held: std::sync::Arc<planes::Held>,
    asked: std::time::Instant,
}

impl ByPhase {
    /// For the answer to `command`, as the slow log names it, in the project `held`.
    pub(crate) fn of(command: &'static str, held: &std::sync::Arc<planes::Held>) -> Self {
        ByPhase {
            command,
            held: std::sync::Arc::clone(held),
            asked: std::time::Instant::now(),
        }
    }

    /// Runs `work`, the answer's, on the blocking thread it was handed to.
    pub(crate) fn time<T>(self, work: impl FnOnce() -> T) -> T {
        let in_line = u32::try_from(self.asked.elapsed().as_millis()).unwrap_or(u32::MAX);
        let timed = purlis_core::opening::timed(work);
        let mut phases = vec![purlis_core::slowlog::Took {
            name: "in line".to_owned(),
            ms: in_line,
        }];
        phases.extend(timed.phases);
        let hot = self.held.chats().open_count();
        let ms = in_line.saturating_add(timed.ms);
        if let Some(slow) = slow_by_phase(self.command, ms, now_ms(), hot, phases) {
            let _ = purlis_core::slowlog::record(&slow);
        }
        timed.out
    }
}

/// The slow-log line of an answer to `command` that took `ms`, at `at`, with `hot` chats open,
/// and the `phases` it passed through (h19).
fn slow_by_phase(
    command: &str,
    ms: u32,
    at: u64,
    hot: u32,
    phases: Vec<purlis_core::slowlog::Took>,
) -> Option<purlis_core::slowlog::Slow> {
    (ms >= purlis_core::opening::SLOW_MS).then(|| purlis_core::slowlog::Slow::Answer {
        command: command.to_owned(),
        ms,
        at,
        hot,
        phases,
    })
}

/// **The picker's second answer** (#4736): each row's approval, sandbox and billing, by its
/// name, the slow part of [`start_options`]: a sandbox compile per harness and a check of
/// each approved profile's program. Kept as [`start_options_first`] is (#4737), so a second open with
/// nothing changed compiles nothing and runs no program.
#[tauri::command]
#[specta::specta]
async fn start_details(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
) -> Result<Vec<RowDetails>, String> {
    let held = planes.held(&plane)?;
    crate::answer(
        "start_details",
        "reading the profiles' details",
        move || {
            held.kept_start_details(|| {
                Ok(start_details_stamped(
                    held.root(),
                    purlis_core::profiles::for_launch,
                    &purlis_core::sandbox::Machine::this(),
                    &purlis_core::sandbox::backend::installed,
                ))
            })
        },
    )
    .await
}

/// The profiles a launch surface reads, and the check of the local file they were read with:
/// what [`purlis_core::profiles::for_launch`] answers.
type LaunchProfiles = (
    purlis_core::profiles::ProfileSet,
    purlis_core::profiles::IgnoreCheck,
);

/// [`start_options_first`]'s read of the project at `root`, with the stamp it is kept under:
/// `profiles` reads its profiles, as [`purlis_core::profiles::for_launch`] does. The stamp of
/// what is read before the profiles are known is taken first, and what they name is added
/// once they are read and before it is (#4885).
fn start_first_stamped(
    root: &std::path::Path,
    profiles: impl FnOnce(&std::path::Path) -> LaunchProfiles,
) -> Result<(StartOptions, purlis_core::pickerstamp::Stamp), String> {
    use purlis_core::opening::phase;
    purlis_core::profiles::git_asked_once(|| {
        // Stamped before the reads it covers, so a change made while they read breaks it.
        let before = phase("stamp", || {
            purlis_core::pickerstamp::Stamp::before_reading(root)
        });
        let (set, check) = phase("profiles", || profiles(root));
        let stamp = before.and_named_by(&set);
        Ok((start_first_of(root, &set, &check)?, stamp))
    })
}

/// [`start_details`]'s read of the project at `root`, with the stamp it is kept under, as
/// [`start_first_stamped`] reads the first answer, on `machine` with `has` saying what is
/// installed.
fn start_details_stamped(
    root: &std::path::Path,
    profiles: impl FnOnce(&std::path::Path) -> LaunchProfiles,
    machine: &purlis_core::sandbox::Machine,
    has: &dyn Fn(&str) -> bool,
) -> (Vec<RowDetails>, purlis_core::pickerstamp::Stamp) {
    purlis_core::profiles::git_asked_once(|| {
        let before = purlis_core::pickerstamp::Stamp::before_reading(root);
        let (set, _check) = profiles(root);
        let stamp = before.and_named_by(&set);
        (start_details_of(root, &set, machine, has), stamp)
    })
}

/// Every harness the project has, its card at a glance (HP-19): the palette's *What <product>
/// can do here* rows, one per harness, reached with no chat open (#1134).
///
/// Only the declarations are read, never a program, so it is cheap to ask whenever the project
/// comes in front; off the main thread all the same, as every read of the plane is.
#[tauri::command]
#[specta::specta]
async fn harness_cards(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
) -> Result<Vec<HarnessGlance>, String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    crate::answer("harness_cards", "reading the harnesses", move || {
        Ok(purlis_core::harness_card::read(&root)
            .iter()
            .map(HarnessGlance::from)
            .collect())
    })
    .await
}

/// What [`start_options`] answers for the project at `root`.
///
/// git is asked once about the project's local file for the whole picker (#2179): every row's
/// gate and every read of the Local layer here take that one answer.
fn start_options_in(root: &std::path::Path) -> Result<StartOptions, String> {
    purlis_core::profiles::git_asked_once(|| {
        start_options_on(
            root,
            &purlis_core::sandbox::Machine::this(),
            &purlis_core::sandbox::backend::installed,
        )
    })
}

/// [`start_options_in`] on `machine`, with `has` saying what is installed: the first answer
/// with each row's details in it.
fn start_options_on(
    root: &std::path::Path,
    machine: &purlis_core::sandbox::Machine,
    has: &dyn Fn(&str) -> bool,
) -> Result<StartOptions, String> {
    let (set, check) = purlis_core::profiles::for_launch(root);
    let mut options = start_first_of(root, &set, &check)?;
    for (row, details) in options
        .profiles
        .iter_mut()
        .zip(start_details_of(root, &set, machine, has))
    {
        row.approval = details.approval;
        row.sandbox = details.sandbox;
        row.billed_to = details.billed_to;
    }
    Ok(options)
}

/// Each row's details ([`RowDetails`]) of the profiles `set` holds, in its order.
fn start_details_of(
    root: &std::path::Path,
    set: &purlis_core::profiles::ProfileSet,
    machine: &purlis_core::sandbox::Machine,
    has: &dyn Fn(&str) -> bool,
) -> Vec<RowDetails> {
    // The sandbox each row starts under, compiled once per harness for every row (#2179): a
    // New tab no longer pays a compile per profile.
    let sandboxes = sandboxing::ahead_of_each(set.profiles(), root, machine, has);
    // What each row is billed to is read from this machine's records and what the project
    // passes its chats, once for every row (#2036).
    let profiles_here = purlis_core::profilestore::listed_here();
    let passed = purlis_core::chatenv::read(root);
    set.profiles()
        .iter()
        .zip(sandboxes)
        .map(|(p, sandbox)| RowDetails {
            name: p.name.clone(),
            approval: purlis_core::profiletrust::approval_needed(root, p)
                .map(|a| a.as_str().to_owned()),
            sandbox,
            billed_to: purlis_core::profilesignin::billed(p, &profiles_here, &passed),
        })
        .collect()
}

/// The picker's first answer ([`start_options_first`]) of the profiles `set` holds, as `check`
/// found the local file: every row with its details left none.
fn start_first_of(
    root: &std::path::Path,
    set: &purlis_core::profiles::ProfileSet,
    check: &purlis_core::profiles::IgnoreCheck,
) -> Result<StartOptions, String> {
    // Each read timed as a phase (h19): a slow first answer's line in the slow log names it.
    use purlis_core::opening::phase;
    let on_disk = purlis_core::workspaces::Plane::open(root);
    // Every harness the project has, read once for every row (HP-19).
    let cards = phase("harness cards", || purlis_core::harness_card::read(root));
    let personas = phase("personas", || {
        on_disk.personas().map_err(|err| err.to_string())
    })?;
    let offered = phase("offers", || {
        purlis_core::personaprofile::offers_of(
            root,
            set,
            &purlis_core::harness_declaration::read(root),
        )
    });
    // Each persona's own profile and its line, each definition read once (#4736).
    let said = phase("persona profiles", || {
        purlis_core::personaprofile::for_the_picker(root, &personas, &offered)
    });
    // Every row's icon, each person's SVG read once and held to one budget for the answer.
    let mut icons = harnessicon::Icons::default();
    let profiles = phase("rows", || {
        set.profiles()
            .iter()
            .map(|p| ProfileRow {
                name: p.name.clone(),
                kind: p.kind.clone(),
                shown: purlis_core::profiletrust::shown(root, p),
                source: p.source.as_str().to_owned(),
                is_default: set.default.as_deref() == Some(p.name.as_str()),
                approval: None,
                ready_to_type: purlis_core::harness::Harness::of_kind(&p.kind)
                    .and_then(purlis_core::harness::Harness::ready_to_type)
                    .is_some(),
                harness: cards
                    .iter()
                    .find(|card| card.name == p.kind)
                    .map(HarnessGlance::from),
                sandbox: None,
                model: Some(purlis_core::profilesignin::THE_HARNESS_DEFAULT.to_owned()),
                billed_to: None,
                icon: Some(icons.row(&p.name, &p.kind, set.icon_of(&p.name))),
            })
            .collect::<Vec<_>>()
    });
    Ok(StartOptions {
        profiles,
        own_icons: Some(icons.svgs()),
        refused: set
            .refused
            .iter()
            .map(|r| {
                (
                    if r.name.is_empty() {
                        r.source.clone()
                    } else {
                        r.name.clone()
                    },
                    r.reason.clone(),
                )
            })
            .collect(),
        personas,
        persona_profiles: said.profiles,
        persona_descriptions: Some(said.descriptions),
        // Only a persona this plane HAS. `[persona] default` is a committed line that
        // nothing checks, so it can name a deleted persona or `_shared` — and preselecting
        // one the picker does not draw means the operator presses Start and is refused over
        // a persona they never chose.
        persona: purlis_core::start::persona_for_a_new_chat(root),
        ignore_fix: (!check.passes()).then(|| check.fix.clone()),
        ignore_fix_id: check
            .one_line_cures(root)
            .then_some(doctor::DoctorFix::LocalIgnore),
        declares_none: set
            .profiles()
            .iter()
            .all(|p| p.source == purlis_core::profiles::Source::BuiltIn),
        // The plane's sessions know it, not its files: `start_options` adds it.
        next_number: None,
    })
}

/// Records that the operator approved running this profile's command — **the one they were
/// shown**.
///
/// `shown` is the exact line the dialog drew. It is checked against the file again here,
/// and a mismatch refuses: between the picker reading the profile and the operator pressing
/// the button, `charter.local.toml` can change — it is gitignored, so an edit to it leaves
/// no diff for a reviewer to catch, and nothing stops a chat writing plane config. Without
/// this check the approval recorded whatever was on disk at CLICK time, so the operator
/// could approve, and charter could run, a command they never read. A review probe found
/// it, and it defeats the one prompt ADR 0022 exists to put in front of a launch.
///
/// Its own command, and a separate click from the one that starts the chat: this IS the
/// approval, and a command that both asked and ran would be asking nothing.
#[tauri::command]
#[specta::specta]
async fn approve_profile(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    name: String,
    shown: String,
) -> Result<(), String> {
    let held = planes.held(&plane)?;
    crate::answer("approve_profile", "approving the profile", move || {
        let root = held.root();
        // Read through the LAUNCH read, so a profile in a file git would carry cannot be
        // approved into existence — the approval would be recorded and the launch would still
        // refuse, which is a yes that buys nothing.
        let (set, _check) = purlis_core::profiles::for_launch(root);
        let profile = set.get(&name).ok_or_else(|| {
            format!(
                "no profile '{}' to approve",
                purlis_core::shown::short(&name)
            )
        })?;
        purlis_core::profiletrust::approve(root, profile, &shown)
    })
    .await
}

/// Starts a chat on a harness profile, with a persona.
///
/// A command of its own rather than a flag on `open_session`, so neither can be mistaken
/// for the other by a caller passing null: this one goes through every gate a launch has,
/// and that one opens the operator's shell.
///
/// `boxes.show_footer` is the picker's footer checkbox, and it is a property of THIS chat
/// (ADR 0029). It reaches the harness as an environment variable set at the exec, so
/// it is decided here and nowhere later: Claude Code's footer command inherits the
/// environment its harness was started with, and no later click can change it.
///
/// `label` is the picker's optional Name field (charter-app#254): what the chat's tab says
/// instead of its default. It is held to the same rule a rename is, and **a refusal comes back
/// before anything starts**, so a name charter will not draw never costs a chat.
///
/// `boxes.new_branch` is the picker's "on a new branch" box (GL-1). When `cwd` is a repo's clone
/// and it is set, the chat starts on a branch of its own, cut for it and taken back if the start is
/// refused (`worktrees::on_a_branch`); anywhere else it changes nothing. The pane is told the
/// branch first, then whatever the start found to say.
///
/// **Off the main thread** (GL-1 review S3): cutting a branch checks a tree out, which takes
/// seconds on a large repo, and the window froze for it. Two starts in one clone are still
/// cut one at a time, by `chatpiece`'s lock per clone. Starting a session off the main thread
/// is what a relaunch's put-back already does.
// Over clippy's threshold, and it is a command's argument list: every one of these is a
// separate value the window sends. The picker's two boxes are folded into `Boxes`, because
// tauri-specta types at most ten arguments; the rest stay separate, as the window sends them.
// Not a doc comment, because the generated bindings carry those and this is about the Rust.
#[tauri::command]
#[specta::specta]
#[allow(clippy::too_many_arguments)]
async fn start_chat(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    profile: String,
    persona: Option<String>,
    cwd: Option<String>,
    name: String,
    label: Option<String>,
    boxes: Boxes,
    columns: u16,
    rows: u16,
) -> Result<Started, poolprofiles::LimitRefused> {
    let label = match label {
        Some(raw) => purlis_core::reopen::label(&raw)?,
        None => None,
    };
    let held = planes.held(&plane)?;
    let config = planes.config().map(std::path::Path::to_path_buf);
    let cancel = hostedsessions::a_cancellable_start(held.root());
    let start = move || -> Result<Started, poolprofiles::LimitRefused> {
        // The person's new chat, a pool's or a runner's too, waits while a prerequisite of the
        // project is open, until they answer or press Cancel (ADR 0130 §5): before a branch is
        // cut for it or it is readied, so an Accept that releases it is what it is readied under.
        prerequisites::hold_start(&held, &purlis_core::sandbox::Made::Window, &cancel)?;
        let cwd = cwd.map(PathBuf::from);
        start_picked(
            &held,
            config.as_deref(),
            cancel,
            Picker {
                profile,
                persona,
                name,
                label,
                boxes,
                columns,
                rows,
            },
            cwd.as_deref(),
            None,
        )
    };
    // The door answers its own failure as a `String`; a start's refusal rides inside it.
    crate::answer("start_chat", "starting the chat", move || Ok(start())).await?
}

/// **What the picker chose for a chat's start**, as both of its starts take it: [`start_chat`]
/// and [`start_chat_on_item`].
struct Picker {
    profile: String,
    persona: Option<String>,
    name: String,
    label: Option<String>,
    boxes: Boxes,
    columns: u16,
    rows: u16,
}

/// **The picker's start**, off the window's thread, once its caller's hold has let it go
/// ([`start_chat`], [`start_on_item`]): it cuts the chat's branch where `cwd` is a repo's clone
/// and the picker's box asks for one (named `branch` exactly where one is given, else after the
/// chat's label), and starts the chat in it, taking the branch back if the start is refused.
fn start_picked(
    held: &planes::Held,
    config: Option<&std::path::Path>,
    cancel: std::sync::Arc<AtomicBool>,
    Picker {
        profile,
        persona,
        name,
        label,
        boxes,
        columns,
        rows,
    }: Picker,
    cwd: Option<&std::path::Path>,
    branch: Option<String>,
) -> Result<Started, poolprofiles::LimitRefused> {
    let named = boxes
        .start
        .as_deref()
        .and_then(purlis_session_protocol::steps::StartId::parse);
    {
        // The Start the window named, from its first step (#7865).
        let _start_named = named.map(purlis_session_protocol::steps::starting);
        // Timed by phase, and written to the slow log where it took a second or more (H12).
        let hot = held.chats().open_count();
        purlis_core::opening::recording(hot, purlis_core::slowlog::Start::New, move || {
            let named = label.clone();
            let show_footer = boxes.show_footer;
            let runs_on = boxes.runs_on.map(RunsOnPick::choice).transpose()?;
            let without_sandbox = boxes
                .without_sandbox
                .map(|asked| purlis_core::sandbox::OptOut {
                    reason: asked.reason,
                });
            // git is asked once about the local file for the whole start (#2179).
            let (mut started, said) = poolprofiles::offering_limits(|| {
                hostedsessions::cancelled_by(cancel, || {
                    purlis_core::profiles::git_asked_once(|| {
                        worktrees::on_a_branch_as(
                            held.root(),
                            config,
                            cwd,
                            match branch {
                                Some(exactly) => purlis_core::chatpiece::Naming::Exactly(exactly),
                                None => purlis_core::chatpiece::Naming::After(named.clone()),
                            },
                            boxes.new_branch,
                            |cwd, _| {
                                start_chat_in(
                                    held,
                                    profile,
                                    persona,
                                    cwd,
                                    name,
                                    label,
                                    Picked {
                                        show_footer,
                                        without_sandbox,
                                        runs_on,
                                    },
                                    columns,
                                    rows,
                                )
                            },
                        )
                    })
                })
            })?;
            started.notices.splice(0..0, said);
            Ok(started)
        })
    }
}

/// **The item a chat is started on** (W15): its workspace, and its tracker key as the Work model
/// names it (`github:github.com/acme/api#12`).
#[derive(Debug, Clone, serde::Deserialize, specta::Type)]
struct OnItem {
    workspace: String,
    item: String,
}

/// **Start a chat on this** (W15, #739): the Work view's start of a chat on a work item, with the
/// persona and harness the picker chose.
///
/// The chat starts in the workspace's clone of the item's repo, on a branch of its own named
/// after the issue (`12-fix-the-login-page`, W14's `work::start`), and is linked to the item in
/// the work link log, so the Work view lists it on the item's row and the window's Push writes
/// `Closes #12` into its request's block. The window's alone: the person's press on the row,
/// never a link or a chat (`ui::WINDOW_ONLY`). A start a trigger asked for on a public repo is
/// refused before anything is cut, by the forge seam's one check (W9); this press is no trigger.
///
/// A start that is refused takes its branch back, as the picker's does. A link that could not be
/// written leaves the chat started, and says so in its pane.
// Over clippy's threshold, as `start_chat` is: every one is a value the window sends.
#[tauri::command]
#[specta::specta]
#[allow(clippy::too_many_arguments)]
async fn start_chat_on_item(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    on: OnItem,
    profile: String,
    persona: Option<String>,
    name: String,
    label: Option<String>,
    boxes: Boxes,
    columns: u16,
    rows: u16,
) -> Result<Started, poolprofiles::LimitRefused> {
    let label = match label {
        Some(raw) => purlis_core::reopen::label(&raw)?,
        None => None,
    };
    let held = planes.held(&plane)?;
    let config = planes.config().map(std::path::Path::to_path_buf);
    let cancel = hostedsessions::a_cancellable_start(held.root());
    let start = move || -> Result<Started, poolprofiles::LimitRefused> {
        start_on_item(
            &held,
            config.as_deref(),
            cancel,
            on,
            Picker {
                profile,
                persona,
                name,
                label,
                boxes,
                columns,
                rows,
            },
        )
    };
    // The door answers its own failure as a `String`; a start's refusal rides inside it.
    crate::answer(
        "start_chat_on_item",
        "starting a chat on the item",
        move || Ok(start()),
    )
    .await?
}

/// **[`start_chat_on_item`]'s start**, off the window's thread: it waits while a prerequisite
/// of the project is open, as the picker's start does, then plans the item's clone and branch,
/// starts the chat there as the picker's start is ([`start_picked`]) and links it to the item.
fn start_on_item(
    held: &planes::Held,
    config: Option<&std::path::Path>,
    cancel: std::sync::Arc<AtomicBool>,
    on: OnItem,
    picker: Picker,
) -> Result<Started, poolprofiles::LimitRefused> {
    // The person's press, so held as [`start_chat`]'s is (ADR 0130 §5), and before the item is
    // read or its branch cut: what it starts under is what is there once they answer.
    prerequisites::hold_start(held, &purlis_core::sandbox::Made::Window, &cancel)?;
    let cache = purlis_core::work::cache::root(&purlis_core::sandbox::Machine::this())
        .map(purlis_core::work::cache::ItemCache::at);
    let planned = workstart::planned(
        held.root(),
        &on.workspace,
        &on.item,
        cache.as_ref(),
        &purlis_core::forge::Caller::window(),
        &|repo| repo.backend(),
    )?;
    started_on_item(
        &on.item,
        &planned.clone,
        planned.start.branch(),
        picker.boxes.clone(),
        |boxes, clone, branch| {
            start_picked(
                held,
                config,
                cancel,
                Picker { boxes, ..picker },
                Some(clone),
                Some(branch),
            )
        },
        || {
            workstart::registered(
                held.root(),
                &on.workspace,
                &planned.repo,
                planned.start.branch(),
                &planned.title,
                &purlis_core::change::cmd::author(held.root()),
                jiff::Timestamp::now(),
            )
            .map(drop)
        },
        |session| {
            worklinks::link(
                held.root(),
                held.chats(),
                session,
                &on.item,
                jiff::Timestamp::now(),
            )
            .map(drop)
        },
    )
}

/// **A chat started on `item`** (W15), once [`workstart::planned`] has answered its `clone` and
/// `branch`: `start` is handed the picker's `boxes` with New branch always on, and the issue's
/// branch to cut, exactly, in the clone; a start it refuses is the answer, and nothing is
/// registered or linked. Once the chat started, `register` puts its branch in a change
/// ([`workstart::registered`], W16), so the Changes view's Push opens its request with the
/// issue's closing, and `link` links the chat to the item. Either that could not be written
/// leaves it started, with a notice in its pane that says so.
fn started_on_item(
    item: &str,
    clone: &std::path::Path,
    branch: &str,
    boxes: Boxes,
    start: impl FnOnce(Boxes, &std::path::Path, String) -> Result<Started, poolprofiles::LimitRefused>,
    register: impl FnOnce() -> Result<(), String>,
    link: impl FnOnce(u32) -> Result<(), String>,
) -> Result<Started, poolprofiles::LimitRefused> {
    // Always on a branch of its own: the issue's.
    let boxes = Boxes {
        new_branch: true,
        ..boxes
    };
    let mut started = start(boxes, clone, branch.to_owned())?;
    if let Err(why) = register() {
        started.notices.push(format!(
            "This chat started, but its branch {branch} isn't in a change, so Push in Changes \
             won't open its request: {why}"
        ));
    }
    if let Err(why) = link(started.session) {
        started.notices.push(format!(
            "This chat started, but it isn't linked to {item}: {why}"
        ));
    }
    Ok(started)
}

/// **The person pressed Cancel while a chat started in this project** (#4264): it stops waiting
/// for the session host, and a chat that comes up after is closed.
#[tauri::command]
#[specta::specta]
async fn cancel_chat_start(planes: tauri::State<'_, Planes>, plane: PlaneId) -> Result<(), String> {
    hostedsessions::cancel_starts(planes.held(&plane)?.root());
    Ok(())
}

/// The picker's two boxes, as the start reads them.
///
/// A struct because tauri-specta types a command of at most ten arguments, and `start_chat` grew
/// an eleventh with `new_branch`. The two boxes are the pair that belong together: both are the
/// operator's answer in the picker about this one chat, decided before it starts.
#[derive(Debug, Clone, serde::Deserialize, specta::Type)]
struct Boxes {
    /// Draw charter's footer in the pane (ADR 0029).
    show_footer: bool,
    /// Start on a branch of its own when the chat starts in a repo's clone (GL-1).
    new_branch: bool,
    /// "Start without the sandbox", for this chat only, and the reason typed, if any (ADR 0067
    /// §7, ruling V78 a). Null for a sandboxed start. The window's picker is the one place an
    /// opt-out is made: it reaches the core here, on the window's own human scope, and nothing
    /// a chat, a file or the CLI sends can carry one.
    without_sandbox: Option<WithoutSandbox>,
    /// Where the person chose to run this chat, for this start only (#4536): a pool, or this
    /// machine (a null pool), before its workspace's and its project's own. Absent follows them.
    /// It never writes a setting.
    #[specta(optional)]
    runs_on: Option<RunsOnPick>,
    /// The id of this Start, minted by the window as the person pressed Start (session protocol
    /// 1.98, #7865): every step the start makes names it, and the dialog asks for its step by it
    /// (`start_chat_step`). One that has not a Start id's shape is none, and one is minted.
    #[serde(default)]
    #[specta(optional)]
    start: Option<String>,
}

/// The Runs on row's choice for one start (#4536): `pool` names a pool this machine keeps, and
/// null is this machine.
#[derive(Debug, Clone, serde::Deserialize, specta::Type)]
pub(crate) struct RunsOnPick {
    pool: Option<String>,
}

impl RunsOnPick {
    /// The start's choice, or why a name can't be one.
    pub(crate) fn choice(self) -> Result<purlis_core::machine::StartChoice, String> {
        use purlis_core::machine::StartChoice;
        match self.pool {
            None => Ok(StartChoice::ThisMachine),
            Some(pool) => {
                purlis_core::runners::usable_pool_name(&pool)?;
                Ok(StartChoice::Pool(pool))
            }
        }
    }
}

/// A person's opt-out, as the picker sends it.
#[derive(Debug, Clone, serde::Deserialize, specta::Type)]
struct WithoutSandbox {
    /// What the person typed as the reason, or null.
    reason: Option<String>,
}

/// What the picker's boxes decided about one chat, as its start reads them.
struct Picked {
    show_footer: bool,
    without_sandbox: Option<purlis_core::sandbox::OptOut>,
    runs_on: Option<purlis_core::machine::StartChoice>,
}

/// The start itself, in the directory `on_a_branch` settled on.
#[allow(clippy::too_many_arguments)]
fn start_chat_in(
    held: &planes::Held,
    profile: String,
    persona: Option<String>,
    cwd: Option<PathBuf>,
    name: String,
    label: Option<String>,
    Picked {
        show_footer,
        without_sandbox,
        runs_on,
    }: Picked,
    columns: u16,
    rows: u16,
) -> Result<Started, String> {
    let start = purlis_core::start::Start {
        profile: Some(profile.clone()),
        persona: persona.clone(),
        name: name.clone(),
        cwd,
        resume: None,
        show_footer,
        resuming: None,
        without_sandbox,
        held: None,
        grants: Default::default(),
        // The person's new chat, from the window's picker (#2071).
        made: purlis_core::sandbox::Made::Window,
    };
    // Readied as the machine that composes it judges it: a pool's runner, for a chat that runs
    // there.
    let ready = held
        .chats()
        .ready_where_composed(&start, runs_on.as_ref(), None)
        .map_err(|why| crate::asking::start_refused(held, why))?;
    let chat = Chat {
        program: ready.program.clone(),
        // What the RECORD keeps: the profile's own words, without charter's. A resume
        // spells them differently from a start, and both are decided again at the reopen.
        args: Vec::new(),
        cwd: ready.cwd.clone(),
        name,
        resume: ready.session.clone(),
        active: false,
        profile: Some(profile),
        persona,
        show_footer,
        // A chat is pinned by the operator afterwards, never at its start: a tab that
        // arrived already pinned would be an arrangement nobody made.
        pinned: false,
        // A chat the operator has just asked for has no number yet: `Sessions`
        // deals it one that this plane has never used (charter-app#90).
        number: None,
        label: label.clone(),
        from: None,
        renamed_from: None,
        runs_on,
        ..Default::default()
    };
    let session = held
        .chats()
        .start_ready(&chat, &ready, Size { columns, rows })?;
    let mut notices = ready.notices;
    notices.extend(held.chats().start_notes(session));
    Ok(Started {
        session,
        label,
        notices,
        agents_md: ready
            .agents_md
            .into_iter()
            .map(TheirAgentsMd::from)
            .collect(),
    })
}

/// A chat that started: its session, and the name it was given as charter holds it.
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
struct Started {
    session: u32,
    /// The picker's Name field as the core's rule left it — trimmed, and none when it was
    /// blank — so the tab draws what the record holds rather than what was typed.
    label: Option<String>,
    /// What the start found to say, one line each, for the chat's pane (ADR 0085): why its
    /// `AGENTS.md` was not written, and an `AGENTS.md` charter's exclude line hides.
    notices: Vec<String>,
    /// The branches whose `AGENTS.md` a notice names as the operator's and hidden by charter's
    /// line: what the notice's Open file and Move aside… act on (NO-4).
    agents_md: Vec<TheirAgentsMd>,
}

/// A branch whose `AGENTS.md` is the operator's and hidden from `git status` by charter's line:
/// the repo's own folder (no piece) or one of its pieces.
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
struct TheirAgentsMd {
    workspace: String,
    repo: String,
    piece: Option<String>,
}

impl From<purlis_core::start::TheirAgentsMd> for TheirAgentsMd {
    fn from(at: purlis_core::start::TheirAgentsMd) -> Self {
        Self {
            workspace: at.workspace,
            repo: at.repo,
            piece: at.piece,
        }
    }
}

/// Starts a session, and remembers it as a chat so a quit can write it down. No program is
/// the operator's shell.
#[tauri::command]
#[specta::specta]
#[allow(clippy::too_many_arguments)]
async fn open_session(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    program: Option<String>,
    args: Vec<String>,
    cwd: Option<String>,
    name: String,
    columns: u16,
    rows: u16,
) -> Result<u32, String> {
    let program_named = program.is_some();
    let chat = unprofiled(program, args, cwd.map(PathBuf::from), name);
    // The board already knows about it: `Chats` announces a chat BEFORE its program starts,
    // so its very first hook lands somewhere. Registering it here would be too late.
    let chats = planes.held(&plane)?;
    let size = Size { columns, rows };
    crate::answer("open_session", STARTING_A_CHAT, move || {
        // **The operator's own shell — no program named — is the one start the kill switch
        // lets through** (OV-1, ADR 0071). A program named here is anything at all, a harness
        // included, so it is refused while agents are stopped like every other chat.
        opened_session(&chats, &chat, program_named, size)
    })
    .await
}

/// [`open_session`]'s work, off the window. A program the person named is a chat they start,
/// a harness among them: it waits while a prerequisite of the project is open (ADR 0130 §5).
/// Their own shell, no program named, is no chat, and never waits.
fn opened_session(
    held: &planes::Held,
    chat: &Chat,
    program_named: bool,
    size: Size,
) -> Result<u32, String> {
    if program_named {
        prerequisites::hold_a_start(held, &purlis_core::sandbox::Made::Window)?;
        held.chats().start(chat, size)
    } else {
        held.chats().start_operator_shell(chat, size)
    }
}

/// What a command that starts a chat names its work, off the window's thread (#1949): a start
/// reads the project's profile and sandbox, and starts a program.
const STARTING_A_CHAT: &str = "starting the chat";

/// **The operator's own shell in `cwd`, as a one-job program** (#4761, ADR 0062 as amended
/// 2026-11-02): what a forge login is typed into. The window draws it as a split beside the
/// focused pane, and the split goes when the shell exits. Never recorded
/// (`Chats::start_one_job`), and let through the kill switch as any operator's shell is.
#[tauri::command]
#[specta::specta]
async fn open_one_job_shell(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    cwd: Option<String>,
    name: String,
    columns: u16,
    rows: u16,
) -> Result<u32, String> {
    let chat = unprofiled(None, Vec::new(), cwd.map(PathBuf::from), name);
    let held = planes.held(&plane)?;
    let size = Size { columns, rows };
    crate::answer("open_one_job_shell", STARTING_A_CHAT, move || {
        held.chats().start_one_job(&chat, size)
    })
    .await
}

/// A shell tab in one folder of a branch (FM-10): the operator's own shell, as `open_session`
/// with no program starts it, in a folder the core resolved. `""` is the branch's own folder.
/// Refused, in the core's sentence, for a folder outside the branch, a link or git's own.
#[tauri::command]
#[specta::specta]
#[allow(clippy::too_many_arguments)]
async fn open_shell_in_branch(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    workspace: String,
    repo: String,
    piece: Option<String>,
    folder: String,
    name: String,
    columns: u16,
    rows: u16,
) -> Result<u32, String> {
    let held = planes.held(&plane)?;
    crate::answer("open_shell_in_branch", STARTING_A_CHAT, move || {
        let cwd = piecefiles::shell_folder(
            held.root(),
            piecefiles::branch(&workspace, &repo, &piece),
            &folder,
        )?;
        let chat = unprofiled(None, Vec::new(), Some(cwd), name);
        held.chats()
            .start_operator_shell(&chat, Size { columns, rows })
    })
    .await
}

/// A chat on no profile: a program the window named, or the operator's shell when it named
/// none.
fn unprofiled(
    program: Option<String>,
    args: Vec<String>,
    cwd: Option<PathBuf>,
    name: String,
) -> Chat {
    Chat {
        program: program.unwrap_or_else(sessions::shell),
        args,
        cwd,
        name,
        resume: None,
        active: false,
        // A chat opened through this command is not on a profile: it is the shell the app
        // opens, which is what this command is for. `start_chat` is the one that carries a
        // profile, and it is a command of its own so that neither can be mistaken for the
        // other by a caller passing null.
        profile: None,
        persona: None,
        // And it is not on a harness either, so there is no footer to keep or blank: this
        // path builds no charter environment at all (`Chats::start` passes an empty one).
        show_footer: false,
        pinned: false,
        // A chat the operator has just asked for has no number yet: `Sessions`
        // deals it one that this plane has never used (charter-app#90).
        number: None,
        label: None,
        from: None,
        renamed_from: None,
        ..Default::default()
    }
}

/// Ends a session and everything it started. It is no longer a chat a quit would record.
#[tauri::command]
#[specta::specta]
fn close_session(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    session: u32,
) -> Result<(), String> {
    planes.held(&plane)?.close_chat_by_the_person(session)
}

/// Drops a chat's request for the operator until it asks again — the needs-you item's Ignore
/// (charter-app#248). The chat is untouched: it is still waiting, and its next stop asks again.
#[tauri::command]
#[specta::specta]
fn ignore_needs_you(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    session: u32,
) -> Result<(), String> {
    planes.held(&plane)?.ignore_needs_you(session);
    Ok(())
}

/// The person looked at one task of chat `session` that failed, ended without a report or did
/// not start (#1491): `id` names the failure, as its needs-you item carries it. The item for
/// that one task goes. Every other failure, whatever else the chat needs the person for, and
/// the task's row and record all stay.
#[tauri::command]
#[specta::specta]
fn task_failure_seen(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    session: u32,
    id: String,
) -> Result<(), String> {
    planes.held(&plane)?.task_failure_cleared(session, &id);
    Ok(())
}

/// The chats the app already has open — at a launch, the ones put back from the record.
///
/// The window asks this instead of opening its own: the core puts the record back, once the
/// window has sent the operator's answer to the launch's question (`opener::relaunch`,
/// charter-app#250), and a window that reloads asks again rather than starting a second copy.
///
/// **With the ones the launch has still to start** (`restoring.rs`), each in its place and
/// marked `restoring`: the window draws every tab at once and hears `chat-restored` as each
/// starts, when it asks this again.
#[tauri::command]
#[specta::specta]
// On a blocking thread (#4739): a launch asks it at each chat it brings back, and a confined
// chat's browser sites are counted against the policy ([`planes::Held::browser_sites_in_force`]).
async fn opened_chats(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
) -> Result<Vec<OpenChat>, String> {
    let held = planes.held(&plane)?;
    crate::answer("opened_chats", "listing the open chats", move || {
        Ok(opened_chats_of(&held))
    })
    .await
}

/// [`opened_chats`] of the plane `held`.
fn opened_chats_of(held: &planes::Held) -> Vec<OpenChat> {
    held.chats()
        .drawn_now()
        .into_iter()
        .map(|(open, restoring)| {
            if restoring {
                OpenChat {
                    restoring: Some(RestoringChat {
                        workspace: open.workspace.clone(),
                    }),
                    // How it comes back is its start's to say, and so is what it runs on.
                    resumed: None,
                    fresh: None,
                    cant_report_asks: None,
                    ..OpenChat::from(open)
                }
            } else {
                drawn_of(held, open)
            }
        })
        .collect()
}

/// The chats this launch could not start, by id, name and reason. They are still recorded, and
/// will be tried again at the next launch — or now, by Retry now — until the operator forgets
/// one.
#[tauri::command]
#[specta::specta]
fn chats_that_would_not_start(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
) -> Result<Vec<chats::NotStarted>, String> {
    let held = planes.held(&plane)?;
    // A task a launch could not start again is drawn under the chat that asked, with the
    // reason (#1497, `finished_tasks`), and so not in this list, which the window draws as a
    // line across itself: that line is kept for a chat nobody asked for.
    Ok(unstarted::across_the_window(&held))
}

/// **End task** (#1497): the person ends a task a launch could not start again, by its chat's
/// id. Its dispatch ends failed with the reason, the chat that asked is told once as it is
/// told a task's report, and it is no longer tried at a launch. Its row stays, as a finished
/// one, with Reopen where its conversation is known.
#[tauri::command]
#[specta::specta]
async fn end_task_that_did_not_start(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    id: String,
) -> Result<(), String> {
    let held = planes.held(&plane)?;
    crate::answer(
        "end_task_that_did_not_start",
        "ending the task",
        move || unstarted::end(&held, &id),
    )
    .await
}

/// The chat `session` as the window draws it, once it has started: the answer of the commands
/// below that start one.
fn drawn(held: &planes::Held, session: u32) -> Result<OpenChat, String> {
    held.chats()
        .open_now()
        .into_iter()
        .find(|open| open.session == session)
        .map(|open| drawn_of(held, open))
        .ok_or_else(|| format!("chat {session} ended as it started"))
}

/// Retry now (NO-3): starts the chat with id `id` that this launch could not start, the way
/// the launch tried to. It is the chat as the window draws it, or why it still did not start —
/// and then it is still recorded, with that reason.
///
/// On a blocking thread, as `start_chat` is: a chat on a profile resolves its launch and checks
/// its program before it runs, and the window must not wait on that.
#[tauri::command]
#[specta::specta]
async fn retry_chat_that_did_not_start(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    id: String,
    columns: u16,
    rows: u16,
) -> Result<OpenChat, String> {
    let held = planes.held(&plane)?;
    let chat = crate::answer(
        "retry_chat_that_did_not_start",
        "starting the chat",
        move || retried(&held, &id, Size { columns, rows }),
    )
    .await?;
    // Its project is short of one fewer: the row's "2 of 3 chats back" moves (#5324).
    planes.tell_chats_back(&plane);
    Ok(chat)
}

/// [`retry_chat_that_did_not_start`]'s work, off the window. The person's Retry now is a chat
/// they start: it waits while a prerequisite of the project is open, before the chat is read
/// (ADR 0130 §5). The app's own retry, of a chat restored at a project's open, never waits.
fn retried(held: &planes::Held, id: &str, size: Size) -> Result<OpenChat, String> {
    prerequisites::hold_a_start(held, &purlis_core::sandbox::Made::Window)?;
    // Reports kept for it while it was not open are handed to it once it starts, and a task
    // is told to carry on (#1513).
    let session = restored::retrying(held, id, || held.chats().retry(id, size));
    // A task drawn under the chat that asked reads from the same list (#1497): its row goes
    // where it started, and says the new reason where it did not.
    held.rows_changed();
    drawn(held, session?)
}

/// Forget this chat (NO-3): drops the chat with id `id` that this launch could not start from
/// the record. Kept otherwise, on purpose, so a moved directory never deletes a chat.
#[tauri::command]
#[specta::specta]
fn forget_chat_that_did_not_start(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    id: String,
) -> Result<(), String> {
    let held = planes.held(&plane)?;
    // A task still owing its report has ended by itself once it is let go, and the chat that
    // asked is told (#1513).
    restored::forgetting(&held, &id, || held.chats().forget(&id))?;
    // Its project is short of one fewer: the row's "2 of 3 chats back" moves (#5324).
    planes.tell_chats_back(&plane);
    Ok(())
}

/// Start fresh (NO-3): chat `session` started again on the plane's instructions as they are
/// now — the same chat, in a new run with no conversation resumed (ADR 0066). The answer is the
/// new one as the window draws it. The old one is ended here once the new one has started; a
/// refused start ends nothing. On a blocking thread, as `start_chat` is.
#[tauri::command]
#[specta::specta]
async fn start_chat_fresh(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    session: u32,
    columns: u16,
    rows: u16,
) -> Result<OpenChat, String> {
    let held = planes.held(&plane)?;
    crate::answer("start_chat_fresh", "starting the chat", move || {
        started_fresh(&held, session, Size { columns, rows })
    })
    .await
}

/// [`start_chat_fresh`]'s work, off the window. The person's Start fresh is a chat they start:
/// it waits while a prerequisite of the project is open, before the chat is read (ADR 0130 §5).
fn started_fresh(held: &planes::Held, session: u32, size: Size) -> Result<OpenChat, String> {
    prerequisites::hold_a_start(held, &purlis_core::sandbox::Made::Window)?;
    let started = held.start_chat_fresh(session, size)?;
    drawn(held, started)
}

/// **Restart chat** (#1428): the person asks for chat `session` to be restarted on its
/// conversation, from its tab's menu, from the Notice after a sandbox setting changed, or
/// from Restart now on a Notice (#1362). It is owed the restart from here on, and the window
/// drives it with `restart_chat` once the chat's turn has ended.
///
/// **The person's action only.** This is a command of the window; no hook line, and nothing
/// else a chat can send, reaches it.
#[tauri::command]
#[specta::specta]
fn ask_chat_restart(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    session: u32,
) -> Result<(), String> {
    planes.held(&plane)?.chats().ask_restart(session)
}

/// **What restarting chat `session` would end now** (#1986, ruling Q63), for the Ask that
/// restarts it to say beforehand: each program its commands started that listens on a TCP port,
/// and how many others they started are running ([`purlis_core::restartends`]). `None` where
/// purlis cannot tell: the chat runs no program here, or the process table or its listening
/// sockets could not be read. Read from the operating system, never from what the chat printed.
///
/// Off the window's thread: it runs `ps` and `lsof`.
#[tauri::command]
#[specta::specta]
async fn what_a_restart_ends(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    session: u32,
) -> Result<Option<RestartEnds>, String> {
    let held = planes.held(&plane)?;
    crate::answer(
        "what_a_restart_ends",
        READING_WHAT_A_RESTART_ENDS,
        move || {
            Ok(held
                .chats()
                .sessions()
                .process_id(session)
                .and_then(purlis_core::restartends::of)
                .map(RestartEnds::from))
        },
    )
    .await
}

/// What [`what_a_restart_ends`] is doing, where it did not finish.
const READING_WHAT_A_RESTART_ENDS: &str = "reading what a restart of the chat would end";

/// [`purlis_core::restartends::Ends`], as the window reads it.
#[derive(serde::Serialize, specta::Type)]
struct RestartEnds {
    /// Each program below the chat listening on a TCP port, by port.
    listening: Vec<ListeningProgram>,
    /// How many other programs its commands started are running.
    others: u32,
}

/// One program listening on one port.
#[derive(serde::Serialize, specta::Type)]
struct ListeningProgram {
    /// Its program's name, without its folder.
    program: String,
    port: u16,
}

impl From<purlis_core::restartends::Ends> for RestartEnds {
    fn from(ends: purlis_core::restartends::Ends) -> Self {
        Self {
            listening: ends
                .listening
                .into_iter()
                .map(|one| ListeningProgram {
                    program: one.program,
                    port: one.port,
                })
                .collect(),
            others: ends.others,
        }
    }
}

/// What a restart answered (#1342, #1428): the chat in its new run with what its start found
/// to say, or, while it waits on a permission prompt, why it is not restarted yet.
#[derive(serde::Serialize, specta::Type)]
struct ChatRestart {
    chat: Option<OpenChat>,
    /// What the new run's start says on its tab: that a chat which ran without the sandbox
    /// runs in it again.
    notices: Vec<String>,
    not_yet: Option<String>,
    /// **Asked again at the chat's next pause** (#7950): the restart, at a pause, waited on the
    /// person's answer to what the project needs, while the chat ran on and could start a turn,
    /// so it was not made. Still owed, and the window asks for it again once the chat is at a
    /// pause, which may be now.
    ask_again: bool,
}

/// **Restarts chat `session`**: the same chat on its conversation, started again with the
/// project's sandbox as it is compiled now and what the chat was granted, and told, as its
/// first message, what was allowed where something was (#1342). The one restart: a sandbox
/// grant, the persona grants a person allowed (#1362) and Restart chat (#1428) all come here.
/// The window asks once the chat's turn has ended; a chat owed no restart is refused, and one
/// waiting on a permission prompt, being stopped, or (at a pause) waiting on work of its own is
/// not restarted yet, with why. The answer is the new one as the window draws it, in the old
/// one's place.
///
/// **`now` is the person's Restart now** (#5753): it goes ahead while the chat waits on work
/// of its own, which a restart at a pause waits for, and the chat brought back is told what
/// the restart ended.
#[tauri::command]
#[specta::specta]
async fn restart_chat(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    session: u32,
    columns: u16,
    rows: u16,
    now: bool,
) -> Result<ChatRestart, String> {
    let held = planes.held(&plane)?;
    let when = if now {
        planes::When::Now
    } else {
        planes::When::AtAPause
    };
    crate::answer("restart_chat", "restarting the chat", move || {
        restarted(&held, session, Size { columns, rows }, when)
    })
    .await
}

/// [`restart_chat`]'s work, off the window. The person's Restart is a chat they start: it waits
/// while a prerequisite of the project is open, before the chat is read or its pause looked at
/// (ADR 0130 §5). A restart at a pause that waited is not made (#7950): the chat ran on and
/// could start a turn meanwhile, and nothing here can tell, so it stays owed and the window asks
/// again at a pause. Restart now goes ahead.
fn restarted(
    held: &planes::Held,
    session: u32,
    size: Size,
    when: planes::When,
) -> Result<ChatRestart, String> {
    let passed = prerequisites::hold_a_start(held, &purlis_core::sandbox::Made::Window)?;
    if when == planes::When::AtAPause && passed == prerequisites::Passed::AfterTheirAnswer {
        return Ok(ChatRestart {
            chat: None,
            notices: Vec::new(),
            not_yet: Some(planes::WAITS_FOR_ITS_NEXT_PAUSE.to_owned()),
            ask_again: true,
        });
    }
    match held.restart_chat(session, size, when)? {
        planes::Restarted::Started(started) => Ok(ChatRestart {
            chat: Some(drawn(held, started)?),
            notices: held.chats().start_notes(started),
            not_yet: None,
            ask_again: false,
        }),
        planes::Restarted::NotYet(why) => Ok(ChatRestart {
            chat: None,
            notices: Vec::new(),
            not_yet: Some(why.to_owned()),
            ask_again: false,
        }),
    }
}

/// **Moves chat `session` to the runner of pool `to`, or here where `to` is `null`** (#2048):
/// checked now, and prepared in the background while the chat keeps working; the window then
/// asks [`move_chat_now`] at its next pause. Refused, in a sentence, for a chat that does not
/// move.
#[tauri::command]
#[specta::specta]
async fn move_chat(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    session: u32,
    to: Option<String>,
) -> Result<(), String> {
    let held = planes.held(&plane)?;
    crate::answer("move_chat", "moving the chat", move || {
        held.move_chat(session, to)
    })
    .await
}

/// **Switches chat `session`'s prepared move now** (#2048), which the window asks at the chat's
/// pause between turns: the chat in its new place as the window draws it, or why it does not
/// move yet. A move whose switch fails is refused with why, and the chat stays where it ran.
#[tauri::command]
#[specta::specta]
async fn move_chat_now(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    session: u32,
    columns: u16,
    rows: u16,
) -> Result<chatmoves::MoveNow, String> {
    let held = planes.held(&plane)?;
    crate::answer("move_chat_now", "moving the chat", move || {
        match held.move_chat_now(session, Size { columns, rows })? {
            Some(moved) => Ok(chatmoves::MoveNow {
                moved: moved
                    .into_iter()
                    .map(|(was, started)| {
                        Ok(chatmoves::MovedChat {
                            was,
                            chat: drawn(&held, started)?,
                            notices: held.chats().start_notes(started),
                        })
                    })
                    .collect::<Result<_, String>>()?,
                not_yet: None,
            }),
            None => Ok(chatmoves::MoveNow {
                moved: Vec::new(),
                not_yet: Some(chatmoves::NOT_AT_A_PAUSE.to_owned()),
            }),
        }
    })
    .await
}

/// **This project's chat moves** (#2048), as the window draws them when it is drawn anew.
#[tauri::command]
#[specta::specta]
fn chat_moves(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
) -> Result<Vec<chatmoves::ChatMove>, String> {
    Ok(planes.held(&plane)?.moves().shown())
}

/// **Puts chat `session`'s move away** (#2048): one still prepared is forgotten for every chat
/// of it, and a failed one's reason is dismissed. One being made now is refused (#3814).
#[tauri::command]
#[specta::specta]
fn put_away_chat_move(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    session: u32,
) -> Result<(), String> {
    planes.held(&plane)?.moves().put_away(session)
}

/// **Chat `session`'s move waited on its profile's sign-in on the runner, which the window's
/// strip says is done** (#3477): the move is prepared again, which asks the runner itself, so it
/// goes ahead once the profile is signed in there, or waits again. Refused for a move that waits
/// on no sign-in.
#[tauri::command]
#[specta::specta]
fn chat_move_signed_in(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    session: u32,
) -> Result<(), String> {
    planes.held(&plane)?.moves().signed_in(session)
}

/// **The chats this project has open that run under a sandbox other than the one the
/// project's settings decide for them now** (#1428), or none. The window asks when the
/// project's settings change, when its chats do, and after each of its own sandbox commands
/// returns. It is decided by compiling, never by a file's having been written, and by what
/// settings decide alone: the hosts, what the presets widen, and the folders every chat may
/// write. A chat already owed a restart, or restarting, is not among them. On a blocking
/// thread: compiling reads the project's files.
#[tauri::command]
#[specta::specta]
async fn chats_on_older_sandbox(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
) -> Result<Option<chats::OlderSandbox>, String> {
    let held = planes.held(&plane)?;
    crate::answer(
        "chats_on_older_sandbox",
        "reading the chats' sandbox",
        move || Ok(held.chats().on_older_sandbox()),
    )
    .await
}

/// **Why each open chat of the project runs at its level** (#5207): what its sandbox mark and a
/// block's Notice say, and whether a restart could switch its sandbox (#7612). A read. On a
/// blocking thread: it reads the project's files.
#[tauri::command]
#[specta::specta]
async fn chats_level_why(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
) -> Result<Vec<chats::LevelWhy>, String> {
    let held = planes.held(&plane)?;
    crate::answer("chats_level_why", "reading the chats' levels", move || {
        Ok(held.chats().level_whys())
    })
    .await
}

/// **What each chat the person runs without the sandbox passes on to its own persona's tasks**
/// (#7612 part 2): which way its question went, the tasks waiting on it, and a policy that keeps
/// every task sandboxed. A read of this app's memory, and of the project's policy, on a blocking
/// thread.
#[tauri::command]
#[specta::specta]
async fn chats_pass_on(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
) -> Result<Vec<passon::PassOnShown>, String> {
    let held = planes.held(&plane)?;
    crate::answer(
        "chats_pass_on",
        "reading what the chats pass on",
        move || Ok(passon::shown(&held)),
    )
    .await
}

/// **The person's answer to root chat `root`'s question** (#7612 part 2): `run` to run its tasks
/// of its persona without the sandbox too, else keep them sandboxed, having read the tasks `seen`
/// waiting on it, by their numbers in it (#9842). Their press in the window alone, audited once it
/// is accepted; the tasks waiting then start, and the asking chats are told.
#[tauri::command]
#[specta::specta]
async fn answer_pass_on(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    root: u32,
    run: bool,
    seen: Vec<u32>,
) -> Result<String, String> {
    let held = planes.held(&plane)?;
    crate::answer("answer_pass_on", "answering about the sandbox", move || {
        passon::answer(&held, root, run, &seen)
    })
    .await
}

/// **The person's Cancel of task `id`, waiting on root chat `root`'s question** (#9842): it
/// never starts, and the chat that asked for it is told on its next turn. Their press in the
/// window alone.
#[tauri::command]
#[specta::specta]
async fn cancel_pass_on_task(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    root: u32,
    id: u32,
) -> Result<String, String> {
    let held = planes.held(&plane)?;
    crate::answer("cancel_pass_on_task", "cancelling the task", move || {
        passon::cancel(&held, root, id)
    })
    .await
}

/// **Starts chat `session` again without the sandbox** (#1342, #7612): the person's answer to
/// the one question every place a chat is shown asks, for this one chat's next run, on its
/// conversation. Audited as any opt-out is (`trust.sandbox.off`), with the `reason` they typed, and
/// never inherited: a later start of the chat is sandboxed again.
#[tauri::command]
#[specta::specta]
async fn restart_chat_without_sandbox(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    session: u32,
    reason: Option<String>,
    columns: u16,
    rows: u16,
) -> Result<OpenChat, String> {
    let held = planes.held(&plane)?;
    crate::answer(
        "restart_chat_without_sandbox",
        "starting the chat again",
        move || restarted_without_sandbox(&held, session, reason, Size { columns, rows }),
    )
    .await
}

/// [`restart_chat_without_sandbox`]'s work, off the window. The person's restart without the
/// sandbox is a chat they start: it waits while a prerequisite of the project is open, before
/// the chat is read (ADR 0130 §5).
fn restarted_without_sandbox(
    held: &planes::Held,
    session: u32,
    reason: Option<String>,
    size: Size,
) -> Result<OpenChat, String> {
    prerequisites::hold_a_start(held, &purlis_core::sandbox::Made::Window)?;
    let started = held.restart_chat_without_sandbox(session, reason, size)?;
    drawn(held, started)
}

/// Every chat this plane has open that is running on instructions the plane has changed since
/// it started (charter#369): its tab is marked, and the mark names the files. The window asks
/// again whenever the plane changes on disk.
#[tauri::command]
#[specta::specta]
// On a blocking thread (#4738): it reads the plane's instructions, and each chat's skill
// folders where its stamp is not kept.
async fn chats_plane_updated(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
) -> Result<Vec<planes::PlaneUpdated>, String> {
    let held = planes.held(&plane)?;
    crate::answer(
        "chats_plane_updated",
        "reading which chats run on older instructions",
        move || Ok(held.plane_updated()),
    )
    .await
}

/// What the operator has pinned in one project (ADR 0039, stored per ADR 0040).
///
/// The project's own pin and its pinned workspaces come from the machine store; a pinned
/// CHAT is not here, because a chat pin rides that chat's own record and reaches the window
/// on `OpenChat::pinned` with the chat it is about.
#[derive(serde::Serialize, specta::Type)]
struct Pins {
    /// Whether this project itself is pinned.
    project: bool,
    /// Its pinned workspaces that still exist, in the order they were pinned in.
    ///
    /// The order the workspace strip draws them in (ADR 0054, charter#402): the operator's
    /// arrangement, where it used to be the plane's order filtered.
    workspaces: Vec<String>,
    /// Pins that no longer name a workspace on the plane — renamed, or removed.
    ///
    /// **Named rather than dropped silently**, and never drawn as a workspace: a window that
    /// drew one would be offering a workspace the plane does not have. This is ADR 0034's
    /// own hazard for a trust entry keyed on a path, one scope down.
    ///
    /// **A dormant pin** (V91c as amended, NO-1): kept in the store, in its place, and drawn
    /// again when its workspace comes back. The window says so with a Notice that offers
    /// Forget, so this names a pin only when the workspace is gone for certain (`pins_in`).
    missing: Vec<String>,
    /// Every pin, gone ones included, in the order the store keeps them.
    ///
    /// What an Undo of a Forget needs to put a pin back in its own place: `workspaces` and
    /// `missing` are each in order, but not in order with each other.
    order: Vec<String>,
    /// **Whether `missing` is the whole answer**: every pin the listing lacks was found gone.
    ///
    /// False when charter could not be sure of any of them — no root or `workspaces/`, a
    /// listing it could not read whole, a rename between its steps, a link whose target is
    /// away. `missing` then names only what is gone for certain, and may leave some out, so
    /// the window must not take a pin it lacks as one that came back: a dismissed Notice is
    /// let go only on a certain answer (NO-2, D-NO2-10).
    certain: bool,
}

/// What this operator has pinned in this project.
#[tauri::command]
#[specta::specta]
async fn plane_pins(planes: tauri::State<'_, Planes>, plane: PlaneId) -> Result<Pins, String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    let remembered = planes.remembered_later();
    // Off the window's thread (#1949): this machine's store and the project's workspaces are
    // read from the disk.
    crate::answer("plane_pins", "reading your pins", move || {
        Ok(pins_in(&remembered().store, &root))
    })
    .await
}

/// [`plane_pins`]'s answer for the plane at `root`, given the machine store.
///
/// **A pin is named gone only when the disk says so for certain** (NO-1), because the window
/// tells the operator about each one and offers to forget it (V91c as amended). Nothing is named gone when the root or its
/// `workspaces/` is not there (an unmounted volume, a checkout in progress), when the listing
/// could not be read whole, or while a workspace rename is between its steps (its journal).
/// And a name is gone only when NOTHING is at `workspaces/<name>`: a symlink whose target is
/// missing is unreadable, not gone, since an unmounted target comes back (D-NO1-9).
fn pins_in(store: &purlis_core::machine::Store, root: &std::path::Path) -> Pins {
    // The plane's own list, read off the disk the same way the sidebar is: what workspaces
    // exist is the plane's answer and never the store's, so a pin is only ever matched
    // against it.
    let under = root.join("workspaces");
    let read = purlis_core::workspaces::Plane::open(root).read_workspaces();
    let whole = under.is_dir() && matches!(&read, Ok((_, unread)) if unread.is_empty());
    let renaming = purlis_core::wscmd::rename::in_flight(root);
    let there = read.map(|(names, _)| names).unwrap_or_default();
    let names: Vec<&str> = there.iter().map(String::as_str).collect();
    let (kept, missing) = store.pinned_workspaces(root, &names);
    let gone = |name: &String| {
        renaming
            .as_ref()
            .is_none_or(|(from, to)| name != from && name != to)
            && std::fs::symlink_metadata(under.join(name))
                .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
    };
    let lacked = missing.len();
    let missing: Vec<String> = if whole {
        missing.into_iter().filter(gone).collect()
    } else {
        Vec::new()
    };
    Pins {
        project: store.recent(root).is_some_and(|entry| entry.pinned),
        workspaces: kept.into_iter().map(str::to_owned).collect(),
        // Certain only when every pin the listing lacks was found gone: one passed over (a
        // rename's, an unreadable link's) is a pin charter cannot say anything about.
        certain: whole && renaming.is_none() && missing.len() == lacked,
        missing,
        order: store
            .recent(root)
            .map(|entry| entry.pinned_workspaces.clone())
            .unwrap_or_default(),
    }
}

/// Pins or unpins the project itself.
#[tauri::command]
#[specta::specta]
async fn pin_project(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    pinned: bool,
) -> Result<(), String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    let store = planes.machine_store();
    crate::answer("pin_project", WRITING_PINS, move || {
        store.pin(&root, None, pinned)
    })
    .await
}

/// What the commands that write this machine's store name their work, off the window's thread
/// (#1949): the store is one file under a lock another purlis may be holding.
const WRITING_PINS: &str = "writing your pins down";

/// Pins or unpins one workspace inside a project.
#[tauri::command]
#[specta::specta]
async fn pin_workspace(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    workspace: String,
    pinned: bool,
) -> Result<(), String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    let store = planes.machine_store();
    crate::answer("pin_workspace", WRITING_PINS, move || {
        store.pin(&root, Some(&workspace), pinned)
    })
    .await
}

/// Puts a project's pinned workspaces in the order the operator dragged them into on the
/// workspace strip (SI-6). Only the order moves: a name that is not pinned is passed over, and
/// pinning stays [`pin_workspace`]'s.
#[tauri::command]
#[specta::specta]
async fn arrange_workspace_pins(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    workspaces: Vec<String>,
) -> Result<(), String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    let store = planes.machine_store();
    crate::answer("arrange_workspace_pins", WRITING_PINS, move || {
        store.arrange_workspaces(&root, &workspaces)
    })
    .await
}

/// The person gave a task chat a tab of its own (#1447, #1489): the record keeps it, so a
/// reloaded window and the next launch draw the tab again. Sending it back is
/// `close_chat_tab`. Nothing ends by either.
#[tauri::command]
#[specta::specta]
fn open_chat_tab(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    session: u32,
) -> Result<(), String> {
    planes.held(&plane)?.chats().open_tab(session)
}

/// The person closed a chat's tab, or sent a task's back to the Chats list: the tab goes, and
/// the chat keeps working. It ends nothing, tells no chat anything, and is never refused for an
/// open chat (#4756). The record keeps a task's, so a reloaded window and the next launch draw
/// no tab for it.
#[tauri::command]
#[specta::specta]
fn close_chat_tab(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    session: u32,
) -> Result<(), String> {
    let held = planes.held(&plane)?;
    held.chats().close_tab(session)?;
    // Its row says it has no tab from here on.
    held.rows_changed();
    Ok(())
}

/// The order the chat strip draws this project's chats in, by session, so the record lists
/// them in it and the next launch — or a reloaded window — puts them back in it (SI-6).
///
/// **In the plane's own `.charter/app/reopen.json`**, and never in the machine store: a chat
/// is numbered per plane, and ADR 0034 keeps
/// its number out of a file every plane shares. That file is out of git, so the order is this
/// machine's as a pin is.
#[tauri::command]
#[specta::specta]
fn chat_order(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    sessions: Vec<u32>,
) -> Result<(), String> {
    planes.held(&plane)?.chats().hold_order(sessions);
    Ok(())
}

/// Gives one chat a name, or takes the one it was given off with a blank — and answers the name
/// it now has, so the tab draws what charter holds rather than what was typed (charter-app#254).
///
/// **Charter's label, never the harness's**: the program keeps the `--name` it was started
/// with, so renaming a chat never disturbs one that is running. The name goes in the plane's
/// own `.charter/app/reopen.json`, so it comes back at a relaunch.
#[tauri::command]
#[specta::specta]
fn rename_chat(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    session: u32,
    label: String,
) -> Result<Option<String>, String> {
    planes.held(&plane)?.chats().rename(session, &label)
}

/// Asks the app to quit, the way the menu's Quit and the tray's do.
///
/// It is the same function they call, so what this goes through is the real path: the ask
/// is counted, the window is shown, and the window is sent `quit-asked`. The command
/// palette's own quit action is this too.
#[tauri::command]
#[specta::specta]
fn ask_to_quit(app: tauri::AppHandle) {
    lifecycle::ask_to_quit(&app);
}

/// The window's answer to being asked to quit: go.
#[tauri::command]
#[specta::specta]
fn quit(app: tauri::AppHandle) {
    app.exit(0);
}

/// The window's answer to being asked to quit: not now. The next ask warns again.
#[tauri::command]
#[specta::specta]
fn quit_cancelled(quitting: tauri::State<'_, Quitting>) {
    quitting.never_mind();
}

/// Hides the window, which is what its close button does. Every session keeps running.
#[tauri::command]
#[specta::specta]
fn hide_window(window: tauri::Window) {
    windows::put_away(&window);
    crate::measure::windows_changed(window.app_handle());
}

/// Whether the window is on screen. The scenario tests ask; nothing in the UI does.
#[tauri::command]
#[specta::specta]
fn window_showing(window: tauri::Window) -> bool {
    window.is_visible().unwrap_or(false)
}

impl From<chats::Open> for OpenChat {
    fn from(open: chats::Open) -> Self {
        Self {
            session: open.session,
            sandbox: open.harness.map(|_| {
                match open.sandbox {
                    Some(purlis_core::sandbox::Level::Full) => "full",
                    Some(purlis_core::sandbox::Level::Floor) => "floor",
                    None => "none",
                }
                .to_owned()
            }),
            sandbox_why: open.floorless,
            // Its browser's sites are the project's to count (`drawn_of`).
            browser_sites: None,
            // The store's record of it, which `drawn_of` reads: not part of what opened.
            id: None,
            name: open.name,
            cwd: open.cwd.map(|cwd| cwd.display().to_string()),
            harness: open.harness.map(Harness::name).map(str::to_owned),
            unreported: open
                .harness
                .and_then(Harness::unreported)
                .map(str::to_owned),
            cant_report_asks: (!purlis_core::harness_card::reports_asks(
                open.declared
                    .as_ref()
                    .or_else(|| open.harness.map(Harness::declared)),
            ))
            .then_some(true),
            // The declaration it started on, a project's or this machine's (#1134, #968), else
            // the built-in's: a chat on a declared harness has its card's button too.
            card: open
                .declared
                .as_ref()
                .map(purlis_core::harness_card::of)
                .or_else(|| open.harness.map(purlis_core::harness_card::built_in_card))
                .map(|card| HarnessGlance::from(&card)),
            profile: open.profile,
            pool: None,
            clones_come_back: None,
            hibernates: None,
            hibernate_greyed: None,
            unresumable: None,
            requests_open: None,
            workspace: open.workspace,
            persona: open.persona,
            in_front: open.in_front,
            shows: open.shows,
            tasks_limit: None,
            tasks_running: None,
            at_limit: None,
            waiting_on_memory: None,
            beside: open.beside,
            pinned: open.pinned,
            label: open.label,
            from: open
                .from
                .as_ref()
                .map(|from| HandedFromNote::of(from, open.tab)),
            guessed: None,
            untaken: open.untaken,
            restoring: None,
            one_job: open.one_job.then_some(true),
            studio: open.studio.as_ref().map(skilldrafts::StudioLink::from),
            unseen: open.unseen.then_some(true),
            resumed: match &open.how {
                Reopened::Resumed(id) => Some(id.to_string()),
                Reopened::Fresh(_) => None,
            },
            fresh: match &open.how {
                Reopened::Resumed(_) => None,
                // The words the pane shows. They say what charter knows and no more: not
                // that there was no conversation, but that nothing recorded one.
                Reopened::Fresh(Fresh::NoConversationRecorded) => {
                    Some("no conversation was recorded for it".to_owned())
                }
                Reopened::Fresh(Fresh::NoResumeForThisProgram) => {
                    Some("purlis has not measured how this program resumes".to_owned())
                }
                Reopened::Fresh(Fresh::SessionNamedByTheOperator) => {
                    Some("its own arguments name a session, so purlis added none".to_owned())
                }
                Reopened::Fresh(Fresh::WorkspaceRenamed) => Some(
                    "its workspace was renamed, and Claude Code keeps a conversation under the \
                     folder it ran in"
                        .to_owned(),
                ),
            },
        }
    }
}

/// What every chat is doing, and which of them are asking for you.
///
/// The window asks once, when it opens; after that it is told (`chat-moved`). A chat the app
/// has never heard from is `unknown`, which is what the spec says a harness with no state
/// hook shows.
#[tauri::command]
#[specta::specta]
fn chat_states(planes: tauri::State<'_, Planes>, plane: PlaneId) -> Result<Vec<Moved>, String> {
    let held = planes.held(&plane)?;
    Ok(held
        .chats()
        .open_now()
        .into_iter()
        // A grade's chat is drawn nowhere, so its state is no row's (SK-16).
        .filter(|open| !held.chats().kept_from_the_window(open.session))
        .map(|open| held.board().now(open.session))
        .collect())
}

/// The skill run open in each open chat, for the chip on its tab (SK-3, #2766).
///
/// The window asks once, when it opens; after that it is told (`chat-skill-run`). A chat with
/// no run open is not answered.
#[tauri::command]
#[specta::specta]
fn chat_skill_runs(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
) -> Result<Vec<skillrun::ChatSkillRun>, String> {
    let held = planes.held(&plane)?;
    let open = held.chats().open_now();
    Ok(held
        .hooks()
        .skill_runs()
        .now(open.into_iter().map(|open| open.session)))
}

/// What each working chat is doing, in a kind and at most one short name (#1493).
///
/// The window asks once, when it opens; after that it is told (`chat-doing`). Only chats the
/// board has running are answered: a chat whose hooks the app has not heard has no line.
#[tauri::command]
#[specta::specta]
fn chat_doings(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
) -> Result<Vec<doing::ChatDoing>, String> {
    Ok(planes.held(&plane)?.hooks().doing_now())
}

/// Sends what a pane typed to the session's program, in the chat's lane: it answers at once,
/// and a send the host refuses is said on the chat's pane (#4734, ADR 0108). Anything but the
/// terminal's own answer drops a curation prompt still waiting to be typed into it
/// (`Held::queue_operator_input`).
#[tauri::command]
#[specta::specta]
fn send_input(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    session: u32,
    text: String,
) -> Result<(), String> {
    planes
        .held(&plane)?
        .queue_operator_input(session, text.into_bytes());
    Ok(())
}

/// Sends a pane's bytes that are not text to the session's program, each as the one byte it
/// is: a mouse report in the default encoding, which xterm hands over one character per byte
/// (charter#493). Sent as text, a byte above 127 would reach the program as two.
#[tauri::command]
#[specta::specta]
fn send_input_bytes(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    session: u32,
    bytes: Vec<u8>,
) -> Result<(), String> {
    planes.held(&plane)?.queue_operator_input(session, bytes);
    Ok(())
}

/// Tells a session how big the pane showing it now is, in the chat's lane: it answers at once
/// (#4734, ADR 0108).
#[tauri::command]
#[specta::specta]
fn resize_session(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    session: u32,
    columns: u16,
    rows: u16,
) -> Result<(), String> {
    planes
        .held(&plane)?
        .queue_resize(session, Size { columns, rows });
    Ok(())
}

/// **A piece of a session's output, as the bytes its program wrote** (#4745): sent on a
/// channel as a raw body, so the window is handed an `ArrayBuffer` for its terminal to decode,
/// where a string would be escaped into JSON and parsed back out of script source on the way.
pub struct OutputBytes(pub Vec<u8>);

impl tauri::ipc::IpcResponse for OutputBytes {
    fn body(self) -> tauri::Result<tauri::ipc::InvokeResponseBody> {
        Ok(tauri::ipc::InvokeResponseBody::Raw(self.0))
    }
}

impl specta::Type for OutputBytes {
    fn definition(_: &mut specta::Types) -> specta::datatype::DataType {
        specta_typescript::define("ArrayBuffer").into()
    }
}

/// Opens a view of a session for a pane that is now on screen: the channel is sent the screen
/// as it already is, and then the session's output, each piece the bytes it is (#4745).
/// Answers with the id that closes the view.
///
/// Off the window's thread, in its turn in the chat's lane (#4734, ADR 0108): after every
/// resize the pane sent before it (#891), and answered once the host has. `history` is the most
/// lines of history the screen is drawn with, the newest (#4742), or all of them; the answer
/// says how many are older.
#[tauri::command]
#[specta::specta]
async fn watch_session(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    session: u32,
    output: Channel<OutputBytes>,
    history: Option<u32>,
) -> Result<Watching, String> {
    let held = planes.held(&plane)?;
    crate::answer("watch_session", "opening a view of a chat", move || {
        let newline = held.chats().newline(session);
        let watching = held.watch_in_turn(
            session,
            // A view whose window has gone is closed by the pane that owned it; until then,
            // what it cannot take is dropped rather than held, and the session keeps running.
            // The pane reports what it drew (`session_drawn`), and the view is paced by it
            // (#4733).
            Box::new(move |bytes| {
                let _ = output.send(OutputBytes(bytes));
            }),
            history,
        )?;
        Ok(Watching {
            view: watching.view,
            columns: watching.size.columns,
            rows: watching.size.rows,
            scrollback: sessions::SCROLLBACK,
            newline,
            older: watching.older,
        })
    })
    .await
}

/// The pane drawing view `view` of session `session` has drawn `pieces` more of what its
/// channel was sent, in order (#4733). Only what is drawn is acknowledged to the session host,
/// so a pane that cannot keep up is sent a fresh screen rather than a backlog.
#[tauri::command]
#[specta::specta]
fn session_drawn(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    session: u32,
    view: u32,
    pieces: u32,
) -> Result<(), String> {
    planes.held(&plane)?.session_drawn(session, view, pieces)
}

/// Closes a view, for a pane that has gone off screen, in the chat's lane: it answers at once
/// (#4734, ADR 0108). The session keeps running.
#[tauri::command]
#[specta::specta]
fn unwatch_session(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    session: u32,
    view: u32,
) -> Result<(), String> {
    planes.held(&plane)?.queue_unwatch(session, view);
    Ok(())
}

/// The sessions that are running, in the order they were opened.
#[tauri::command]
#[specta::specta]
fn running_sessions(planes: tauri::State<'_, Planes>, plane: PlaneId) -> Result<Vec<u32>, String> {
    Ok(planes.held(&plane)?.chats().sessions().running())
}

/// Hands `ipc_commands.rs`'s list, both classes of it, to `tauri-specta`. Its `e2e_only` is
/// left out of every build but the `e2e` one.
#[cfg(not(feature = "e2e"))]
macro_rules! register {
    (
        value_free: [$($($free:ident)::+),* $(,)?],
        vault_values: [$($($value:ident)::+),* $(,)?],
        e2e_only: [$($($e2e:ident)::+),* $(,)?] $(,)?
    ) => {
        collect_commands![$($($free)::+,)* $($($value)::+),*]
    };
}

/// Hands `ipc_commands.rs`'s list to `tauri-specta`, with what only a scenario test asks.
#[cfg(feature = "e2e")]
macro_rules! register {
    (
        value_free: [$($($free:ident)::+),* $(,)?],
        vault_values: [$($($value:ident)::+),* $(,)?],
        e2e_only: [$($($e2e:ident)::+),* $(,)?] $(,)?
    ) => {
        collect_commands![$($($free)::+,)* $($($value)::+,)* $($($e2e)::+),*]
    };
}

/// Every command the UI can call, from the one list in `ipc_commands.rs`: the source of the
/// handler, of the TypeScript the UI imports, and — through `build.rs` — of the allow-list that
/// decides which window may call which (ADR 0052).
fn commands() -> Builder<tauri::Wry> {
    Builder::<tauri::Wry>::new()
        .commands(app_commands!(register))
        // What `update://checked` carries. It crosses on an event rather than a command, so it
        // is named here or the window would have to write the shape out by hand.
        .typ::<updates::Offer>()
        // What `chat-input-refused` carries (#4734).
        .typ::<inputlanes::InputRefused>()
        // What `plane-changed` carries, for the same reason.
        .typ::<planewatch::PlaneChanged>()
        // What `files-changed` carries (FM-1).
        .typ::<filewatch::FilesChanged>()
        // What `files-unwatched` carries (#1727, #1160).
        .typ::<filewatch::FilesUnwatched>()
        // What `branch-changed` carries (FM-4).
        .typ::<branchwatch::BranchChanged>()
        // What `files-searched` carries (FM-8).
        .typ::<searchfiles::FilesSearched>()
        // What `extension-heard` carries (charter-app#343).
        .typ::<heard::ExtensionHeard>()
        // What `harness-by-hand` carries (ADR 0062).
        .typ::<hooks::ByHand>()
        // What `chat-prompt-routing` carries (#4445).
        .typ::<useskill::ChatPromptRouting>()
        // What `chat-events` carries: a chat's moves, doings, touches and skill runs (#4746).
        .typ::<chatevents::ChatEvents>()
        // What `browser-ask-ended` carries (#2015).
        .typ::<browserneedsyou::AskEnded>()
        // What `chat-sandbox-blocked` carries (#1338).
        .typ::<hooks::ChatBlocked>()
        // What `chat-sandbox-refused-more` carries (#1353).
        .typ::<hooks::RefusedMore>()
        // What `chat-project-settings-changed` carries (ADR 0067 as amended 2026-10-16).
        .typ::<projectsettings::Rescreened>()
        // What `chat-move` carries (#2048).
        .typ::<chatmoves::MoveTold>()
        .typ::<chatbrowsers::BrowsersEnded>()
        .typ::<chatbrowsers::BrowsersListed>()
        .typ::<chatbrowsers::TimelineMoved>()
        // What `theme-drafts-close-handed` carries (#2761).
        .typ::<themedrafts::CloseHanded>()
        // What `smart-close` carries (ADR 0064).
        .typ::<smartclose::SmartClosing>()
        // What `chats-reconnecting` carries (#2496).
        .typ::<reconnecting::ChatsReconnecting>()
        // What `chat-hibernation-changed` carries (SC-4j, #7639): a woken run's unread text rides it.
        .typ::<hibernation::Changed>()
        // What `fresh-runners-kept` carries (#4569).
        .typ::<freshkept::FreshRunnersKept>()
        // What `queued-merges-unread` carries (#9491).
        .typ::<mergeholds::QueuedMergesUnread>()
        // What `prerequisites-changed` carries, `project_prerequisites` answers and the hook socket
        // hands a chat's `purlis`, and the event's name (ADR 0130 §2).
        .typ::<prerequisites::Prerequisites>()
        .constant("PREREQUISITES_CHANGED", prerequisites::EVENT)
        // What `project-ready` carries, and the event's name (#5322).
        .typ::<projectready::ProjectReady>()
        .constant("PROJECT_READY", projectready::EVENT)
        // Sent as purlis owes chats a restart by itself, its payload the project (#10472).
        .constant("RESTARTS_OWED", poolprofiles::RESTARTS_OWED)
        // What `projects_not_held` answers, read again on `projects-not-held` (#2846).
        .typ::<notheld::ProjectNotHeld>()
        // What `chat-stop` carries (#1448).
        .typ::<stopping::ChatStop>()
        // The Repos view's read model (#8131): core's own types, exported from their one
        // definition (D28.1) before `repos_model` answers it (V2.4).
        .typ::<purlis_core::reposmodel::ReposModel>()
        // What the Repos view's event carries, and its name (V2.5).
        .typ::<purlis_core::reposmodel::changed::ReposModelChanged>()
        .constant("REPOS_MODEL_CHANGED", windows::REPOS_MODEL_CHANGED)
        // What a window without the Repos view is told of the disks, and its name (D3, R-258).
        .typ::<purlis_core::reposmodel::changed::ReposGlance>()
        .constant("REPOS_GLANCE", windows::REPOS_GLANCE)
        // What `activity-line` carries (#1495).
        .typ::<activity::ActivityHeard>()
        // The event a launch without the session bus is told the bus answers on (`portal.rs`),
        // named once for both sides.
        .constant("SESSION_BUS_ANSWERS", portal::ANSWERS)
        // The event a browser refused for the engine's sandbox raises its Notice on (#2835).
        .constant(
            "ENGINE_SANDBOX_NEEDED",
            enginesandbox::ENGINE_SANDBOX_NEEDED,
        )
        // The event a project's report drafts are read again on (#5694).
        .constant("REPORT_DRAFTS_CHANGED", reportdrafts::REPORT_DRAFTS_CHANGED)
        // The event a pool's beginning to mint without asking raises its Notice on (#4442).
        .constant(
            "POOL_MINTS_WITHOUT_ASKING",
            clusterpools::POOL_MINTS_WITHOUT_ASKING,
        )
        // The event a cluster pool's network policies were checked on.
        .constant("POOL_NETWORK_CHECKED", clusterpools::POOL_NETWORK_CHECKED)
        // The event a pool's pin found changed, or holding again, raises its Notice on (#6270).
        .constant("POOL_PIN_CHANGED", dockerpools::POOL_PIN_CHANGED)
        // The event a pool's runner found with no room moves its Notice on (#10752).
        .constant("POOL_NO_ROOM", dockerpools::POOL_NO_ROOM)
        // A pool's disk, looked at anew (#10756).
        .constant("POOL_DISK", dockerpools::POOL_DISK)
        // The event the profiles to sign in again on a pool's new runner moved on (#10174).
        .constant("POOL_SIGN_INS_WANTED", dockerpools::POOL_SIGN_INS_WANTED)
        // The event something of the paired phones changed on.
        .constant("PHONES_CHANGED", phones::PHONES_CHANGED)
        // The event the engine's downloads changed on (#2207).
        .constant("ENGINE_DOWNLOAD", enginedownload::ENGINE_DOWNLOAD)
        // Every step of the step contract, by its name in the log (#7865): what the window's
        // plain words for a step (`stepWords.ts`) are held to.
        .constant(
            "STEP_NAMES",
            purlis_session_protocol::steps::Name::ALL
                .map(purlis_session_protocol::steps::Name::as_str),
        )
        // What `theme_specimen` answers while the painter draws another specimen (#2331): the
        // window asks again later, matching it whole.
        .constant("SPECIMEN_BUSY", specimen::BUSY)
        // The event a link's close of chats with theme drafts reaches the window on (#2761).
        .constant("CLOSE_HANDED", themedrafts::CLOSE_HANDED)
        // The Skill studio's catalogue row and a persona's scope key (#2768): named once for
        // the persona page's summary row and the window's catalogue.
        .constant("SKILL_STUDIO_IN", skillstudio::STUDIO_IN)
        .constant("SKILL_NEEDS_IN", skillstudio::NEEDS_IN)
        .constant("SKILL_RUNS_PANEL", skillstudio::RUNS_PANEL)
        // What `skill-grade` carries, and the event's name (SK-16, #2779).
        .typ::<skillgrade::SkillGradeStep>()
        .constant("SKILL_GRADE", skillgrade::EVENT)
        // What `skill-grades` carries, and its name: Select's Grade of several skills (#5356).
        .typ::<skillgrade::batch::SkillGradesStep>()
        .constant("SKILL_GRADES", skillgrade::batch::EVENT)
        // What `router-grade` carries, and the event's name (SK-15e, #3233).
        .typ::<routergrade::RouterGradeStep>()
        .constant("ROUTER_GRADE", routergrade::EVENT)
        // What `skill-grade-after-edit` carries, and its name (SK-58, #3238).
        .typ::<skillgrade::after_edit::SkillGradeAfterEditStep>()
        .constant("SKILL_GRADE_AFTER_EDIT", skillgrade::after_edit::EVENT)
        .constant("PERSONA_SCOPE_KEY", skillstudio::PERSONA_SCOPE_KEY)
        // How long a task's question waits on its asking chat (#4841): a question's trail says
        // it from the rule, never from a number of its own.
        .constant(
            "A_QUESTION_WAITS_SECS",
            purlis_core::dispatchtalk::A_QUESTION_WAITS_SECS,
        )
        // What the Keep task screens row says of the store (#6306, #6451's review): its caps
        // and how long a screen is kept, from the core's own numbers.
        .constant(
            "TASK_SCREENS_MOST_KEPT",
            purlis_core::chatscreens::MOST_KEPT as u64,
        )
        .constant(
            "TASK_SCREENS_MOST_KEPT_MIB",
            purlis_core::chatscreens::MOST_KEPT_BYTES / (1024 * 1024),
        )
        .constant(
            "TASK_SCREENS_KEPT_FOR_DAYS",
            purlis_core::retention::KEEP_FOR.as_secs() / (24 * 60 * 60),
        )
        // How long a pool sign-in waits on its runner for its page, and then for its next step
        // (#7939, #7942's review): the strip says each limit from the core's own number.
        .constant(
            "POOL_SIGN_IN_PAGE_WITHIN_SECS",
            purlis_core::profilestore::sign_in::driven::PAGE_WITHIN.as_secs(),
        )
        .constant(
            "POOL_SIGN_IN_NEXT_WITHIN_SECS",
            purlis_core::profilestore::sign_in::driven::NEXT_WITHIN.as_secs(),
        )
        // What helps a pool whose runner runs an older purlis, where the window can't move it
        // (#5175, #8650): the core's own words, so the step and the sign-in say it once.
        .constant(
            "OLDER_RUNNER_OWN_IMAGE",
            poolsetuptab::OLDER_RUNNER_OWN_IMAGE,
        )
        .constant("OLDER_RUNNER_CLUSTER", poolsetuptab::OLDER_RUNNER_CLUSTER)
        // The one rule for a character a reader does not see (SK-51, #3202): the window marks
        // what it draws itself from the core's own tables, never from a list of its own.
        .constant(unicoderule::UNICODE_RULE, unicoderule::rule())
}

/// Where the generated TypeScript lives.
///
/// Anchored to this crate's own directory, not to the working directory. A debug build
/// writes it at every start, and the app is started from wherever the operator is — so a
/// relative path scatters a `src/bindings.ts` beside every plane, every temp directory a
/// test runs in, and anywhere else the app is launched from. One such file was committed
/// before this was noticed.
#[cfg(any(test, all(debug_assertions, not(feature = "e2e"))))]
const BINDINGS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../src/bindings.ts");

/// How the TypeScript is written, so that the app and the test that guards it agree.
#[cfg(any(test, all(debug_assertions, not(feature = "e2e"))))]
fn typescript() -> specta_typescript::Typescript {
    specta_typescript::Typescript::default()
}

/// Where the UI RPC's typed client lives (FD-26): the same commands, over the link to `charterd`.
/// Not in the `e2e` build's tests, which do not check it (#7872).
#[cfg(all(test, not(feature = "e2e")))]
const UI_RPC: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../src/uiRpc.ts");

/// The import every generated command calls through: Tauri's IPC.
#[cfg(test)]
const TAURI_INVOKE: &str =
    "import { invoke as __TAURI_INVOKE, Channel } from \"@tauri-apps/api/core\";";

/// The UI RPC's typed TypeScript client (ADR 0068 §4, FD-26): what `tauri-specta` generates
/// from `ipc_commands.rs`, with each command sent by `uiRpcLink.ts` on the link's control lane
/// instead of over Tauri's IPC. One generator, so the two clients cannot disagree about a
/// command, its arguments or its types; only the transport differs.
#[cfg(test)]
fn ui_rpc_client() -> String {
    let out = tempfile::tempdir().expect("a directory to generate into");
    let generated = out.path().join("bindings.ts");
    commands()
        .export(typescript(), &generated)
        .expect("the bindings are generated");
    let bindings =
        std::fs::read_to_string(&generated).expect("the generated bindings are readable");
    assert!(
        bindings.contains(TAURI_INVOKE),
        "tauri-specta no longer imports Tauri's invoke as the UI RPC's client expects"
    );
    let client = without_channel_commands(&bindings);
    // `Channel` stays imported only while something the client keeps still names it.
    let names = if client.contains("Channel<") {
        "invoke as __TAURI_INVOKE, windowOnly as __WINDOW_ONLY, windowOnlyRefused as \
         __WINDOW_ONLY_REFUSED, windowOnlyResult as __WINDOW_ONLY_RESULT, \
         windowOnlyStartRefused as __WINDOW_ONLY_START_REFUSED, \
         windowOnlyLimitRefused as __WINDOW_ONLY_LIMIT_REFUSED, Channel"
    } else {
        "invoke as __TAURI_INVOKE, windowOnly as __WINDOW_ONLY, windowOnlyRefused as \
         __WINDOW_ONLY_REFUSED, windowOnlyResult as __WINDOW_ONLY_RESULT, \
         windowOnlyStartRefused as __WINDOW_ONLY_START_REFUSED, \
         windowOnlyLimitRefused as __WINDOW_ONLY_LIMIT_REFUSED"
    };
    client.replacen(
        TAURI_INVOKE,
        &format!(
            "// The UI RPC's client (FD-26): bindings.ts's commands, sent over the link to \
             charterd.\nimport {{ {names} }} from \"./uiRpcLink\";"
        ),
        1,
    )
}

/// The generated `commands` object without each command that takes a `Channel`: a channel is
/// Tauri's stream to the window, and on the link a terminal's bytes are a view of the session
/// protocol instead (ADR 0068 §4).
///
/// A command starts at a line `\t<name>: (<args>) => …` directly inside the object, with the
/// doc comment right above it, and runs to the next one's doc comment. A return type's own
/// fields sit at the same indent but are never `(…) => …`, so only a command starts one.
#[cfg(test)]
fn without_channel_commands(bindings: &str) -> String {
    let lines: Vec<&str> = bindings.split_inclusive('\n').collect();
    let Some(open) = lines
        .iter()
        .position(|l| l.starts_with("export const commands = {"))
    else {
        return bindings.to_owned();
    };
    // `};` alone on a line: a return type's own `}` at the margin is always followed by more.
    let close = (open + 1..lines.len())
        .find(|&i| lines[i].trim_end() == "};")
        .unwrap_or(lines.len());
    let starts_a_command = |line: &str| {
        line.strip_prefix('\t').is_some_and(|rest| {
            let name_end = rest
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                .unwrap_or(0);
            // The name and the opening of its arguments: a command whose arguments run over
            // several lines begins here too, and is not part of the command before it (which
            // would be left out with it where it is the window's alone).
            name_end > 0 && rest[name_end..].starts_with(": (")
        })
    };
    let is_doc = |line: &str| {
        let line = line.trim_start();
        line.starts_with("/**") || line.starts_with('*')
    };
    // Where each command's text begins: its doc comment, or the command itself.
    let mut begins: Vec<usize> = (open + 1..close)
        .filter(|&i| starts_a_command(lines[i]))
        .map(|mut i| {
            while i > open + 1 && is_doc(lines[i - 1]) {
                i -= 1;
            }
            i
        })
        .collect();
    begins.push(close);
    let mut out: String = lines[..=open].concat();
    out.push_str(&lines[open + 1..begins[0]].concat());
    for pair in begins.windows(2) {
        let command = lines[pair[0]..pair[1]].concat();
        let window_only = purlis_session_protocol::ui::window_only_commands()
            .any(|name| command.contains(&format!("(\"{name}\"")));
        if command.contains("Channel<") {
            continue;
        }
        if window_only {
            // The window's alone (#1927): the link's client has the name and sends nothing.
            // Called there, it answers that it is done in purlis's own window, so a page
            // shown off the window says so where it has not hidden the control, and
            // `inTheWindow` reads it as a call the page cannot make.
            let first = lines[pair[0]..pair[1]]
                .iter()
                .find(|line| starts_a_command(line))
                .copied()
                .unwrap_or_default();
            let name = first.trim_start().split(':').next().unwrap_or_default();
            // A command with a typed result answers its own error's shape, so a page reads
            // the refusal as it reads any of that command's errors. A shape not known here
            // stops the generator: say what its refusal is before the client has it.
            let stub = if !command.contains("typedError<") {
                "__WINDOW_ONLY"
            } else if command.contains(", string>(__TAURI_INVOKE(") {
                "__WINDOW_ONLY_RESULT"
            } else if command.contains(", Refused>(__TAURI_INVOKE(") {
                "__WINDOW_ONLY_REFUSED"
            } else if command.contains(", StartRefused>(__TAURI_INVOKE(") {
                "__WINDOW_ONLY_START_REFUSED"
            } else if command.contains(", LimitRefused>(__TAURI_INVOKE(") {
                "__WINDOW_ONLY_LIMIT_REFUSED"
            } else {
                panic!(
                    "`{name}` is the window's alone and its error is a shape the link's client has no refusal for"
                )
            };
            out.push_str(&format!("\t{name}: {stub},\n"));
            continue;
        }
        out.push_str(&command);
    }
    out.push_str(&lines[close..].concat());
    out
}

/// The shared lock this app holds on the config home for its life (`renamelocal::busy::LOCK`).
struct HoldsTheConfigHome(#[allow(dead_code)] purlis_core::filelock::Held);

/// The variable the upgrade scenario sets to have the `e2e` build migrate at its launch
/// (RN-10, #1268). Read only by that build; `e2e/upgrade.test.ts` holds the spec's spelling
/// to this one.
#[cfg(feature = "e2e")]
const SCENARIO_MIGRATES: &str = "PURLIS_E2E_RENAME_LOCAL";

/// Whether the `e2e` build runs the launch's rename-local, given [`SCENARIO_MIGRATES`]'s value.
///
/// Off unless it is exactly `1`. The scenario specs name the old folders (D-RN5-7), so every run
/// but the upgrade spec's (`wdio.upgrade.conf.ts`) keeps them where they are.
#[cfg(any(test, feature = "e2e"))]
fn scenario_migrates_at_launch(value: Option<&str>) -> bool {
    value == Some("1")
}

/// What the launch's rename-local said, for the app's log.
fn log_the_rename(renamed: &purlis_core::renamelocal::Moved) {
    match &renamed.refused {
        Some(why) => tracing::warn!("purlis: the local rename waits: {why}"),
        None => {
            for line in &renamed.said {
                tracing::info!("purlis: rename-local: {line}");
            }
            if !renamed.complete {
                tracing::warn!(
                    "purlis: rename-local left some old names in place; they are still read"
                );
            }
        }
    }
}

/// Ends this launch, said in a dialog, when the app under its old identifier is running beside it
/// (`renamelocal::busy::older_app_at_launch`). The update's restart, whose parent is the old app,
/// is let through. Asked for a few seconds first, since an old app quitting may still be letting
/// go of its endpoint.
///
/// **Before Tauri is built**, with the dialog the dialog plugin draws through (`rfd`): the
/// plugin's blocking show waits on the event loop, which does not run until `setup` returns,
/// so asked from `setup` it would never return; and returning from `setup` early would leave
/// the window and the app's state half made.
#[cfg(not(feature = "e2e"))]
fn refuse_beside_the_old_app() {
    use purlis_core::renamelocal::busy;
    let places = busy::Places::here();
    let parent = busy::parent_program();
    let own = purlis_core::names::BUNDLE_ID.write;
    let older = || busy::older_app_at_launch(&places, own, parent.as_deref());
    let mut found = older();
    for _ in 0..30 {
        if found.is_none() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
        found = older();
    }
    let Some(why) = found else {
        return;
    };
    tracing::error!("{} ({why})", busy::OLDER_APP_RUNNING);
    let said = busy::OLDER_APP_RUNNING
        .strip_prefix("purlis: ")
        .unwrap_or(busy::OLDER_APP_RUNNING);
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title("purlis")
        .set_description(said)
        .set_buttons(rfd::MessageButtons::Ok)
        .show();
    std::process::exit(1);
}

/// When this binary was started again as the window's session host (`sessionhost.rs`), serve
/// until the window closes its end, and give the code to exit with; otherwise `None`, before
/// anything is read or opened. `main` asks first, so nothing of the app starts in the host.
#[cfg(unix)]
pub fn serve_as_the_session_host_if_asked() -> Option<i32> {
    purlis_host::serve_for_the_window_if_asked(sessionhost::place, hosting_here)
}

/// When this binary was started by the service manager as the session host's login item
/// (FD-17, `loginitems.rs`), serve until a window or the tray's Stop tells it to quit, and give
/// the code to exit with; otherwise `None`, before anything is read or opened. Its standard
/// error is where launchd writes the host's log, or systemd's journal. launchd never rotates
/// that log, so the host keeps it capped itself while it runs (#6687, `purlis_core::hostlog`),
/// once it serves: a second host, about to exit as another serves, leaves the log to that one.
#[cfg(unix)]
pub fn serve_as_a_login_item_if_asked() -> Option<i32> {
    purlis_host::serve_as_a_login_item_if_asked(sessionhost::place, hosting_here, || {
        #[cfg(target_os = "macos")]
        if let Some(log) = sessionhost::managed::log_here() {
            purlis_core::hostlog::keep_capped(log);
        }
    })
}

/// What the session host holds its programs and projects in, on this machine, whoever started
/// it: the window, or the service manager.
#[cfg(unix)]
fn hosting_here(place: &purlis_host::Place) -> purlis_host::Hosting {
    // The core's warnings raised in this host go to its standard error, which the window
    // reads into its own log (#2745): this process installs no log of its own.
    purlis_core::applog::install_for_a_terminal();
    hosting_in(
        place,
        // The event log, opened as the host first holds a project (#2003).
        purlis_core::hookchannel::EventLog::on_this_machine(),
        purlis_core::machine::config_root(),
    )
}

/// [`hosting_here`], with its event log `kept` and what this machine keeps read in `config`.
#[cfg(unix)]
fn hosting_in(
    place: &purlis_host::Place,
    kept: purlis_core::hookchannel::EventLog,
    config: Option<PathBuf>,
) -> purlis_host::Hosting {
    {
        let hosting = purlis_host::Hosting::kept(
            &place.credentials,
            sessionhost::Composes::shipped(),
            purlis_host::Terminals,
            sessionhost::hook_channels(&kept),
            hostedconfinement::ConfinesHere,
        )
        .recording_with(kept)
        .saving_with(hostsaving::InTheHost)
        // Said to each window that links, which may be of another build (#10478).
        .built_as(ownbuild::here())
        .making_way()
        // Its chats' quick questions are answered here, a window there or not (#10617).
        .deciding_with(purlis_core::decider::Decides::as_the_app(
            hostsaving::as_the_window,
        ));
        // `purlis stop --all` is heard with no window there (#2190).
        let hosting = match config {
            // A window's link is relayed to a pool's runner this machine keeps (#2679).
            Some(config) => keeping_phones(hosting, &config)
                .heeding(purlis_core::halt::OnDisk(config.clone()))
                .relaying_with(runnerlinks::relays_to(config.clone()))
                // The kill switch reaches every runner this machine keeps (#2051).
                .stopping_runners_with(runnerlinks::every_runner(config.clone()))
                .running_again_with(runnerlinks::runs_again(config.clone()))
                .draining_with(runnerlinks::drains_to(config)),
            None => hosting,
        };
        purlis_core::browsers::given_to(hosting)
    }
}

/// `hosting`, keeping the phones paired with this machine and the route they come in on (#9758,
/// #9759, ADR 0136): the person's own host's alone, never a runner's, which `purlis serve` builds.
/// Where this machine has no id to name itself by, it pairs none.
#[cfg(unix)]
fn keeping_phones(hosting: purlis_host::Hosting, config: &std::path::Path) -> purlis_host::Hosting {
    match purlis_core::machine::device_id(config) {
        Ok(home) => hosting
            .keeping_phones_in(&purlis_core::machine::dir(config), &home)
            // Listens on nothing until the person turns it on (#9759).
            .routing_phones(phones::Here {
                config: config.to_path_buf(),
            }),
        Err(why) => {
            tracing::warn!("purlis: no phone is let in, as this machine has no id: {why}");
            hosting
        }
    }
}

/// Where every project's chats run: in the session host the window started, and nowhere else
/// (#2005). With no host of the window's own, its chats are refused with the reason, never run
/// in the window instead (ADR 0068, Ruled 3); a platform with no session host runs none.
fn where_chats_run(app: &tauri::App, planes: Planes) -> Planes {
    // A way back a person set while there was one is ignored, and said so once (#2005).
    if purlis_core::envvar::var(hostedsessions::RETIRED_SWITCH).is_some() {
        tracing::info!(
            "purlis: {} is no longer read; chats run in the session host",
            hostedsessions::RETIRED_SWITCH
        );
    }
    // The chats' browsers run in the window's session host too (#2013).
    #[cfg(unix)]
    {
        let planes =
            match app.try_state::<std::sync::Arc<browsers::WindowBrowsers>>() {
                Some(browsers) => planes
                    .driving_browsers_with(std::sync::Arc::clone(&*browsers)
                        as std::sync::Arc<dyn chatbrowsers::Driver>),
                None => planes,
            };
        // The relaunch check reads this line (`tools/relaunch.mjs`).
        tracing::info!("purlis: chats run in the session host on this launch");
        let host = app.state::<sessionhost::SessionHost>();
        let connection = host.connection();
        hold_the_switch_in_the_host(app.handle(), &planes, &connection);
        hostedsessions::chats_in_the_host(planes, &connection)
            // The host saves the projects too (#2002): a quit it does not answer in time ends
            // it before the save at quit.
            .ending_the_host_with(host.ender())
    }
    #[cfg(not(unix))]
    {
        let _ = app;
        planes
    }
}

/// The kill switch is the session host's too while chats run in it (#2001, ADR 0071): every
/// stop reaches the host, a re-arm is the host's first, and once the host answers, the two are
/// brought into line, towards stopped, and every window is told where the switch stands.
#[cfg(unix)]
fn hold_the_switch_in_the_host(
    app: &tauri::AppHandle,
    planes: &Planes,
    connection: &std::sync::Arc<hostedsessions::Connection>,
) {
    let switch = planes.kill_switch();
    switch.held_by(std::sync::Arc::clone(connection) as std::sync::Arc<dyn killswitch::Authority>);
    let told = app.clone();
    let agreed = std::thread::Builder::new()
        .name("purlis-kill-switch-host".into())
        .spawn(move || {
            if switch.agree_with_its_host() {
                let _ = told.emit(killswitch::CHANGED, true);
            }
        });
    if let Err(why) = agreed {
        tracing::warn!("purlis: the kill switch was not compared with the session host's ({why})");
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Before anything else, chats included: the host has no controlling terminal, because a
    // level-3 agent shares its session and could open it (V77, ADR 0080 §1). Started straight
    // from a shell, the app runs again as its own child, which leaves; this process only
    // waits for it and exits as it does.
    let left = purlis_core::noterminal::leave();
    if let Ok(purlis_core::noterminal::Left::Relaunched(code)) = left {
        std::process::exit(code);
    }
    // Read first, so that what it holds is when the process started and not when the window
    // first asked.
    LazyLock::force(&STARTED);
    // Before anything opens a descriptor: an app launchd started (the Finder, the Dock) has a
    // soft limit of 256, and 200 chats hold more than that (ADR 0068 §9, SC-15).
    let raised = purlis_core::openfiles::raise();
    // The crash handler, in the process that is the app (not the one that only waited for it
    // above), before the panic hook, which tells it of a panic it reported (#5691).
    nativecrash::watch();
    // Before anything that can panic: a panic that ends the app is written down on its way
    // out, where one that went to a standard error nobody reads was lost (charter-app#16).
    panics::record();
    // The log folder moves from the old identifier's name to `dev.purlis.app`'s (RN-9) before
    // the log file is opened in it, so this launch's log is already under the new name. Done
    // once, journalled, and only with nothing else of charter's running. Off in the scenario
    // build, whose specs name the old folders (D-RN5-7).
    #[cfg(not(feature = "e2e"))]
    let logs_moved = purlis_core::renamelocal::logs_at_launch();
    // Next, so everything the app notices from here on is kept in a file as well as said on
    // a standard error that, launched from the Dock, nobody reads (#647).
    purlis_core::applog::install();
    #[cfg(not(feature = "e2e"))]
    if let Some(moved) = &logs_moved {
        log_the_rename(moved);
    }
    // A variable that chooses the project, named twice with two values, is refused rather
    // than read under one of its names (D-RN2d-8). The sentence names the remedy, both names
    // set to the same value. It goes to the app's log, which a terminal launch also sees on
    // standard error, and the app does not start: every window it opened would act on a
    // project it guessed.
    if let Some(disagree) = purlis_core::envvar::disagreement() {
        tracing::error!("purlis: {disagree}");
        std::process::exit(2);
    }
    reached("run() entered");
    // The launch log's first line waits for the log's redaction rules, which `applog::install`
    // builds on a thread beside the launch: about 220 ms in CI's debug build. Said as a step of
    // its own, so the wait is not read as the next step's (#2389). Without the launch log
    // nothing waits here; only a line the app says before the rules are built waits for them.
    if launch_log_on() {
        purlis_core::applog::redaction_ready();
        reached("the log's redaction rules are ready");
    }
    reached(&raised.to_string());
    match &left {
        Ok(left) => reached(&format!("the controlling terminal: {left:?}")),
        // Not fatal here: a level-3 chat checks again before it starts, and refuses to start
        // while the host still has a terminal (`purlis_core::acp::NotStarted::Terminal`).
        Err(err) => tracing::warn!("purlis: the app could not leave its terminal: {err}"),
    }
    if matches!(raised, purlis_core::openfiles::Raised::Refused { .. }) {
        tracing::warn!("purlis: {raised}");
    }
    // Before anything touches GTK: a desktop portal the session bus is still trying to start
    // costs GTK 25 s and WebKitGTK 5 more (charter-app#24). Asked here for 300 ms; when it is
    // silent this does not return — the launch starts again in place without the bus.
    #[cfg(target_os = "linux")]
    portal::start_clear_of_a_silent_portal(reached);
    reached("the desktop portal is asked");
    // The app under its old name, still running beside this one (RN-9): the two identifiers
    // are two single-instance names, so this launch would not be handed to it.
    #[cfg(not(feature = "e2e"))]
    refuse_beside_the_old_app();
    let commands = commands();

    // Not by the `e2e` build, whose commands are more than the ones the TypeScript is made from
    // (`ipc_commands.rs`'s `e2e_only`): what it writes would differ from the committed file.
    #[cfg(all(debug_assertions, not(feature = "e2e")))]
    commands
        .export(typescript(), BINDINGS)
        .expect("the TypeScript bindings are written");
    reached("the bindings are written");

    reached("building");
    // Everything slow about a launch happens inside `build()`: the window is created there,
    // and on a Linux session whose desktop portal cannot start, GTK waits out 25 s of D-Bus
    // and WebKitGTK another 5 before any of it (charter-app#24). Nothing charter can say is
    // on screen yet — there is no screen — so it is said in the log and on standard error, from a thread,
    // while the wait is still going on. `built` below lets the thread go.
    let (built, still_building) = std::sync::mpsc::channel::<()>();
    // A machine with no thread to spare still starts; it just starts without the warning.
    let _ = std::thread::Builder::new()
        .name("charter-slow-start".into())
        .spawn(move || {
            slowstart::while_it_waits(
                &still_building,
                slowstart::LIMIT,
                std::env::consts::OS,
                &mut |line| tracing::warn!("{line}"),
            );
        });

    let app = tauri::Builder::default()
        // First, so a second launch is handed to the app already running rather than
        // starting a second one — which would be a second set of sessions on the same plane.
        //
        // **And its directory is handed over with it.** The arguments and the working
        // directory used to be bound to `_` and dropped, so `charter` typed inside a second
        // plane raised a window showing the first — the operator's ask thrown away at the
        // door. ADR 0033: a second launch hands its plane to the process already running,
        // which raises the window holding that plane or opens one for it.
        .plugin(tauri_plugin_single_instance::init(|app, _args, cwd| {
            lifecycle::show(app);
            second_launch(app, &cwd);
        }))
        .plugin(tauri_plugin_opener::init())
        // No webview navigates off the app, whatever a page it draws links to (FM-2 review).
        .plugin(navguard::plugin())
        .plugin(tauri_plugin_dialog::init())
        // Its commands and setup, but no page script in any webview (#6120): purlis sends
        // notifications from Rust, and an artifact's page would run the shim its ACL refuses.
        .plugin(scriptless::notification())
        // Registered in every build so a broken updater config fails CI's app build, and
        // inert until asked: nothing checks unless `updates::watch` or a command does.
        .plugin(tauri_plugin_updater::Builder::new().build());

    // What the scenario tests drive the window through. The feature is off in every build
    // anyone is given, so nothing here can be reached in one.
    #[cfg(feature = "e2e")]
    let app = app
        .plugin(tauri_plugin_wdio::init())
        .plugin(tauri_plugin_wdio_webdriver::init());

    // Each command named and timed while it holds the main thread (`mainwatch`, H6b).
    app.invoke_handler(mainwatch::timed(commands.invoke_handler()))
        .menu(lifecycle::menu)
        .on_menu_event(|app, event| {
            mainwatch::command("menu click", || {
                lifecycle::clicked(app, event.id().as_ref());
            });
        })
        // A drop from the file manager (#5378): its files held for the window's import of them,
        // as the system tells the window, so the window never sends a path from outside the
        // workspace.
        .manage(workspacewrites::Dropped::default())
        // A pinned artifact's webviews, and the scheme that serves each only its own bytes
        // (#5952, ADR 0122 §3).
        .manage(artifacts::Artifacts::default())
        // The links its pages followed, waiting on the person (#5956, ADR 0122 §5).
        .manage(artifact_links::Links::default())
        // The device's RAM class, read when the app starts (ADR 0082 §3, SC-4f #7635).
        .manage(diagnostics::Device::default())
        // The windows that time typing (Settings › You › Diagnostics): none as purlis starts.
        .manage(typingtimed::TypingTimed::default())
        .manage(pane_links::PaneLinkAsks::default())
        .register_uri_scheme_protocol(purlis_core::artifact::serve::SCHEME, |ctx, request| {
            mainwatch::command("artifact page request", || {
                artifacts::serve(ctx.app_handle(), ctx.webview_label(), &request)
            })
        })
        .on_window_event(|window, event| {
            mainwatch::command(mainwatch::window_event_name(event), || {
                // A drop from the file manager is told to the window, not its webview (#5378).
                workspacewrites::window_event(window, event);
                // The close button hides the window. Every session is a child of this process
                // (ADR 0025), so a close that ended them would end the day's work; the way out
                // is Quit, which says what it is about to end.
                //
                // A split window closes instead, and hands its projects back to the main window
                // with every chat still running (ADR 0033, amended 2026-09-26).
                match event {
                    tauri::WindowEvent::CloseRequested { api, .. } => {
                        windows::close_requested(window, api);
                    }
                    tauri::WindowEvent::Destroyed => {
                        // Its expanded folders are no longer watched for it (FM-1).
                        if let Some(watch) = window.try_state::<filewatch::FileWatch>() {
                            watch.forget(window.label());
                        }
                        // And its ⌘P listings are let go of (FM-7).
                        if let Some(finder) = window.try_state::<findfiles::FileFinder>() {
                            finder.forget(window.label());
                        }
                        // Nor the branches whose changes it shows (FM-4).
                        if let Some(watch) = window.try_state::<branchwatch::BranchWatch>() {
                            watch.forget(window.label());
                        }
                        // Nor is it sent its projects' Repos view any more (V2.5).
                        // And a project no window holds the view of asks no status (M5).
                        if let Some(viewers) = window.try_state::<reposevents::Viewers>() {
                            let planes = window.try_state::<planes::Planes>();
                            reposmodel::window_gone(planes.as_deref(), &viewers, window.label());
                        }
                        // Nor the theme folders it draws from (#2324).
                        themewatch::forget(window.label());
                        // And its ⌘⇧F searches stop (FM-8).
                        if let Some(searches) =
                            window.try_state::<std::sync::Arc<searchfiles::FileSearches>>()
                        {
                            searches.forget(window.label());
                        }
                        // And a vault set-up it began lets go of its token (#1527).
                        vaults::window_gone(window, window.label());
                        // Nor does it time typing.
                        typingtimed::window_gone(window, window.label());
                        // And it has no Inbox open to hold a notification back (#1694).
                        asknotify::window_gone(window, window.label());
                        // And its artifacts' webviews go with it (#5952).
                        artifacts::close_window_children(window.app_handle(), window.label());
                        windows::destroyed(window);
                    }
                    tauri::WindowEvent::Focused(focused) => {
                        heard_off_the_main_thread(window, Heard::Focused(*focused));
                    }
                    tauri::WindowEvent::Resized(_) | tauri::WindowEvent::Moved(_) => {
                        heard_off_the_main_thread(window, Heard::Placed);
                    }
                    _ => {}
                }
            });
        })
        // A page that reloads begins again with nothing: a vault set-up its last load began
        // lets go of its token, since that page will never send the cancel (#1527).
        .on_page_load(|webview, payload| {
            mainwatch::command("page load", || {
                if payload.event() == tauri::webview::PageLoadEvent::Started {
                    vaults::window_gone(webview, webview.label());
                    // Nor does it time typing: its page begins with that off.
                    typingtimed::window_gone(webview, webview.label());
                    // Nor does it keep the artifacts its last load laid over its tabs (#5952).
                    if windows::is_charter_window(webview.label()) {
                        artifacts::close_window_children(webview.app_handle(), webview.label());
                    }
                    // An artifact's page that loads again loses the port its last load had (#5961).
                    if artifacts::is_artifact(webview.label())
                        && let Some(served) = webview.try_state::<artifacts::Artifacts>()
                    {
                        served.reloaded(webview.label());
                        // And the actions it offered (#5972).
                        artifacts::offers::withdrawn(webview.app_handle(), webview.label());
                    }
                }
            });
        })
        .setup(|app| {
            reached("setup");
            // The main thread watched for stalls from here, its first moment (`mainwatch`).
            mainwatch::start(app.handle());
            // The theme specimen's painter (#2330): hidden windows of this app's own.
            specimen::install(app.handle());
            // One charter per user even without a session bus (`instance.rs`). After the
            // single-instance plugin, which has already handed an ordinary second launch over;
            // before the window and before any plane, whose hook socket `hookwire` removes
            // when it is stale on the promise that no second app is running.
            #[cfg(target_os = "linux")]
            instance::one_per_user(app);
            // The forge proxy's routes (ADR 0128 J): after the one-per-user lock, so the sweep of
            // a crashed app's folders never meets a second app's; it removes only those whose
            // app is gone.
            #[cfg(feature = "forge-wiring")]
            forgeroute::install(
                std::sync::Arc::new(forgewiring::AppHeldSinks::new(
                    app.handle().clone(),
                    forgeroute::quarantine_dir(),
                    forgeroute::object_cache_dir(),
                )),
                std::sync::Arc::new(forgewiring::AppNotices::new(app.handle().clone())),
            );
            // This machine's local state moves to the purlis names (RN-5, V93f): after the
            // single-instance handoff and the one-per-user lock, so a second launch never
            // migrates, and before any project, chat or watch opens a file under one. Anything
            // else of charter's still running makes it wait for the next launch (D-RN5-11).
            // Off in the scenario build, whose specs name the old folders (D-RN5-7), unless its
            // upgrade spec asks (RN-10). The vaults it left waiting, because macOS would have
            // asked about their items, are the window's to offer (`vaultswaiting.rs`, #1306).
            #[cfg(not(feature = "e2e"))]
            let waiting = match purlis_core::renamelocal::at_launch(
                &app.config().identifier,
                plugin_to_move(app.handle()),
            ) {
                Some(renamed) => {
                    log_the_rename(&renamed);
                    renamed.waiting
                }
                None => Vec::new(),
            };
            // The upgrade scenario turns it on for its one app (RN-10). Fenced, so its busy
            // check asks only the project's own sockets, its keychain is the stub, and the
            // harnesses are left alone (no plugin to move).
            #[cfg(feature = "e2e")]
            let waiting = if scenario_migrates_at_launch(
                purlis_core::envvar::var(SCENARIO_MIGRATES).as_deref(),
            ) {
                match purlis_core::renamelocal::at_launch(&app.config().identifier, None) {
                    Some(renamed) => {
                        log_the_rename(&renamed);
                        renamed.waiting
                    }
                    None => Vec::new(),
                }
            } else {
                Vec::new()
            };
            // The local project out of the config home a chat's sandbox denies (#1670), after
            // rename-local named the folders and before any project opens.
            firstrun::move_the_local_project();
            // What the masks knew before this start, before any chat is taken back (#10390).
            purlis_core::secrets::seen::keep_across_restarts();
            // The copies of Docker's settings that runs which ended outright left behind
            // (#2893): off the launch's path, and only those older than a day.
            #[cfg(unix)]
            std::thread::spawn(purlis_core::dockerpool::settings::sweep_at_start);
            // The bundles of sends that did not land, past their time (#9356).
            std::thread::spawn(|| {
                if let Some(kept) = purlis_core::codelink::kept::root_here() {
                    purlis_core::codelink::kept::Store::at(kept)
                        .sweep(std::time::SystemTime::now());
                }
            });
            // Each harness folder this machine uses becomes a profile in place, before any chat
            // starts (ADR 0095 §2, #2033): from the app's own environment, which its chats are
            // started from. Off in the scenario build, whose home is the person's.
            #[cfg(not(feature = "e2e"))]
            match purlis_core::profilestore::adopt_at_launch() {
                Ok(adoption) => {
                    for profile in adoption.adopted {
                        tracing::info!(
                            "purlis: adopted {} as the profile `{}`",
                            profile.folders.config.display(),
                            profile.name
                        );
                    }
                    for why in adoption.passed_over {
                        tracing::warn!("purlis: {why}");
                    }
                }
                Err(why) => tracing::warn!("purlis: no harness folder was adopted: {why}"),
            }
            // Waits let go on a pool are told to the windows (#4228), and `purlis profile
            // remove` in the person's own terminal reaches the pools' runners through this
            // window (#4141): after the adoption, so a folder adopted now counts as a profile.
            poolprofiles::tells_through(app.handle().clone());
            reportdrafts::tells_through(app.handle().clone());
            #[cfg(unix)]
            poolprofiles::listen_for_the_command_line();
            // From here on this app holds the config home: no rename-local of a later launch,
            // or of a terminal, moves it while the app runs.
            let mut holds_the_config_home = false;
            if let Some(root) = purlis_core::machine::config_root()
                && let Some(held) = purlis_core::renamelocal::busy::hold_shared(&root)
            {
                app.manage(HoldsTheConfigHome(held));
                holds_the_config_home = true;
            }
            // The session host, started as the window's first client once the config home its
            // credentials go in is where it stays (#1997). Its socket's folder is made here,
            // before any chat starts, so each chat's sandbox denies a folder that is there; the
            // host itself starts off the first paint.
            #[cfg(unix)]
            {
                let host = sessionhost::SessionHost::default();
                // The window says so when its supervisor gives up on the host (#2007).
                let failing = host.failing();
                failing.telling({
                    let window = app.handle().clone();
                    std::sync::Arc::new(move |now: Option<hostfailing::Failing>| {
                        let _ = window.emit(hostfailing::FAILING, now);
                    })
                });
                // And when the system will not run it in the background (FD-17).
                failing.telling_not_in_the_background({
                    let window = app.handle().clone();
                    std::sync::Arc::new(move |why: hostfailing::NotInTheBackground| {
                        let _ = window.emit(hostfailing::NOT_IN_THE_BACKGROUND, why);
                    })
                });
                // And when the host it runs its chats in is of another build (#10478).
                failing.telling_another_build({
                    let window = app.handle().clone();
                    std::sync::Arc::new(move |now: Option<hostfailing::AnotherBuild>| {
                        let _ = window.emit(hostfailing::ANOTHER_BUILD, now);
                    })
                });
                app.manage(failing);
                // While something keeps the host running, its service manager runs it, and the
                // window connects to that one (FD-17, ADR 0068 §3).
                if let Some((manager, runs_it)) = loginitems::manager() {
                    host.with_manager(manager, runs_it);
                }
                host.start();
                // The person's browsers run in it too (#2012).
                // A browser whose engine ends by itself leaves its chat at once, with any Ask
                // about it (#2385).
                let window = app.handle().clone();
                let browsers = std::sync::Arc::new(
                    browsers::WindowBrowsers::new(host.connection())
                        .budgeted_by(std::sync::Arc::new(|| {
                            purlis_core::browserlimits::Limits::here().on_this_device
                        }))
                        .telling_ended(std::sync::Arc::new(move |program: String| {
                            let window = window.clone();
                            // The link's thread tells it: what follows is done off it.
                            tauri::async_runtime::spawn_blocking(move || {
                                if let Some(planes) = window.try_state::<planes::Planes>() {
                                    chatbrowsers::engine_ended(&planes.every_held(), &program);
                                }
                            });
                        }))
                        // Who drives each browser, and that someone typed, in the event log
                        // (#2293): told off the window, on the thread of the person's command.
                        .saying({
                            let window = app.handle().clone();
                            std::sync::Arc::new(move |root, said| {
                                if let Some(planes) = window.try_state::<planes::Planes>() {
                                    chatbrowsers::say(&planes.every_held(), root, said);
                                }
                            })
                        }),
                );
                // The browsers on a pool's runner end once a chat ran there without the
                // sandbox (D-2050-28): off the thread that kept it.
                let ending = std::sync::Arc::downgrade(&browsers);
                host.connection()
                    .ending_browsers_with(std::sync::Arc::new(move |pool: &str| {
                        let (ending, pool) = (ending.clone(), pool.to_owned());
                        tauri::async_runtime::spawn_blocking(move || {
                            if let Some(browsers) = ending.upgrade() {
                                browsers.end_on(&pool);
                            }
                        });
                    }));
                app.manage(browsers);
                app.manage(host);
            }
            // No session host to fail where none runs.
            #[cfg(not(unix))]
            app.manage(std::sync::Arc::new(hostfailing::HostFailing::default()));
            // A grade a person asks for at a terminal runs here (SK-61, #3241).
            skillgrade::hears_terminals(app.handle().clone());
            // The person's forge sign-ins, for the window's own forge calls (#1816).
            forgeaccounts::hand_over_sign_ins();
            // And the window is told when a forge ends one of them (#729).
            forgeaccounts::tell_the_window_when_a_sign_in_ends(app.handle());
            // And each browser sign-in is renewed before it ends, without a prompt (one login).
            forgeaccounts::keep_sign_ins_renewed();
            // The engine's first download is shown as it goes (#2207).
            {
                let window = app.handle().clone();
                enginedownload::telling_the_window(Box::new(move || {
                    let _ = window.emit(enginedownload::ENGINE_DOWNLOAD, ());
                }));
            }
            // A browser refused for the engine's sandbox raises its Notice (#2835).
            {
                let window = app.handle().clone();
                enginesandbox::telling(Box::new(move |machine| {
                    let _ = window.emit(enginesandbox::ENGINE_SANDBOX_NEEDED, machine);
                }));
            }
            // A pool that began minting without asking raises its Notice (#4442).
            {
                let window = app.handle().clone();
                purlis_core::pools::telling_of_minting(Box::new(move || {
                    let _ = window.emit(clusterpools::POOL_MINTS_WITHOUT_ASKING, ());
                }));
            }
            // Every view of a pool says what its runner found of the network policies.
            {
                let window = app.handle().clone();
                purlis_core::networktry::telling(Box::new(move || {
                    let _ = window.emit(clusterpools::POOL_NETWORK_CHECKED, ());
                }));
            }
            // A pool's pin found changed, or holding again, raises or puts away its Notice
            // (#6270).
            {
                let window = app.handle().clone();
                purlis_core::poolsetup::pinchange::telling(Box::new(move || {
                    let _ = window.emit(dockerpools::POOL_PIN_CHANGED, ());
                }));
            }
            // A pool's runner found with no room, or with room again, raises or puts away its
            // Notice (#10752).
            {
                let window = app.handle().clone();
                purlis_core::poolroom::telling(Box::new(move || {
                    let _ = window.emit(dockerpools::POOL_NO_ROOM, ());
                    // A low disk has no Notice beside this one (#10756).
                    let _ = window.emit(dockerpools::POOL_DISK, ());
                }));
            }
            // A pool's disk looked at anew moves its page, its row and a low disk's Notice (#10756).
            #[cfg(unix)]
            {
                let window = app.handle().clone();
                purlis_core::pooldisk::telling(Box::new(move || {
                    let _ = window.emit(dockerpools::POOL_DISK, ());
                }));
            }
            // A runner that took another's place names the profiles to sign in again, and a sign-in
            // or a carry puts its Notice away (#10174).
            {
                let window = app.handle().clone();
                purlis_core::runners::telling_of_sign_ins(Box::new(move || {
                    let _ = window.emit(dockerpools::POOL_SIGN_INS_WANTED, ());
                }));
            }
            // A paired phone's new key raises its Notice, and a press on it puts it away.
            {
                let window = app.handle().clone();
                phones::telling_of_changes(Box::new(move || {
                    let _ = window.emit(phones::PHONES_CHANGED, ());
                }));
            }
            // A pool that gained its proof is no longer said to wait for a first chat in a Pools
            // already open (#9952).
            #[cfg(unix)]
            {
                let window = app.handle().clone();
                purlis_core::poolsetup::telling_of_tried(Box::new(move || {
                    let _ = window.emit(poolsetuptab::POOL_TRIED, ());
                }));
            }
            // A finish leans on that lock, and is refused without it.
            app.manage(vaultswaiting::VaultsWaiting::of(
                waiting,
                holds_the_config_home,
            ));
            // How this launch stands with the session bus, for the window's notice
            // (`portal.rs`): nothing to say on one that has it.
            let session_bus = portal::SessionBus::of(
                std::env::var(portal::SESSION_BUS).ok().as_deref(),
                purlis_core::envvar::var(portal::SESSION_BUS_KEPT).as_deref(),
                std::env::var_os("XDG_RUNTIME_DIR")
                    .map(PathBuf::from)
                    .as_deref(),
            );
            session_bus.say();
            app.manage(session_bus);
            #[cfg(target_os = "linux")]
            portal::listen_again(app.handle());
            // **The window, built here rather than by Tauri from the config, so it can be
            // handed the operator's layout and theme as it is created** (`windowprefs.rs`). Its
            // entry in `tauri.conf.json` says `"create": false` and is still the one source of
            // its size, title and title bar; this adds the initialization script, and the
            // native appearance and colour of the theme its first frame draws
            // (`nativewindow.rs`), and nothing else. First in `setup`, which is exactly where
            // Tauri would have built it.
            // Started by its login item, purlis starts in the background: no window shown until
            // the person opens it from the tray (FD-17).
            let in_the_background = std::env::args().any(|arg| arg == lifecycle::IN_THE_BACKGROUND);
            let mut main = app
                .config()
                .app
                .windows
                .iter()
                .find(|window| window.label == lifecycle::WINDOW)
                .cloned()
                .ok_or("tauri.conf.json declares no main window")?;
            // The default size, or the screen's usable size where that is smaller (`screenfit.rs`).
            screenfit::fit_to_the_screen(app.handle(), &mut main, None);
            if in_the_background {
                main.visible = false;
            }
            let config_root = purlis_core::machine::config_root();
            // The working directory, resolved ONCE (`planes::at_launch` below takes this
            // answer): the plane it names is the one the window opens on, and its theme levels
            // are what the first frame draws (#2602).
            let cwd = std::env::current_dir();
            let launch_root = planes::launch_root(&cwd);
            let created = windowprefs::at_creation(
                config_root.as_deref(),
                windowprefs::CreatedOn::main(
                    config_root.as_deref(),
                    launch_root.as_ref().and_then(|root| root.as_deref().ok()),
                )
                .as_ref(),
            );
            nativewindow::dressed(
                tauri::WebviewWindowBuilder::from_config(app.handle(), &main)?,
                created.native,
                created.follows_system,
            )
            .initialization_script(created.script)
            .on_new_window(navguard::no_new_window)
            .build()?;
            reached("the window is built");
            // What the crash handler kept of a native crash, sent now that the app is up, on a
            // thread of its own (#5691).
            let watch = format!("the crash handler: {}", nativecrash::state());
            tracing::info!("{watch}");
            reached(&watch);
            nativecrash::report_waiting(|| reached("the native crashes that waited are reported"));
            #[cfg(feature = "e2e")]
            nativecrash::crash_if_asked();
            // Where a panic is kept, now that the app can be told where its logs belong. An app
            // with no log directory still has standard error, which is all it had before.
            // Tauri's folder for this identifier, or the purlis one rename-local moved it to.
            if let Some(logs) = purlis_core::applog::log_dir_for(&app.config().identifier) {
                panics::keep_in(&logs);
            }
            panics::send_waiting();
            app.manage(Quitting::default());
            // The device's RAM class, read from the operating system when the app starts (ADR
            // 0082 §3), on a thread of its own: the read runs a process.
            app.state::<diagnostics::Device>().begin_reading();
            // What a quit does, read at each one: to the background while something keeps the
            // session host running (FD-17).
            #[cfg(unix)]
            app.manage(lifecycle::Lifetime::new(loginitems::kept_for));
            #[cfg(not(unix))]
            app.manage(lifecycle::Lifetime::new(|| None));
            app.manage(updates::Installed::default());
            app.manage(skillset::SetUpdateUndos::default());
            // The extension executor (ADR 0041 stage 2). Managed for the table of
            // programs it is running, which `Exit` below empties. It starts the app's own
            // built-in extensions, found here in its resources and nowhere else
            // (charter-app#339).
            let built_in = extensions::find_built_in(app.path().resource_dir().ok());
            extensions::keep_built_in(built_in.clone());
            // The executor events are delivered with, and the notes they left
            // (charter-app#343): the built-ins hear what they declare, as any extension does.
            app.manage(heard::Heard::with_built_in(built_in.clone()));
            app.manage(views::Views::with_built_in(built_in));
            app.manage(changes::Busy::default());
            // The folders each window's explorer has expanded, watched so an agent's new file
            // reaches the tree (FM-1).
            // A window's folders not watched now are said to it too when another window
            // closing, or a retry of a folder the platform would not watch, changes them (#1160).
            app.manage(filewatch::FileWatch::new(
                {
                    let app = app.handle().clone();
                    std::sync::Arc::new(move |window: &str, folders| {
                        let _ = app.emit_to(
                            window,
                            filewatch::CHANGED,
                            filewatch::FilesChanged { folders },
                        );
                    })
                },
                {
                    let app = app.handle().clone();
                    std::sync::Arc::new(move |window: &str, list: filewatch::FilesUnwatched| {
                        let _ = app.emit_to(window, filewatch::UNWATCHED, list);
                    })
                },
            ));
            // Each window's ⌘P session: the branches it has listed while the palette is up (FM-7).
            app.manage(findfiles::FileFinder::default());
            // The branches each window shows the changes of, listened to whole so an agent's
            // first write anywhere in one moves its markers (FM-4).
            app.manage(
                branchwatch::BranchWatch::new(
                    {
                        let app = app.handle().clone();
                        std::sync::Arc::new(move |window: &str, branches: Vec<_>| {
                            // The one watch per repo tells the measure workers too: no second
                            // recursive watch (D2, R-252, C27).
                            measure::branches_moved(&branches);
                            let _ = app.emit_to(
                                window,
                                branchwatch::CHANGED,
                                branchwatch::BranchChanged { branches },
                            );
                        })
                    },
                    reader(),
                )
                .telling_skills({
                    let app = app.handle().clone();
                    std::sync::Arc::new(move |window: &str, branches| {
                        let _ = app.emit_to(
                            window,
                            branchwatch::SKILLS_MOVED,
                            branchwatch::BranchChanged { branches },
                        );
                    })
                }),
            );
            // The clones whose save standing is shared ask the same watch to listen to their
            // working trees (FD-11), so an idle clone's standing costs no `git status`.
            {
                let app = app.handle().clone();
                purlis_core::standings::watch_with(std::sync::Arc::new(move |wanted| {
                    if let Some(watch) = app.try_state::<branchwatch::BranchWatch>() {
                        watch.want(wanted);
                    }
                }));
            }
            // Each window's ⌘⇧F searches, one per Search tab, and how their hits reach the
            // window that asked (FM-8).
            app.manage(std::sync::Arc::new(searchfiles::FileSearches::default()));
            app.manage(searchfiles::SearchTeller({
                let app = app.handle().clone();
                std::sync::Arc::new(move |window: &str, batch| {
                    let _ = app.emit_to(window, searchfiles::HEARD, batch);
                })
            }));
            // What each window is holding, and which of its projects it has in front. Empty
            // until a window says, and an empty answer means "not looking", so a notification
            // is sent rather than suppressed.
            app.manage(Showing::default());
            // Which windows hold a project's Repos view open (V2.5, R-305).
            app.manage(reposevents::Viewers::default());
            app.manage(tabwindows::Places::default());
            // The clipboard a vault's Copy writes to, and what it wrote, for the clear a minute
            // later and the one at exit.
            app.manage(vaults::SystemClipboard::default());
            app.manage(std::sync::Arc::new(vaults::Setups::default()));

            // Which `charter` a hook runs. Without one, nothing is armed and every chat
            // reads `unknown` — never a hook pointed at a path that is not there. It is a
            // property of this build and not of a project, so every plane arms with it.
            let binary = charter_binary();
            if binary.is_none() {
                tracing::warn!(
                    "purlis: no `purlis` binary beside the app, so no chat can report its \
                     state; every one will show as unknown"
                );
            }
            let plugin = bundled_plugin(app.handle());
            if plugin.is_none() {
                tracing::warn!(
                    "purlis: no plugin in the app's resources, so a Claude Code chat is started \
                     without purlis's hooks, guard or skills; every one will show as unknown"
                );
            }
            // What a shell tab finds first on its `PATH` (ADR 0062), written at every launch so
            // each shim runs THIS build's `charter`. None without a `charter` for them to run.
            let shims = binary
                .as_deref()
                .and_then(|binary| shell_tab_shims(app.handle(), binary));
            // The git hooks every harness chat commits through (SQ-16), written at every launch
            // for the same reason as the shims.
            let git_hooks = binary
                .as_deref()
                .and_then(|binary| chat_git_hooks(app.handle(), binary));
            // The copy `charter plugin install` made for chats started outside the app, brought
            // up to date with this build (#449). Off the main thread: it reads and writes a few
            // files, and nothing on screen waits for it.
            if let (Some(binary), Some(plugin)) = (binary.clone(), plugin.clone()) {
                refresh_installed_plugin(binary, plugin);
            }
            // The folders of links to the plane's skills no running chat uses any more (SK-24),
            // removed off the main thread: one a chat still running in the session host uses
            // is kept, and nothing waits for it.
            purlis_core::skills::tidy_here_later(std::time::Duration::ZERO);
            // A dispatch that needs the person: the window shows it as a Notice on the asking
            // chat's tab (#1437).
            dispatchgrants::telling({
                let window = app.handle().clone();
                std::sync::Arc::new(move |needed: dispatchgrants::DispatchPending| {
                    windows::emit_for_plane(
                        &window,
                        &needed.plane.clone(),
                        dispatchgrants::NEEDED,
                        &needed,
                    );
                    asknotify::poke(&window, &needed.plane);
                })
            });
            // What waits of a project's dispatch grants moved: the window reads it again, at
            // its own level and on each chat's tab that asks about one of them (#1506).
            dispatchgrants::telling_arrival({
                let window = app.handle().clone();
                std::sync::Arc::new(move |moved: dispatchgrants::DispatchArrivalMoved| {
                    windows::emit_for_plane(
                        &window,
                        &moved.plane.clone(),
                        dispatchgrants::ARRIVAL,
                        &moved,
                    );
                })
            });
            // A dispatch refused while nobody was there: the window lists it in the title
            // bar's needs-you list (#1507).
            dispatchaway::telling({
                let window = app.handle().clone();
                std::sync::Arc::new(move |changed: dispatchaway::AwayRefusals| {
                    windows::emit_for_plane(
                        &window,
                        &changed.plane.clone(),
                        dispatchaway::CHANGED,
                        &changed,
                    );
                })
            });
            // Each chat of a launch as it starts behind the window, or does not: the window
            // makes the tab it drew as restoring the chat (`restoring.rs`).
            restoring::telling({
                let window = app.handle().clone();
                std::sync::Arc::new(move |moved: restoring::Moved| {
                    restoring::said_for_the_bench(&moved, STARTED.elapsed());
                    // The id the registry minted for that root, never one spelt here.
                    let Some(plane) = window
                        .state::<Planes>()
                        .open_now()
                        .into_iter()
                        .find(|plane| plane.root() == moved.root)
                    else {
                        return;
                    };
                    windows::emit_for_plane(
                        &window,
                        &plane.clone(),
                        restoring::RESTORED,
                        restoring::ChatRestored {
                            plane,
                            number: moved.number,
                            session: moved.session,
                            left: u32::try_from(moved.left).unwrap_or(u32::MAX),
                        },
                    );
                })
            });
            // What sends a system notification for an ask (#1694): managed before any plane is
            // opened, since the first chat to move may bring one.
            app.manage(asknotify::Notifier::start(app.handle()));
            // Pool setup's wait for an admin (#4496): checked again now and then, raising its one
            // ask once the cluster is ready.
            poolsetuptab::recheck_now_and_then(app.handle());
            // What a project's chats tell its window, sent as one event about every 100 ms
            // rather than one each (#4746): managed before any plane is opened, as the
            // notifier is, since the first chat to move tells the window.
            let batches =
                chatevents::Batches::start(chatevents::interval(purlis_core::envvar::var), {
                    let window = app.handle().clone();
                    move |batch: chatevents::ChatEvents| {
                        windows::emit_for_plane(
                            &window,
                            &batch.plane.clone(),
                            chatevents::EVENT,
                            &batch,
                        );
                    }
                });
            app.manage(batches.clone());
            // The merge watches (C2): one per forge account, on the one clock every project's
            // sweeper waits on, hidden until a window says what it shows. Each answer is heard
            // by what a changed list makes due (C3.1), which hands each project's sweeper its
            // merges and asks the forge for its fresh runs.
            let app_clock: std::sync::Arc<dyn purlis_core::forge::budget::Time> =
                std::sync::Arc::new(purlis_core::forge::budget::SystemClock::new());
            let merges_seen = mergeseen::MergesSeen::for_the_app(
                std::sync::Arc::clone(&app_clock),
                purlis_core::sweep::Limits::default(),
            );
            // Each repo the watch reads also fills the item cache the Work view reads (W3a).
            let hears = match workcache::Fill::for_the_app(std::sync::Arc::clone(&app_clock)) {
                Some(fill) => fill.after(merges_seen.hears()),
                None => merges_seen.hears(),
            };
            let merge_watches =
                mergewatch::MergeWatches::for_the_app(std::sync::Arc::clone(&app_clock), hears);
            merges_seen.attach(&merge_watches);
            mergewatch::hold_for_the_app(&merge_watches);
            app.manage(sweeper::AppClock(std::sync::Arc::clone(&app_clock)));
            app.manage(std::sync::Arc::clone(&merge_watches));
            // The registry is managed BEFORE a plane is opened, because opening one starts
            // programs, and a program that dies at once tells the board, which tells the
            // window, which asks this registry what the chat is called.
            app.manage(where_chats_run(
                app,
                Planes::telling(
                    {
                        let window = app.handle().clone();
                        std::sync::Arc::new(move |moved: Moved| told(&window, moved))
                    },
                    Shipped {
                        binary,
                        plugin,
                        shims,
                        git_hooks,
                    },
                    // Resolved once, here, like the plane: it is an environment ladder, and a
                    // second reader of it is a second answer to where this machine's store is.
                    purlis_core::machine::config_root(),
                )
                // A project's chats start behind the window, a few at a time (`restoring.rs`).
                .restoring_behind_the_window()
                // Its reopen record is written behind the window (#1949).
                .recording_behind_the_window()
                // The host's event log (FD-9): one event per hook call, from every project.
                .recording_events(events())
                // This machine's network record (#1662): every block and Allow, for the
                // Network page, a chat's Network view and the doctor.
                .recording_network(purlis_core::sandboxblock::record::Record::here())
                // Where each workspace runs its chats on this machine (#2679).
                .keeping_pools_in(purlis_core::machine::config_root())
                // A chat a handoff opened goes to the window, which files it on its workspace's
                // strip without taking the front (`handoff::Arrived`).
                .telling_arrivals({
                    let window = app.handle().clone();
                    std::sync::Arc::new(move |arrived: handoff::Arrived| {
                        windows::emit_for_plane(
                            &window,
                            &arrived.plane.clone(),
                            handoff::ARRIVED,
                            &arrived,
                        );
                    })
                })
                // A chat's permission prompt, held on its hook: the window lists it in needs-you
                // and answers it there (HP-6).
                .telling_asks({
                    let window = app.handle().clone();
                    std::sync::Arc::new(move |told: asking::Asking| {
                        windows::emit_for_plane(&window, &told.plane.clone(), asking::EVENT, &told);
                        asknotify::poke(&window, &told.plane);
                    })
                })
                // A harness started by hand in a shell tab: the window draws a banner on that
                // tab, offering to open it as a chat (ADR 0062).
                .telling_by_hand({
                    let window = app.handle().clone();
                    std::sync::Arc::new(move |told: hooks::ByHand| {
                        windows::emit_for_plane(
                            &window,
                            &told.plane.clone(),
                            hooks::BY_HAND,
                            &told,
                        );
                    })
                })
                // A file a chat's tool touched, confined to its folder: the window marks it in
                // the tree for a few seconds (FM-6). In memory only (D-86a).
                .telling_touches({
                    let batches = batches.clone();
                    std::sync::Arc::new(move |told: hooks::ChatTouching| {
                        batches.tell(chatevents::ChatEvent::Touching(told));
                    })
                })
                // What a working chat is doing, each time its one line changes: the window
                // says it under the chat's name (#1493). In memory only.
                .telling_doings({
                    let batches = batches.clone();
                    std::sync::Arc::new(move |told: doing::ChatDoing| {
                        batches.tell(chatevents::ChatEvent::Doing(told));
                    })
                })
                // Each chat's Stuck? and work left behind, as either changes (#6014). In memory
                // only.
                .telling_noticed({
                    let batches = batches.clone();
                    std::sync::Arc::new(move |told: stuck::ChatNoticed| {
                        batches.tell(chatevents::ChatEvent::Noticed(Box::new(told)));
                    })
                })
                // Each chat's router extension is asked with the app's one executor (SK-15b),
                // so quitting stops what it asked too.
                .asking_routers_with(app.state::<views::Views>().executor())
                // The skill run open in a chat, each time it opens, counts a call or ends:
                // the chip on the chat's tab (SK-3). In memory only.
                .telling_skill_runs({
                    let batches = batches.clone();
                    std::sync::Arc::new(move |told: skillrun::ChatSkillRun| {
                        batches.tell(chatevents::ChatEvent::SkillRun(told));
                    })
                })
                // A chat's latest prompt changed whether it fell back: its tab and the studio
                // read it again (#4445). Not `plane-changed`: nothing moved on disk.
                .telling_prompt_routing({
                    let window = app.handle().clone();
                    std::sync::Arc::new(move |told: useskill::ChatPromptRouting| {
                        windows::emit_for_plane(
                            &window,
                            &told.plane.clone(),
                            useskill::PROMPT_ROUTING,
                            &told,
                        );
                    })
                })
                // A sandbox block a chat's hook found: the window shows it as a Notice on the
                // chat's tab, with Report for one of purlis's own (#1338).
                .telling_blocks({
                    let window = app.handle().clone();
                    std::sync::Arc::new(move |told: hooks::ChatBlocked| {
                        windows::emit_for_plane(
                            &window,
                            &told.plane.clone(),
                            hooks::SANDBOX_BLOCKED,
                            &told,
                        );
                        asknotify::poke(&window, &told.plane);
                    })
                })
                // How many hosts a chat's proxy refused past the ones it names: its host
                // Notice says so (#1353).
                // A sandboxed Claude Code chat whose project settings changed so that it no
                // longer loads them: the window restarts it at once (ADR 0067 as amended
                // 2026-10-16).
                // Each chat move's stage (#2048): the window drives the switch at its pause.
                .telling_moves({
                    let window = app.handle().clone();
                    std::sync::Arc::new(move |plane: PlaneId, told: chatmoves::ChatMove| {
                        let told = chatmoves::MoveTold {
                            plane: plane.clone(),
                            moving: told,
                        };
                        windows::emit_for_plane(&window, &plane, chatmoves::EVENT, &told);
                    })
                })
                .telling_project_settings({
                    let window = app.handle().clone();
                    std::sync::Arc::new(move |told: projectsettings::Rescreened| {
                        windows::emit_for_plane(
                            &window,
                            &told.plane.clone(),
                            projectsettings::EVENT,
                            &told,
                        );
                    })
                })
                .telling_refused_more({
                    let window = app.handle().clone();
                    std::sync::Arc::new(move |told: hooks::RefusedMore| {
                        windows::emit_for_plane(
                            &window,
                            &told.plane.clone(),
                            hooks::SANDBOX_REFUSED_MORE,
                            &told,
                        );
                    })
                })
                // A vault a chat was refused for its persona: the window shows the ways
                // forward as a Notice on the chat's tab (#1430), and it is an ask in the
                // Inbox (#5160), so a notification may say it.
                .telling_vault_refusals({
                    let window = app.handle().clone();
                    std::sync::Arc::new(move |told: vaultroute::VaultRefused| {
                        windows::emit_for_plane(
                            &window,
                            &told.plane.clone(),
                            vaultroute::REFUSED,
                            &told,
                        );
                        asknotify::poke(&window, &told.plane);
                    })
                })
                // A project's Run grants the core moved: the Allowed list reads again (#5800).
                .telling_run_grants_moved({
                    let window = app.handle().clone();
                    std::sync::Arc::new(move |told: sandboxing::RunGrantsMoved| {
                        windows::emit_for_plane(
                            &window,
                            &told.plane.clone(),
                            sandboxing::RUN_GRANTS_MOVED,
                            &told,
                        );
                    })
                })
                // An Ask about a chat's browser that ended with the browser: the Inbox keeps
                // it as an Update (#2015).
                .telling_browser_asks_ended({
                    let window = app.handle().clone();
                    std::sync::Arc::new(move |told: browserneedsyou::AskEnded| {
                        windows::emit_for_plane(
                            &window,
                            &told.plane.clone(),
                            browserneedsyou::ENDED,
                            &told,
                        );
                    })
                })
                // A chat whose browsers ended because the person narrowed its reach: the
                // window says so on its tab (#2013).
                .telling_browsers_ended({
                    let window = app.handle().clone();
                    std::sync::Arc::new(move |told: chatbrowsers::BrowsersEnded| {
                        windows::emit_for_plane(
                            &window,
                            &told.plane.clone(),
                            chatbrowsers::ENDED,
                            &told,
                        );
                    })
                })
                // A project whose chats' browsers came or went: the window draws them under
                // their chats and on their tabs (#2024).
                .telling_browsers_listed({
                    let window = app.handle().clone();
                    std::sync::Arc::new(move |plane: crate::planes::PlaneId| {
                        windows::emit_for_plane(
                            &window,
                            &plane.clone(),
                            chatbrowsers::LISTED,
                            chatbrowsers::BrowsersListed { plane },
                        );
                    })
                })
                // A chat's browser timeline moved: a tab of it reads it again (#2017).
                .telling_browser_timelines({
                    let window = app.handle().clone();
                    std::sync::Arc::new(move |plane: crate::planes::PlaneId, chat: String| {
                        windows::emit_for_plane(
                            &window,
                            &plane.clone(),
                            chatbrowsers::TIMELINE_MOVED,
                            chatbrowsers::TimelineMoved { plane, chat },
                        );
                    })
                })
                // A persona's MCP server that could not start after its second try: the
                // window says so on the chat's tab, with Retry (qw381).
                .telling_mcp_failures({
                    let window = app.handle().clone();
                    std::sync::Arc::new(move |told: mcpfailed::McpFailed| {
                        windows::emit_for_plane(
                            &window,
                            &told.plane.clone(),
                            mcpfailed::FAILED,
                            &told,
                        );
                    })
                })
                // What a pane sent its chat that was refused: the window says so on its pane
                // (#4734).
                .telling_input_refused({
                    let window = app.handle().clone();
                    std::sync::Arc::new(move |told: inputlanes::InputRefused| {
                        windows::emit_for_plane(
                            &window,
                            &told.plane.clone(),
                            inputlanes::REFUSED,
                            &told,
                        );
                    })
                })
                // A hibernated chat whose unsent text changed: its pane reads it again (SC-4d,
                // #7633).
                .telling_hibernation_changes({
                    let window = app.handle().clone();
                    std::sync::Arc::new(move |told: hibernation::Changed| {
                        windows::emit_for_plane(
                            &window,
                            &told.plane.clone(),
                            hibernation::CHANGED,
                            &told,
                        );
                    })
                })
                // A chat whose program ended with its session host: the window says so on its
                // pane, with Resume (#2007).
                .telling_lost_chats({
                    let window = app.handle().clone();
                    std::sync::Arc::new(move |told: hostlost::LostChat| {
                        windows::emit_for_plane(
                            &window,
                            &told.plane.clone(),
                            hostlost::LOST,
                            &told,
                        );
                    })
                })
                // A runner's chats while its link is down: the window says "Reconnecting" over
                // each one's screen until it is back (#2496).
                .telling_reconnecting({
                    let window = app.handle().clone();
                    std::sync::Arc::new(move |told: reconnecting::ChatsReconnecting| {
                        windows::emit_for_plane(
                            &window,
                            &told.plane.clone(),
                            reconnecting::EVENT,
                            &told,
                        );
                    })
                })
                // Each project's whole list of prerequisites, to every window: a project not in
                // front shows a dot on its tab, and an answer in one window closes the modal in
                // each (ADR 0130 §2, §8).
                .telling_prerequisites(prerequisites::to_every_window(app.handle().clone()))
                // The first times, and the setup steps that are blocked, for Usage data (#10706,
                // #10710): kept and sent off this thread, and only after the person's yes.
                .telling_usage_data({
                    let told = usagedata::teller();
                    purlis_core::usagedata::telling_of_blocked_steps(std::sync::Arc::clone(&told));
                    told
                })
                // A task's fresh runner kept since its work is not all here: the window's Notice
                // offers Fetch again and Discard (#4569).
                .telling_fresh_kept({
                    let window = app.handle().clone();
                    std::sync::Arc::new(move |told: freshkept::FreshRunnersKept| {
                        windows::emit_for_plane(
                            &window,
                            &told.plane.clone(),
                            freshkept::EVENT,
                            &told,
                        );
                    })
                })
                // Each project put back, as it finishes opening: ready with how many of its
                // chats came back, or failed with why (#5322).
                .telling_project_ready({
                    let window = app.handle().clone();
                    std::sync::Arc::new(move |told: projectready::ProjectReady| {
                        windows::emit_for_plane(
                            &window,
                            &told.plane.clone(),
                            projectready::EVENT,
                            &told,
                        );
                    })
                })
                // Each step of a smart close: the window draws the tab wrapping up, and closes it
                // when its record lands (ADR 0064).
                .telling_smart_close({
                    let window = app.handle().clone();
                    std::sync::Arc::new(move |step: smartclose::SmartClosing| {
                        windows::emit_for_plane(
                            &window,
                            &step.plane.clone(),
                            smartclose::EVENT,
                            &step,
                        );
                    })
                })
                // Each step of a stop: the window says the chat is stopping, and takes its tab
                // away when it has ended (#1448).
                .telling_stops({
                    let window = app.handle().clone();
                    std::sync::Arc::new(move |step: stopping::ChatStop| {
                        windows::emit_for_plane(
                            &window,
                            &step.plane.clone(),
                            stopping::EVENT,
                            &step,
                        );
                    })
                })
                // Each line of a dispatch as the app records it: an open Activity tab adds
                // it without reading the records again (#1495). To the window holding the
                // project only: a line carries what a chat said.
                // A task's question closed or off its route, in the Inbox (#4556, #4557).
                // So is a merge to check (#9463). Every window of the project reads its Inbox again
                // once it is kept (#9491).
                .telling_question_updates(dispatched::telling_windows(
                    app.handle().clone(),
                    dispatched::keep_update,
                ))
                .asking_whether_updates_are_kept(std::sync::Arc::new(dispatched::can_keep_update))
                // The requests in a merge queue, kept on this machine, and those the forge no
                // longer says of: the window's Notice offers Stop waiting (#9491).
                .keeping_queued_merges(purlis_core::mergequeued::Store::here())
                // The asks to let a chat push a branch, kept on this machine (#10507).
                .keeping_push_asks(purlis_core::pushasks::Store::here())
                // The rules made from the person's answers (#9922 review).
                .keeping_ask_rules(purlis_core::askrules::Store::here())
                .telling_queue_unread({
                    let window = app.handle().clone();
                    std::sync::Arc::new(move |told: mergeholds::QueuedMergesUnread| {
                        windows::emit_for_plane(
                            &window,
                            &told.plane.clone(),
                            mergeholds::QUEUE_UNREAD,
                            &told,
                        );
                    })
                })
                // A task gone quiet, on its tab (#1981).
                .telling_task_quiet({
                    let window = app.handle().clone();
                    std::sync::Arc::new(move |told: silence::TaskQuiet| {
                        windows::emit_for_plane(
                            &window,
                            &told.plane.clone(),
                            silence::EVENT,
                            &told,
                        );
                    })
                })
                // Each project held reads its folders on a sweeper of its own (V2.3), and what
                // moves in its Repos view follows to the windows holding the view (V2.5); its
                // listings tell the merge watches, and its fresh sweeps answer from them (C2).
                .telling_sweeper(sweeper::every_held_project(
                    app_clock,
                    {
                        let window = app.handle().clone();
                        std::sync::Arc::new(
                            move |plane: &PlaneId,
                                  event: &purlis_core::reposmodel::changed::ReposModelChanged,
                                  acts: &[reposevents::Acted]| {
                                windows::emit_repos_model_changed(&window, plane, event, acts);
                            },
                        )
                    },
                    merge_watches,
                    merges_seen,
                ))
                .telling_activity({
                    let window = app.handle().clone();
                    std::sync::Arc::new(move |heard: activity::ActivityHeard| {
                        activity::to_its_window(&window, &heard);
                    })
                })
                // The plane moved on disk — a todo closed in a terminal, a workspace another
                // chat made — and the window reads it again (charter-app#264).
                .telling_changes({
                    let window = app.handle().clone();
                    std::sync::Arc::new(move |plane: PlaneId, changes: planewatch::What| {
                        // And each page subscribed to what it moved is pushed anew (#5970).
                        artifacts::live::moved(&window, &plane, changes.as_deref());
                        windows::emit_for_plane(
                            &window,
                            &plane,
                            planewatch::CHANGED,
                            &planewatch::PlaneChanged::of(plane.clone(), changes),
                        );
                    })
                })
                // A plane let go of: the watch stops listening to its clones (FD-11).
                .telling_released({
                    let app = app.handle().clone();
                    std::sync::Arc::new(move |root: &std::path::Path| {
                        if let Some(watch) = app.try_state::<branchwatch::BranchWatch>() {
                            watch.let_go_of_plane(root);
                        }
                        // Nor its theme folders, for any window (#2324).
                        themewatch::let_go_of_plane(root);
                    })
                })
                // A plane closed, by whoever asked: every window drawing it takes its tab out,
                // so none goes on drawing a project the core no longer holds (#1242).
                .telling_closed({
                    let window = app.handle().clone();
                    std::sync::Arc::new(move |plane: &PlaneId| {
                        windows::emit_for_plane(
                            &window,
                            plane,
                            planes::CLOSED,
                            planes::PlaneClosed {
                                plane: plane.clone(),
                            },
                        );
                        // And its tab windows close with it, their tabs kept (#4768).
                        tabwindows::project_closed(&window, plane);
                    })
                })
                // Auto-save saved a plane: the extensions that hear it are told, as after the
                // Save button (charter-app#343).
                .telling_saves({
                    let app = app.handle().clone();
                    std::sync::Arc::new(move |plane: PlaneId, root: std::path::PathBuf| {
                        app.state::<heard::Heard>().tell(
                            &app,
                            plane,
                            root,
                            purlis_core::extension::events::Event::PlaneSaved,
                        );
                    })
                }),
            ));
            // **The gate of automatic hibernation** (SC-4g, #7636): it reads that class's hot
            // target, and nothing while the class is not known, on a thread of its own.
            {
                let handle = app.handle().clone();
                let gate = app.state::<planes::Planes>().gate().clone();
                // The class read, from `Reading` to `Known`: the gate reads its target now. Told
                // before the target is, so a read that ends in between is not missed.
                let poked = std::sync::Arc::downgrade(&gate);
                app.state::<diagnostics::Device>()
                    .telling_known(std::sync::Arc::new(move || {
                        if let Some(gate) = poked.upgrade() {
                            gate.poke();
                        }
                    }));
                gate.reads_its_target(std::sync::Arc::new(move || {
                    match handle.state::<diagnostics::Device>().class() {
                        diagnostics::DeviceClass::Known { hot_target, .. } => Some(hot_target),
                        diagnostics::DeviceClass::Reading | diagnostics::DeviceClass::NotKnown => {
                            None
                        }
                    }
                }));
                if let Err(why) = gate.start() {
                    tracing::warn!(
                        "purlis: the gate of automatic hibernation did not start ({why}): \
                         no chat is hibernated by itself"
                    );
                }
            }

            // The working directory, resolved ONCE, to decide which plane the first window
            // opens. Everything after this names its plane; nothing asks the working
            // directory again. A launch that finds no plane leaves the app holding none,
            // which is a state and not a failure.
            let launch = planes::at_launch(&app.state::<Planes>(), cwd, launch_root);
            // Whether this launch puts the last quit's window set back. Read from THIS
            // process's arguments, once: a second launch's `--no-restore` would be about a
            // restore that happened hours ago, so the single-instance closure never reaches
            // this. After `at_launch`, which is what learns whether this launch follows a
            // restart to update — and that one always restores (charter-app#251).
            app.manage(Restoring::after(
                std::env::args(),
                app.state::<Planes>().restarted_to_update(),
            ));
            app.manage(launch);
            reached("the record is back");
            // `charter stop --all` in a terminal is heard here (OV-1).
            killswitch::hear(app.handle());
            // The clock that holds tasks at work to a session's tokens and a task's time
            // (#1512).
            overlimit::keep_looking(app.handle().clone());
            // The disks its running tasks work on, told of when almost full (#9010).
            taskdisk::keep_looking(app.handle().clone());
            // Each pool's disk, for its page and the Notice of a low one (#10756).
            #[cfg(unix)]
            pooldisks::keep_looking(app.handle().clone());

            // Last, and never fatal. A tray is somewhere to put the window; the sessions
            // are the work. A desktop with no system tray at all — some Linux sessions, and
            // any headless one — must still get its chats back, so a tray that cannot be
            // built is reported and the app carries on without one. Quit still lives in the
            // menu, and closing the window still hides it.
            // The automatic half of updating: a timer that checks, never one that installs.
            // Off in a test build and a development build (`updates::watch` says why).
            updates::watch(app.handle());
            // A Docker pool's runner follows this version, side by side, after an update
            // (#2749): off where the updater is.
            poolfollow::watch(app.handle());
            // A project a runner would not hold again is marked in the Pools group (#2846):
            // the window is told each time those change.
            notheld::telling({
                let app = app.handle().clone();
                move || {
                    let _ = app.emit(notheld::EVENT, ());
                }
            });
            // This machine's sandbox policy, read again now and then (#1431): a policy that
            // lands is told to the window, which asks again which chats it leaves behind.
            sandboxing::watch_policy(app.handle().clone());
            // And what its pools name: a pool added from a terminal is told as one added here.
            sandboxing::watch_pools(app.handle().clone());

            match lifecycle::tray(app.handle()) {
                // Whether it shows: on Linux, only where the desktop watches for one (FD-17).
                Ok(()) => app
                    .state::<lifecycle::Lifetime>()
                    .tray_shown(lifecycle::a_tray_shows_here()),
                Err(why) => tracing::warn!(
                    "purlis: no tray icon ({why}); the window is reached from the dock"
                ),
            }
            if in_the_background {
                match app.state::<lifecycle::Lifetime>().quit_does() {
                    lifecycle::QuitDoes::ToTheBackground { kept_for } => {
                        lifecycle::to_the_background(app.handle(), kept_for);
                    }
                    // Its login item outlived what kept the host running, or no tray shows to
                    // stop it from: the window is shown, and the next quit says what it does.
                    lifecycle::QuitDoes::Exit | lifecycle::QuitDoes::StaysOpen { .. } => {
                        lifecycle::show(app.handle());
                    }
                }
            }
            Ok(())
        })
        .build(tauri_context!())
        .inspect(|_| {
            reached("built");
            // Past the part of a launch that has no window in it, so the thread watching for
            // a slow one has nothing left to say.
            let _ = built.send(());
        })
        .expect("error while building tauri application")
        // Tauri ends the process itself, which runs no destructor and waits for no thread, so
        // the sessions are ended here — otherwise their programs are left to the operating
        // system, and one that ignores a hangup outlives the app that started it.
        .run(|app, event| {
            mainwatch::command("run event", || run_event(app, event));
        });
}

/// What a window's focus, size and place changing make the app do. Heard on the main thread, done
/// on the thread of [`windowevents::Lane`]: the work takes the chats' and the planes' locks, and
/// the main thread never waits on a lock another thread holds (`windowevents`, H14).
#[derive(Clone, PartialEq, Eq, Hash)]
enum Heard {
    /// A window gained or lost the focus: a window focused is the person coming back to it, so the
    /// plane watches look at once for what macOS's file events are late with (#756), and shown
    /// or restored, or gone behind, a minimised window counts as nothing on screen (#4768).
    Focused(bool),
    /// Resized, minimised, restored or moved: where a tab window is kept, and whether each window
    /// is on screen looked at again (#4768).
    Placed,
}

fn heard_off_the_main_thread(window: &tauri::Window, heard: Heard) {
    use std::sync::OnceLock;
    static LANE: OnceLock<windowevents::Lane<(String, Heard), (tauri::Window, Heard)>> =
        OnceLock::new();
    let lane = LANE.get_or_init(|| {
        windowevents::Lane::new(
            "window events",
            |(window, heard): (tauri::Window, Heard)| match heard {
                Heard::Focused(focused) => {
                    planewatch::window_focused(window.app_handle(), focused);
                    // A window shown again after none was reads every watched repo now (R-214).
                    if let Some(watches) = mergewatch::app() {
                        watches.window_focused();
                    }
                    tabwindows::looked_at_again(&window);
                }
                Heard::Placed => {
                    tabwindows::looked_at_again(&window);
                    tabwindows::moved(&window);
                }
            },
        )
    });
    lane.post(
        (window.label().to_owned(), heard.clone()),
        (window.clone(), heard),
    );
}

/// What the app does as the event loop reports an event (named in a core stall as `run event`).
fn run_event(app: &tauri::AppHandle, event: tauri::RunEvent) {
    {
        // The dock icon, or a notification clicked, with every window hidden: the window
        // holding the project the latest notification was about comes back (#1694).
        #[cfg(target_os = "macos")]
        if let tauri::RunEvent::Reopen {
            has_visible_windows,
            ..
        } = event
        {
            asknotify::reopened(app, has_visible_windows);
        }
        // Before any window goes: a tab window closed by the quit is not closed by the
        // person, so its tabs stay where they were for the next launch (#4768).
        if let tauri::RunEvent::ExitRequested { api, code, .. } = &event {
            // Every window gone while something keeps the session host running goes to the
            // background, as the menu's Quit does; an exit with a code (Stop, a restart to
            // update or onto the session bus) always goes ahead (FD-17).
            if lifecycle::on_exit_requested(app, *code) {
                api.prevent_exit();
                return;
            }
            tabwindows::quitting(app);
        }
        if matches!(event, tauri::RunEvent::Exit) {
            // First, so a restart finds the lock free (`instance.rs`).
            instance::let_go_at_exit(app);
            // The last hour's answers, as a summary in the slow log (FS-M1a, #7893).
            purlis_core::slowlog::answers::at_exit();
            // An extension's program still answering is killed with its whole process
            // group, so that nothing an extension was asked to run outlives the window
            // that asked (`purlis_core::executor`).
            app.state::<views::Views>().stop_all();
            // No forge socket or CA outlives the app (ADR 0128 J).
            #[cfg(feature = "forge-wiring")]
            forgeroute::stop_all();
            app.state::<heard::Heard>().stop_all();
            // Every plane, not "the" plane: each one writes its own record into itself
            // and ends its own sessions. A failure is not worth refusing to exit over —
            // the next launch of that plane reads no record and starts empty.
            // Letting go of every plane also saves each one whose auto-save is on, and gives
            // its push a few seconds (`Planes::let_go_of_every_plane`, ADR 0051).
            app.state::<Planes>().let_go_of_all();
            // What was learned since the last write (#10390), and each mark a write failed of.
            purlis_core::secrets::seen::write_what_is_owed();
            purlis_core::secrets::seen::marks_are_written();
            // Then the session host, once every plane has written its record and ended its
            // chats, wherever they ran (#1998): it is told the window quits, and ends what is
            // left as it stops. A window that goes without this crashed, and the host keeps
            // its chats for the grace period (#2006).
            #[cfg(unix)]
            if let Some(host) = app.try_state::<sessionhost::SessionHost>() {
                host.end();
                // Nothing keeps the host running any more: it ends with the app from now
                // on, as before (FD-17). A Stop while something does leaves them, so the
                // host starts again at the next login.
                if loginitems::reasons().is_empty() {
                    host.forget_login_items();
                }
            }
            // Once no chat links over them: every SSH forward to a pool on another machine
            // ends now, with nothing left to the other machine to end (ADR 0123 §8, as
            // amended 2026-11-12).
            purlis_core::sshroute::forward::let_go_of_all();
            // A secret a vault's Copy put on the clipboard does not outlive the app: its
            // clear was waiting on a timer that ends here.
            app.state::<vaults::SystemClipboard>().clear_at_exit();
            // Last, once everything above has let go: the launch on the session bus the
            // operator asked for from the window's notice, if they did (`portal.rs`).
            if let Some(bus) = app.try_state::<portal::SessionBus>() {
                portal::restart_if_asked(&bus);
            }
        }
    }
}

#[cfg(test)]
mod tests;

/// The bounded reader every automatic read of a branch goes through (FM-4, D-88h): this binary,
/// started again as the reader. In a test, this test binary, run again picking
/// [`reader_child`](tests_reader::reader_child).
pub(crate) fn reader() -> purlis_core::files::Reader {
    #[cfg(test)]
    {
        purlis_core::files::Reader::new(
            std::env::current_exe().unwrap_or_default(),
            [
                "tests_reader::reader_child",
                "--exact",
                "--nocapture",
                "--test-threads=1",
                purlis_core::files::READ_ARG,
            ]
            .map(std::ffi::OsString::from),
        )
    }
    #[cfg(not(test))]
    {
        purlis_core::files::Reader::this_binary()
            .unwrap_or_else(|_| purlis_core::files::Reader::new(std::path::PathBuf::new(), []))
    }
}

#[cfg(test)]
mod tests_reader {
    /// The reader's child, in a run of this test binary that [`super::reader`] started: it
    /// answers the one question asked and exits. In any other run it does nothing.
    #[test]
    fn reader_child() {
        if let Some(code) = purlis_core::files::serve_if_asked() {
            std::process::exit(code);
        }
    }
}
