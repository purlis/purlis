// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The OS windows charter draws, and which of them a project's events go to (ADR 0033,
//! amended 2026-09-26; charter#126).
//!
//! **A window holds projects, and a project is held by one window.** The main window is the one
//! `tauri.conf.json` declares. Every other window is a *split window*: a project tab moved into
//! a window of its own, labelled `window-<n>`. Both run the same page, so a split window has
//! its own palette, its own `F2` listener and its own title bar, and it draws only the projects
//! it holds.
//!
//! What each window holds is [`Showing`]'s, and every question about window identity is asked
//! there: this module is the Tauri side of it. It makes and closes the windows, carries a
//! project from one to another, and sends a project's events to the window holding it and to
//! no other.
//!
//! The capabilities grant the same commands to every label [`is_charter_window`] accepts, and to
//! no other label (ADR 0052, amended 2026-09-26). A window's label is Tauri's, read from the
//! invoking window, so a page cannot claim to be another window.

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Runtime};

use crate::opener::WindowTabs;
use crate::planes::{Holding, PlaneId, Planes, Showing};

/// The window `tauri.conf.json` declares: the one a launch opens, the one the tray and the dock
/// bring back, and the one a closed split window hands its projects to.
pub const MAIN: &str = "main";

/// What every split window's label starts with.
pub const SPLIT_PREFIX: &str = "window-";

/// The split windows' labels as the capabilities grant them: `window-` and a digit. Every
/// label [`split_label`] makes matches it, and `ipc.rs` holds the two together against Tauri's
/// real access-control list. Read only by those tests: the capabilities are JSON.
#[cfg(test)]
pub const SPLIT_GLOB: &str = "window-[0-9]*";

/// The event a window is sent when projects are moved into it, or handed back by a split
/// window that closed: [`ProjectsArrived`].
pub const PROJECTS_ARRIVED: &str = "projects-arrived";

/// The event every window is sent when a window is made or goes away: the labels of the
/// windows there are now. A window reads it to know which others to hear from before a quit.
pub const WINDOWS_CHANGED: &str = "windows-changed";

/// The label of the `n`th split window this process made.
pub fn split_label(n: u32) -> String {
    format!("{SPLIT_PREFIX}{n}")
}

/// Whether `label` is one of charter's windows: the main window, or a split window.
///
/// **The same test as the capabilities' `window-[0-9]*`**, `window-` and then a digit, so the
/// windows charter treats as its own and the windows the access-control list grants are one
/// set (`ipc.rs` holds them together). charter only ever makes `window-<n>`; the page cannot
/// make a window at all.
pub fn is_charter_window(label: &str) -> bool {
    label == MAIN
        || label
            .strip_prefix(SPLIT_PREFIX)
            .is_some_and(|rest| rest.starts_with(|first: char| first.is_ascii_digit()))
}

/// The order windows are listed and remembered in: the main window, then the split windows by
/// number (so `window-2` before `window-10`), then anything else by name.
pub(crate) fn order_key(label: &str) -> (u8, u64, String) {
    if label == MAIN {
        return (0, 0, String::new());
    }
    match label
        .strip_prefix(SPLIT_PREFIX)
        .and_then(|n| n.parse::<u64>().ok())
    {
        Some(n) => (1, n, String::new()),
        None => (2, 0, label.to_owned()),
    }
}

/// Projects moved into a window, and the one it is to bring to the front — `None` when they go
/// in behind what it is showing, which is what a closed split window's projects do.
#[derive(Debug, Clone, Serialize)]
pub struct ProjectsArrived {
    pub planes: Vec<PlaneId>,
    pub front: Option<PlaneId>,
}

/// Sends `event` to `plane`'s window set ([`Showing::window_set`]): the window holding it and
/// each of its tab windows (#4768), **and to no other**.
///
/// A project no window has said it holds yet — one being opened, whose window has not drawn it
/// — is sent to every window, and each one's listener checks the plane as it always has. That
/// is the cheap direction: an event a window ignores costs a comparison, and one that no window
/// heard is a chat whose state nobody drew.
pub fn emit_for_plane<R: Runtime, S: Serialize + Clone>(
    app: &AppHandle<R>,
    plane: &PlaneId,
    event: &str,
    payload: S,
) {
    let set = app
        .try_state::<Showing>()
        .map(|showing| showing.window_set(plane))
        .unwrap_or_default();
    if set.is_empty() {
        let _ = app.emit(event, payload);
        return;
    }
    for label in set {
        let _ = app.emit_to(label.as_str(), event, payload.clone());
    }
}

/// **The Repos view's event** (V2.5, design §7.2): what moved in a project's model, sent by
/// [`emit_repos_model_changed`] alone. Named here and nowhere else in the app, and never in the
/// session host: folders are local only, so it never crosses the link (R-282, D9.4).
pub const REPOS_MODEL_CHANGED: &str = "repos-model-changed";

/// **What a window without the Repos view is sent** (R-258, R-305, design §7.2): the disks'
/// pressure and each workspace's disk notices, only when they change, for the Repos icon's dot
/// and the title bar's workspace chip. What is free is in it while a disk is low, since the
/// notice says it (#10747).
pub const REPOS_GLANCE: &str = "repos-glance";

/// **Sends the Repos view's event to the windows holding `plane`'s Repos view open** (R-305),
/// the one place it is sent: of `plane`'s window set ([`Showing::window_set`]), only those
/// [`crate::reposevents::Viewers`] says asked `repos_model`. Unlike [`emit_for_plane`], a plane
/// no window has said it holds is sent nothing: rows and the head are for a window drawing the
/// view, and one that is not would only drop them. An act's result goes in the copy of the
/// window that asked it alone (R-303). Answers how many windows it sent to.
pub fn emit_repos_model_changed<R: Runtime>(
    app: &AppHandle<R>,
    plane: &PlaneId,
    event: &purlis_core::reposmodel::changed::ReposModelChanged,
    acts: &[crate::reposevents::Acted],
) -> usize {
    let Some(viewers) = app.try_state::<crate::reposevents::Viewers>() else {
        return 0;
    };
    let set = app
        .try_state::<Showing>()
        .map(|showing| showing.window_set(plane))
        .unwrap_or_default();
    let mut sent = 0;
    for label in set.iter().filter(|label| viewers.is_holding(label, plane)) {
        let asked: Vec<_> = acts
            .iter()
            .filter(|(window, _)| window == label)
            .map(|(_, result)| result.clone())
            .collect();
        let theirs;
        let payload = if asked.is_empty() {
            event
        } else {
            theirs = purlis_core::reposmodel::changed::ReposModelChanged {
                acts: asked,
                ..event.clone()
            };
            &theirs
        };
        if app
            .emit_to(label.as_str(), REPOS_MODEL_CHANGED, payload)
            .is_ok()
        {
            sent += 1;
        }
    }
    // An act's result for a window that let the view go has nowhere to be drawn: said in the
    // log, never dropped unseen (R-303).
    for (window, result) in acts
        .iter()
        .filter(|(window, _)| !set.contains(window) || !viewers.is_holding(window, plane))
    {
        tracing::warn!(
            plane = plane.as_str(),
            window = window.as_str(),
            act = result.id.as_str(),
            "an act's result found no window holding the Repos view"
        );
    }
    // The others are told the disks' pressure and notices, only when they change (R-258).
    let glance = purlis_core::reposmodel::changed::glance(plane.as_str().to_owned(), &event.head);
    if viewers.glance_changed(plane, &glance) {
        for label in set.iter().filter(|label| !viewers.is_holding(label, plane)) {
            let _ = app.emit_to(label.as_str(), REPOS_GLANCE, &glance);
        }
    }
    sent
}

/// Every charter window there is, by label, the main window first — less `going`, a window
/// that is being destroyed and may still be listed while it is.
fn labels<R: Runtime>(app: &AppHandle<R>, going: Option<&str>) -> Vec<String> {
    let mut labels: Vec<String> = app
        .windows()
        .into_keys()
        .filter(|label| is_charter_window(label) && Some(label.as_str()) != going)
        .collect();
    labels.sort_by_key(|label| order_key(label));
    labels
}

/// Tells every window which windows there are now.
pub(crate) fn tell_windows_changed<R: Runtime>(app: &AppHandle<R>, going: Option<&str>) {
    let _ = app.emit(WINDOWS_CHANGED, labels(app, going));
    // And the measure workers, which pause while every window is hidden (D2, R-254).
    crate::measure::windows_changed_but(app, going);
}

/// Writes the arrangement down, as a window's own report of its tabs does.
fn remember<R: Runtime>(app: &AppHandle<R>) {
    if let (Some(planes), Some(showing)) = (app.try_state::<Planes>(), app.try_state::<Showing>()) {
        planes.remember_arrangement(&showing.arrangement());
    }
}

/// Brings a window back: shown, unminimised, and in front. Each step can fail on its own and
/// none is worth refusing to continue over.
pub fn raise<R: Runtime>(app: &AppHandle<R>, label: &str) {
    // From the Dock, the Finder or a notification while purlis runs in the background: the Dock
    // icon comes back and the tray says purlis runs as it always does (FD-17).
    crate::lifecycle::from_the_background(app);
    if let Some(window) = app.get_window(label) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
    crate::measure::windows_changed(app);
}

/// Makes a split window, from the main window's own entry in `tauri.conf.json` so it has the
/// same size, minimum width, title bar and page — and the same creation script, so it draws
/// the operator's layout and theme from its first frame (`windowprefs.rs`), in the native
/// appearance and colour of that theme (`nativewindow.rs`). Fitted to `near`, the screen of
/// the window it is split from, where it opens (`screenfit.rs`).
pub(crate) fn make_split<R: Runtime>(
    app: &AppHandle<R>,
    label: &str,
    near: Option<tauri::Monitor>,
) -> Result<tauri::WebviewWindow<R>, String> {
    let mut config = app
        .config()
        .app
        .windows
        .iter()
        .find(|window| window.label == MAIN)
        .cloned()
        .ok_or("tauri.conf.json declares no main window")?;
    config.label = label.to_owned();
    // The default size, or the screen's usable size where that is smaller (`screenfit.rs`).
    crate::screenfit::fit_to_the_screen(app, &mut config, near);
    let config_root = purlis_core::machine::config_root();
    // The project moved in front of it, whose theme levels its first frame draws (#2602): a
    // tab window's own project (#4768).
    let front = app.try_state::<Showing>().and_then(|showing| {
        let plane = match showing.tab_window(label) {
            Some(tab) => tab.plane,
            None => showing.holding(label)?.front()?.clone(),
        };
        let planes = app.try_state::<Planes>()?;
        let root = planes.held(&plane).ok()?.root().to_path_buf();
        Some(crate::windowprefs::CreatedOn::plane(&root))
    });
    let created = crate::windowprefs::at_creation(config_root.as_deref(), front.as_ref());
    crate::nativewindow::dressed(
        tauri::WebviewWindowBuilder::from_config(app, &config)
            .map_err(|err| format!("purlis could not make a window: {err}"))?,
        created.native,
        created.follows_system,
    )
    .initialization_script(created.script)
    .on_new_window(crate::navguard::no_new_window)
    .build()
    .map_err(|err| format!("purlis could not make a window: {err}"))
}

/// Moves projects into another window — **a new one when `to` is null** — and answers the
/// label of the window they are now in.
///
/// Nothing is closed and nothing is started: the chats go on running in the core, and the
/// window they arrive in draws them from what the core already has open, as a window that
/// reloaded would. The window they left takes their tabs out itself, because it asked.
///
/// **Refused**, in charter's own words, for a project this process is not holding, for a
/// project another window holds (a window cannot take a project out from under a different
/// window), and for a window that is not one of charter's.
///
/// Async, so Tauri runs it off the main thread: making a window from a synchronous command
/// deadlocks on Windows.
#[tauri::command]
#[specta::specta]
pub async fn move_projects(
    app: AppHandle,
    window: tauri::Window,
    showing: tauri::State<'_, Showing>,
    planes: tauri::State<'_, Planes>,
    projects: Vec<PlaneId>,
    front: Option<PlaneId>,
    to: Option<String>,
) -> Result<String, String> {
    let from = window.label().to_owned();
    for plane in &projects {
        planes.held(plane)?;
    }
    let made = to.is_none();
    let to = match to {
        Some(to) if to == from => return Err("Those projects are already in this window.".into()),
        Some(to) if is_charter_window(&to) && app.get_window(&to).is_some() => to,
        Some(to) => return Err(format!("purlis has no window called {to}.")),
        None => showing.fresh_label(),
    };
    // A new window has something in front from its first frame; a window projects join keeps
    // what it was showing unless the move names a front.
    let in_front = front
        .as_ref()
        .or(if made { projects.first() } else { None });
    showing
        .move_into(&from, &projects, in_front, &to)
        .map_err(|theirs| {
            format!(
                "{} is in another window, and only that window can move it.",
                purlis_core::shown::short(theirs.as_str())
            )
        })?;
    if made {
        // What it holds is in `Showing` before the window exists, so the window's first ask
        // (`projects_handed`) finds it. A window that could not be made hands them back.
        if let Err(why) = make_split(&app, &to, window.current_monitor().ok().flatten()) {
            let _ = showing.move_into(&to, &projects, None, &from);
            return Err(why);
        }
        tell_windows_changed(&app, None);
    } else {
        let _ = app.emit_to(
            to.as_str(),
            PROJECTS_ARRIVED,
            ProjectsArrived {
                planes: projects,
                front: front.clone(),
            },
        );
        raise(&app, &to);
    }
    remember(&app);
    Ok(to)
}

/// What this window was made to hold — for a split window, the projects moved into it; for any
/// window, what it last said it holds. Null for a window that holds nothing.
#[tauri::command]
#[specta::specta]
pub fn projects_handed(
    window: tauri::Window,
    showing: tauri::State<'_, Showing>,
) -> Option<WindowTabs> {
    showing.holding(window.label()).map(|held| WindowTabs {
        planes: held.planes,
        active: held.active.and_then(|at| u32::try_from(at).ok()),
    })
}

/// Every charter window there is, by label, the main window first — as [`WINDOWS_CHANGED`]
/// says it whenever that changes.
#[tauri::command]
#[specta::specta]
pub fn charter_windows(app: AppHandle) -> Vec<String> {
    labels(&app, None)
}

/// Brings the window holding `plane` to the front and answers its label — or null when no
/// window holds it. A window that is asked to open a project another window holds, or pressed
/// on a chat that is in another window, asks this rather than taking the project in twice.
#[tauri::command]
#[specta::specta]
pub fn show_window_holding(
    app: AppHandle,
    showing: tauri::State<'_, Showing>,
    plane: PlaneId,
) -> Option<String> {
    let label = showing.holder(&plane)?;
    raise(&app, &label);
    Some(label)
}

/// The event the window holding a project is sent to show Settings for it: what a tab window of
/// the project asked ([`SettingsInHolder`]), through [`ask_settings_in_holder`].
pub const SETTINGS_ASKED_HERE: &str = "settings-asked-here";

/// The level Settings is asked at, as the window's own `Level` spells it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum SettingsLevel {
    You,
    Project,
    Workspace,
    Persona,
}

/// A setting's control a link into Settings lands on: its label's words, and the one whose name
/// holds `about` where several say them.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct SettingsControl {
    pub words: String,
    pub about: Option<String>,
}

/// A link into Settings: the group, the workspace it is about, the setting and its control.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct SettingsLinkAsked {
    pub group: String,
    pub workspace: Option<String>,
    pub setting: Option<String>,
    pub control: Option<SettingsControl>,
}

/// The chat a way into Settings came from: its project, its number, and the tab window it is
/// shown in.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct SettingsOriginAsked {
    pub plane: PlaneId,
    pub chat: u32,
    pub window: Option<u32>,
}

/// **What a tab window asks the window holding its project to show** (spec #9987 § Windows):
/// Settings at `level` for `plane`, with the workspace, the link and the origin a way in gave.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct SettingsInHolder {
    pub level: SettingsLevel,
    pub plane: PlaneId,
    pub workspace: Option<String>,
    pub link: Option<SettingsLinkAsked>,
    pub origin: Option<SettingsOriginAsked>,
}

/// **Ask Settings in the holder** (#10012, spec #9987 § Windows): a tab window shows no Settings
/// of its own, so ⌘, and every settings link in it bring the window holding `at.plane` to the
/// front and tell it [`SETTINGS_ASKED_HERE`], and that window shows Settings at what was asked.
/// Answers the holder's label.
///
/// **The window's alone** (`purlis_session_protocol::ui::WINDOW_ONLY`): Settings opens only on
/// the person's press (story 17), so no link and no chat reaches it. And **refused from a window
/// that does not show the project**: only the project's own windows (the holder and its tab
/// windows) may ask Settings for it. Refused too where no window holds the project, and where
/// the way in names an origin in another project.
#[tauri::command]
#[specta::specta]
pub fn ask_settings_in_holder(
    app: AppHandle,
    window: tauri::Window,
    showing: tauri::State<'_, Showing>,
    at: SettingsInHolder,
) -> Result<String, String> {
    asked_in_holder(&app, window.label(), &showing, at, |label| {
        raise(&app, label)
    })
}

/// [`ask_settings_in_holder`], with the raising handed in.
fn asked_in_holder<R: Runtime>(
    app: &AppHandle<R>,
    asking: &str,
    showing: &Showing,
    at: SettingsInHolder,
    raise: impl FnOnce(&str),
) -> Result<String, String> {
    if showing.window_of(asking, &at.plane).is_none() {
        return Err("This window does not show that project.".to_owned());
    }
    // Done goes back to the origin, so an origin in another project would lead out of the one
    // Settings shows, to a chat the ask never came from.
    if at
        .origin
        .as_ref()
        .is_some_and(|origin| origin.plane != at.plane)
    {
        return Err("The way into Settings came from another project.".to_owned());
    }
    let holder = showing
        .holder(&at.plane)
        .ok_or("No window holds that project.")?;
    raise(&holder);
    app.emit_to(holder.as_str(), SETTINGS_ASKED_HERE, at)
        .map_err(|err| format!("the window holding the project was not told: {err}"))?;
    Ok(holder)
}

/// A window said what it holds. **A split window that holds nothing goes**: it was made to hold
/// the projects moved into it, and with the last of them moved or closed it has no reason to
/// be there. The main window stays, and draws the opener.
pub fn said_it_holds<R: Runtime>(window: &tauri::Window<R>, showing: &Showing, holding: Holding) {
    // A tab window holds no project of its own: it draws one project's tabs (#4768), and goes
    // only with its last tab or its project.
    if showing.tab_window(window.label()).is_some() {
        return;
    }
    let empty = holding.planes.is_empty();
    showing.in_window(window.label(), holding);
    if empty && window.label() != MAIN {
        let _ = window.destroy();
    }
}

/// Hands whatever `window` still held to the main window, behind what it is showing, and tells
/// the main window. Answers whether there was anything to hand back.
fn hand_back<R: Runtime>(app: &AppHandle<R>, window: &str) -> bool {
    let Some(showing) = app.try_state::<Showing>() else {
        return false;
    };
    let handed = showing.close_into(window, MAIN);
    if handed.is_empty() {
        return false;
    }
    let _ = app.emit_to(
        MAIN,
        PROJECTS_ARRIVED,
        ProjectsArrived {
            planes: handed,
            front: None,
        },
    );
    remember(app);
    true
}

/// **Puts a window away**: hidden, with its page and every chat still running. What the person
/// left on until they closed the window goes off with it.
pub fn put_away<R: Runtime>(window: &tauri::Window<R>) {
    let _ = window.hide();
    crate::typingtimed::window_closed(window);
}

/// The close button on a window.
///
/// The main window hides, as it always has: every session is a child of this process (ADR
/// 0025), and the way out is Quit, which says what it is about to end. **A split window closes,
/// and its projects go back to the main window**, behind what that window is showing, with
/// every chat still running (ADR 0033, amended 2026-09-26). The main window is brought back if
/// it was hidden, so the projects are somewhere the operator can see.
pub fn close_requested<R: Runtime>(window: &tauri::Window<R>, api: &tauri::CloseRequestApi) {
    if window.label() == MAIN || !is_charter_window(window.label()) {
        api.prevent_close();
        put_away(window);
        crate::measure::windows_changed(window.app_handle());
        return;
    }
    let app = window.app_handle();
    // A tab window's tabs go back to its project window (#4768): it closes, and nothing ends.
    if crate::tabwindows::closing(app, window.label()) {
        return;
    }
    if hand_back(app, window.label())
        && !app
            .get_window(MAIN)
            .is_some_and(|main| main.is_visible().unwrap_or(false))
    {
        raise(app, MAIN);
    }
}

/// A window has gone. It is forgotten, and every other window is told. Whatever it still held
/// goes to the main window rather than nowhere: a window that went without a close must not
/// take projects with it.
pub fn destroyed<R: Runtime>(window: &tauri::Window<R>) {
    let app = window.app_handle();
    crate::tabwindows::closing(app, window.label());
    hand_back(app, window.label());
    tell_windows_changed(app, Some(window.label()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn charters_windows_are_the_main_window_and_the_numbered_split_windows() {
        assert!(is_charter_window(MAIN));
        assert!(is_charter_window("window-1"));
        assert!(is_charter_window(&split_label(42)));
        // The capabilities' glob reads `window-` and a digit, and so does this.
        assert!(is_charter_window("window-1a"));
        for stray in ["window-", "window-x", "windows-1", "other", "", "Main"] {
            assert!(!is_charter_window(stray), "{stray}");
        }
    }

    /// What each window heard of [`SETTINGS_ASKED_HERE`], by its label.
    type Heard =
        std::collections::HashMap<&'static str, std::sync::Arc<std::sync::Mutex<Vec<String>>>>;

    /// An app with the main window holding `/projects/one`, `window-2` a tab window of it, and
    /// `window-3` holding another project; and how many [`SETTINGS_ASKED_HERE`] each heard.
    fn holder_and_tab_window() -> (tauri::App<tauri::test::MockRuntime>, PlaneId, Heard) {
        use tauri::Listener;
        let app = tauri::test::mock_builder()
            .build(tauri_context!(test = true))
            .expect("the app builds");
        app.manage(Showing::default());
        let one = PlaneId::for_tests(std::path::Path::new("/projects/one"));
        let other = PlaneId::for_tests(std::path::Path::new("/projects/other"));
        let showing = app.state::<Showing>();
        showing.in_window(
            MAIN,
            Holding {
                planes: vec![one.clone()],
                active: Some(0),
            },
        );
        showing.in_window(
            "window-3",
            Holding {
                planes: vec![other],
                active: Some(0),
            },
        );
        showing.tab_window_made("window-2", &one, 1);
        let mut heard = std::collections::HashMap::new();
        for label in [MAIN, "window-2", "window-3"] {
            let window =
                tauri::WebviewWindowBuilder::new(&app, label, tauri::WebviewUrl::default())
                    .build()
                    .expect("a window");
            let said = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
            let into = said.clone();
            window.listen(SETTINGS_ASKED_HERE, move |event| {
                into.lock().unwrap().push(event.payload().to_owned());
            });
            heard.insert(label, said);
        }
        (app, one, heard)
    }

    fn at_project(plane: &PlaneId) -> SettingsInHolder {
        SettingsInHolder {
            level: SettingsLevel::Project,
            plane: plane.clone(),
            workspace: None,
            link: Some(SettingsLinkAsked {
                group: "project.sandbox".to_owned(),
                workspace: None,
                setting: None,
                control: None,
            }),
            origin: Some(SettingsOriginAsked {
                plane: plane.clone(),
                chat: 4,
                window: Some(1),
            }),
        }
    }

    #[test]
    fn asking_settings_in_the_holder_raises_the_holder_and_tells_it_alone() {
        let (app, one, heard) = holder_and_tab_window();
        let mut raised = Vec::new();

        let answer = asked_in_holder(
            app.handle(),
            "window-2",
            &app.state::<Showing>(),
            at_project(&one),
            |label| raised.push(label.to_owned()),
        );

        assert_eq!(answer.as_deref(), Ok(MAIN));
        assert_eq!(raised, [MAIN]);
        let told = heard[MAIN].lock().unwrap().clone();
        assert_eq!(told.len(), 1, "the holder is told once");
        let said: SettingsInHolder = serde_json::from_str(&told[0]).expect("what was asked");
        assert_eq!(said, at_project(&one));
        assert!(heard["window-2"].lock().unwrap().is_empty());
        assert!(heard["window-3"].lock().unwrap().is_empty());
    }

    #[test]
    fn a_window_that_does_not_show_the_project_cannot_ask_settings_for_it() {
        let (app, one, heard) = holder_and_tab_window();
        let mut raised = Vec::new();

        let answer = asked_in_holder(
            app.handle(),
            "window-3",
            &app.state::<Showing>(),
            at_project(&one),
            |label| raised.push(label.to_owned()),
        );

        assert!(answer.is_err());
        assert!(raised.is_empty(), "no window is raised");
        assert!(heard.values().all(|said| said.lock().unwrap().is_empty()));
    }

    #[test]
    fn an_ask_whose_origin_is_another_projects_is_refused() {
        // Done goes back to the origin: one in another project than Settings shows would take
        // the person to a chat the ask never came from (#10012 review).
        let (app, one, heard) = holder_and_tab_window();
        let other = PlaneId::for_tests(std::path::Path::new("/projects/other"));
        let mut asked = at_project(&one);
        if let Some(origin) = asked.origin.as_mut() {
            origin.plane = other;
        }
        let mut raised = Vec::new();

        let answer = asked_in_holder(
            app.handle(),
            "window-2",
            &app.state::<Showing>(),
            asked,
            |label| raised.push(label.to_owned()),
        );

        assert!(answer.is_err(), "{answer:?}");
        assert!(raised.is_empty(), "no window is raised");
        assert!(heard.values().all(|said| said.lock().unwrap().is_empty()));
    }

    #[test]
    fn asking_settings_in_the_holder_is_the_windows_alone_never_a_chats_or_a_links() {
        // Settings opens only on the person's press (spec #9987 story 17): a chat reaches the
        // app through a session link, and a link is never served a window-only command.
        let command = "ask_settings_in_holder";
        assert!(purlis_session_protocol::ui::window_only(command));
        assert!(!purlis_session_protocol::ui::served_on_a_link(command));
        assert!(include_str!("ipc_commands.rs").contains("windows::ask_settings_in_holder"));
    }

    #[test]
    fn windows_are_ordered_main_first_then_by_number() {
        let mut labels = vec!["window-10", "other", "window-2", MAIN];
        labels.sort_by_key(|label| order_key(label));
        assert_eq!(labels, [MAIN, "window-2", "window-10", "other"]);
    }
}
