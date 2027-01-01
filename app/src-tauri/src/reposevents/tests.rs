// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **`repos-model-changed` follows** (V2.5, #8134): one coalesced, numbered event per burst of
//! changes, sent only to the windows holding the view, and an on-base folder arrives as
//! Finished · proposed. Every timed case runs on the shared `VirtualClock` (R-606).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use purlis_core::dispatchplace::OpenChats;
use purlis_core::forge::budget::VirtualClock;
use purlis_core::forklock::counting::Carried;
use purlis_core::reposmodel::changed::ReposModelChanged;
use purlis_core::reposmodel::{
    CloneState, Disk, DiskNotice, FolderRow, FolderState, MergeWatchState, Pressure, ReadState,
    RepoFolders, ReposModel, RowKind, RowWords, Size, Totals, WorkspaceRepos,
};
use purlis_core::sweep::sweeper::WhoIsOpen;
use purlis_core::sweep::{Because, Limits, Removal};
use tauri::test::MockRuntime;
use tauri::{Listener, Manager};

use super::{Emitter, Sends, Viewers};
use crate::planes::{Holding, PlaneId, Planes, Showing};
use crate::reposmodel::tests as model;
use crate::windows::{MAIN, REPOS_GLANCE, REPOS_MODEL_CHANGED};

mod listed;
#[cfg(unix)]
mod removed;
mod removing;
mod set_aside;
mod tracer;

/// Each event sent, by plane, in the order sent.
#[derive(Clone, Default)]
struct Sent(Arc<Mutex<Vec<(PlaneId, ReposModelChanged)>>>);

impl Sent {
    fn sends(&self) -> Sends {
        let sent = self.clone();
        Arc::new(move |plane, event, _acts| {
            sent.lock().push((plane.clone(), event.clone()));
        })
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<(PlaneId, ReposModelChanged)>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn of(&self, plane: &PlaneId) -> Vec<ReposModelChanged> {
        self.lock()
            .iter()
            .filter(|(to, _)| to == plane)
            .map(|(_, event)| event.clone())
            .collect()
    }
}

/// `repo`'s row of branch `b<n>`, in `state`.
fn a_row(repo: &str, n: usize, state: FolderState) -> FolderRow {
    let branch = format!("b{n:03}");
    FolderRow {
        id: purlis_core::reposmodel::row_id(RowKind::Branch, repo, Some(&branch), None)
            .expect("an id"),
        kind: RowKind::Branch,
        repo: repo.to_owned(),
        piece: Some(branch.clone()),
        branch: Some(branch.clone()),
        path: Some(format!("/plane/.worktrees/{repo}/{branch}")),
        title: None,
        state,
        reasons: vec![],
        size: Size::NotMeasured,
        untouched_since: None,
        owner: None,
        last_commit: None,
        request: None,
        ahead: None,
        behind: None,
        changed: None,
        settling: None,
        busy: None,
        words: RowWords::default(),
        working: None,
        stale: false,
    }
}

/// A model of `folders` rows of one repo, every row unfinished but row `odd`, finished.
fn a_model(folders: usize, odd: Option<usize>) -> ReposModel {
    let rows = (0..folders)
        .map(|n| {
            let state = if Some(n) == odd {
                FolderState::Finished(Removal::Proposed(Because::NotChosenYet))
            } else {
                FolderState::Unfinished
            };
            a_row("api", n, state)
        })
        .collect();
    ReposModel {
        workspaces: vec![WorkspaceRepos {
            workspace: "alpha".to_owned(),
            read: ReadState::Reading { done: 0, of: 0 },
            totals: Totals::default(),
            counts: purlis_core::reposmodel::Counts::default(),
            repos: vec![RepoFolders {
                repo: "api".to_owned(),
                clone: CloneState::Cloned,
                subtotal: Totals::default(),
                head: None,
                folders: rows,
            }],
            removed: vec![],
            earlier: 0,
            notices: vec![],
        }],
        disks: vec![],
        proposal: None,
        merge_watch: MergeWatchState::NotYet,
        generation: 0,
        view_is_mounted: false,
        set_aside_notices: Vec::new(),
        badge: 0,
    }
}

/// A model a test changes, as the sweeper's hearing would.
#[derive(Clone)]
struct Source(Arc<Mutex<ReposModel>>);

impl Source {
    fn of(model: ReposModel) -> Self {
        Self(Arc::new(Mutex::new(model)))
    }

    fn set(&self, model: ReposModel) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = model;
    }

    fn reads(&self) -> super::Reads {
        let source = self.clone();
        Box::new(move || {
            source
                .0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone()
        })
    }
}

fn plane(name: &str) -> PlaneId {
    serde_json::from_value(serde_json::json!(format!("/projects/{name}"))).expect("a plane id")
}

/// An emitter for `plane` on `clock`, reading `source`, counting in `counts`.
fn an_emitter(
    plane: &PlaneId,
    clock: &Arc<VirtualClock>,
    source: &Source,
    sends: Sends,
    counts: Carried,
) -> Emitter {
    Emitter::start(
        plane.clone(),
        Arc::clone(clock) as _,
        Limits::default(),
        source.reads(),
        sends,
        Arc::default(),
        counts,
    )
    .expect("the emitter starts")
}

/// The model changes and the emitter is told, `n` times, one every `step`
/// ms on the clock; then the clock moves on until every window has passed.
fn changes_every(clock: &VirtualClock, emitter: &Emitter, source: &Source, n: usize, step: u64) {
    use purlis_core::forge::budget::Time;
    for i in 0..n {
        // Each change unlike any before it: a row's state flips, and the head counts it.
        let mut changed = a_model(10, Some(i % 10));
        changed.workspaces[0].earlier = u32::try_from(i).expect("few");
        source.set(changed);
        emitter.changed();
        clock.advance(step);
        emitter.until_caught_up(clock.monotonic());
    }
}

/// Moves the clock past every window under way, and waits for what it sends.
fn settled(clock: &VirtualClock, emitter: &Emitter) {
    use purlis_core::forge::budget::Time;
    let window = u64::try_from(Limits::default().coalesce_measuring.as_millis()).expect("ms");
    clock.advance(window);
    emitter.until_caught_up(clock.monotonic());
    emitter.until_idle();
}

#[test]
fn fifty_changes_in_a_quarter_second_emit_one_event() {
    // R-306: 5 ms steps, 50 changes inside the 250 ms window, one event.
    let (clock, sent, ours) = (model::a_clock(), Sent::default(), plane("ours"));
    let source = Source::of(a_model(10, None));
    let emitter = an_emitter(&ours, &clock, &source, sent.sends(), Carried::default());
    changes_every(&clock, &emitter, &source, 50, 5);
    assert_eq!(
        sent.of(&ours).len(),
        1,
        "one event for 50 changes in 250 ms"
    );
    settled(&clock, &emitter);
    assert_eq!(sent.of(&ours).len(), 1, "and none after it");
    assert_eq!(
        sent.of(&ours)[0].rows_upserted.len(),
        10,
        "the first event carries every row, by its last state"
    );

    // During a measure pass: one a second. Changes spread over 3 s are three events.
    let (clock, sent) = (model::a_clock(), Sent::default());
    let emitter = an_emitter(&ours, &clock, &source, sent.sends(), Carried::default());
    emitter.measuring(true);
    changes_every(&clock, &emitter, &source, 600, 5);
    settled(&clock, &emitter);
    assert_eq!(sent.of(&ours).len(), 3, "one event a second over 3 s");
}

#[test]
fn a_change_told_while_an_event_is_read_waits_a_whole_window_after_it_went() {
    // R-306: at most one event every 250 ms. A read that takes 200 ms of the clock, with a
    // change told as it starts: that change's window opens when the event went (450 ms), not
    // when it was told (250 ms), so nothing follows at 500 ms and one event does at 700 ms.
    use purlis_core::forge::budget::Time;
    let (clock, sent, ours) = (model::a_clock(), Sent::default(), plane("ours"));
    let told: Arc<Mutex<std::sync::Weak<Emitter>>> = Arc::default();
    let reads: super::Reads = {
        let (clock, told, read) = (Arc::clone(&clock), Arc::clone(&told), AtomicUsize::new(0));
        Box::new(move || {
            let n = read.fetch_add(1, Ordering::SeqCst);
            if n == 0 {
                let emitter = told
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .upgrade();
                emitter.expect("the emitter").changed();
                clock.advance(200);
            }
            let mut model = a_model(3, None);
            model.workspaces[0].earlier = u32::try_from(n).expect("few");
            model
        })
    };
    let emitter = Arc::new(
        Emitter::start(
            ours.clone(),
            Arc::clone(&clock) as _,
            Limits::default(),
            reads,
            sent.sends(),
            Arc::default(),
            Carried::default(),
        )
        .expect("the emitter starts"),
    );
    *told.lock().unwrap_or_else(PoisonError::into_inner) = Arc::downgrade(&emitter);
    emitter.changed();
    clock.advance(250);
    emitter.until_caught_up(450);
    assert_eq!(clock.monotonic(), 450, "the read took 200 ms");
    assert_eq!(sent.of(&ours).len(), 1, "the first window's event");
    clock.advance(50);
    emitter.until_caught_up(clock.monotonic());
    assert_eq!(sent.of(&ours).len(), 1, "none 50 ms after the last");
    clock.advance(200);
    emitter.until_caught_up(clock.monotonic());
    emitter.until_idle();
    assert_eq!(sent.of(&ours).len(), 2, "one a whole window after it");
}

#[test]
fn nothing_changed_sends_nothing() {
    // No event for nothing: a change told that moved no row and no head.
    let (clock, sent, ours) = (model::a_clock(), Sent::default(), plane("ours"));
    let source = Source::of(a_model(10, None));
    let emitter = an_emitter(&ours, &clock, &source, sent.sends(), Carried::default());
    emitter.changed();
    settled(&clock, &emitter);
    assert_eq!(sent.of(&ours).len(), 1, "the first event");
    for _ in 0..3 {
        emitter.changed();
        settled(&clock, &emitter);
    }
    assert_eq!(sent.of(&ours).len(), 1, "nothing moved since");
}

#[test]
fn generation_steps_by_one_per_plane() {
    // R-304: two planes, five events each, numbered 1 to 5 on each and independently.
    let (clock, sent) = (model::a_clock(), Sent::default());
    let (ours, theirs) = (plane("ours"), plane("theirs"));
    let (our_source, their_source) = (Source::of(a_model(3, None)), Source::of(a_model(3, None)));
    let our = an_emitter(&ours, &clock, &our_source, sent.sends(), Carried::default());
    let their = an_emitter(
        &theirs,
        &clock,
        &their_source,
        sent.sends(),
        Carried::default(),
    );
    for i in 0..5 {
        our_source.set(a_model(3, Some(i % 3)));
        their_source.set(a_model(3, Some((i + 1) % 3)));
        our.changed();
        their.changed();
        settled(&clock, &our);
        their.until_idle();
    }
    for (plane, emitter) in [(&ours, &our), (&theirs, &their)] {
        let events = sent.of(plane);
        assert_eq!(
            events.iter().map(|e| e.generation).collect::<Vec<_>>(),
            [1, 2, 3, 4, 5],
            "{plane:?}"
        );
        assert!(
            events.iter().all(|e| e.head.generation == e.generation),
            "the head carries its event's number"
        );
        assert_eq!(emitter.generation(), 5, "the last one sent");
    }
}

#[test]
fn an_event_starts_no_process() {
    // T6's counting: assembling and sending an event starts no program. The emitter's scope is
    // entered once per window, the positive control of the zero.
    let (clock, sent, ours) = (model::a_clock(), Sent::default(), plane("ours"));
    let source = Source::of(a_model(168, None));
    let scope = model::a_scope();
    let emitter = an_emitter(&ours, &clock, &source, sent.sends(), scope.clone());
    changes_every(&clock, &emitter, &source, 50, 25);
    settled(&clock, &emitter);
    let tally = scope.snapshot();
    assert!(sent.of(&ours).len() >= 2, "events were sent");
    assert_eq!(tally.started, 0, "{:?}", tally.programs);
    assert!(
        tally.doors >= sent.of(&ours).len(),
        "each window entered the scope: {tally:?}"
    );
}

/// An app on the mock runtime with windows `labels`, each counting the `repos-model-changed`
/// it hears.
fn windows_hearing(labels: &[&str]) -> (tauri::App<MockRuntime>, Vec<Arc<AtomicUsize>>) {
    let app = tauri::test::mock_builder()
        .build(tauri_context!(test = true))
        .expect("the app builds");
    app.manage(Showing::default());
    app.manage(Viewers::default());
    let counts = labels
        .iter()
        .map(|label| {
            let window =
                tauri::WebviewWindowBuilder::new(&app, *label, tauri::WebviewUrl::default())
                    .build()
                    .expect("a window");
            let count = Arc::new(AtomicUsize::new(0));
            let heard = Arc::clone(&count);
            window.listen(REPOS_MODEL_CHANGED, move |_| {
                heard.fetch_add(1, Ordering::SeqCst);
            });
            count
        })
        .collect();
    (app, counts)
}

/// Sends through the app's one emit site.
fn through_the_window(app: &tauri::App<MockRuntime>) -> Sends {
    let handle = app.handle().clone();
    Arc::new(move |plane, event, acts| {
        crate::windows::emit_repos_model_changed(&handle, plane, event, acts);
    })
}

fn heard(counts: &[Arc<AtomicUsize>]) -> Vec<usize> {
    counts.iter().map(|c| c.load(Ordering::SeqCst)).collect()
}

#[test]
fn rows_and_head_go_only_to_a_window_holding_the_view_open() {
    // R-305: the plane's window set is its window and a tab window of it; only the first has
    // asked `repos_model`. At 10 folders and at 168 the other is sent nothing.
    let ours = plane("ours");
    let tab = "tab-1";
    let mut sends_to_the_other = Vec::new();
    for folders in [10, 168] {
        let (app, counts) = windows_hearing(&[MAIN, tab]);
        let showing = app.state::<Showing>();
        showing.in_window(
            MAIN,
            Holding {
                planes: vec![ours.clone()],
                active: Some(0),
            },
        );
        showing.tab_window_made(tab, &ours, 1);
        assert_eq!(
            showing.window_set(&ours),
            [MAIN, tab],
            "both hold the plane"
        );
        app.state::<Viewers>().holds(MAIN, &ours, || {});

        let clock = model::a_clock();
        let source = Source::of(a_model(folders, None));
        let emitter = an_emitter(
            &ours,
            &clock,
            &source,
            through_the_window(&app),
            Carried::default(),
        );
        changes_every(&clock, &emitter, &source, 20, 50);
        settled(&clock, &emitter);
        let [to_the_view, to_the_other] = heard(&counts)[..] else {
            panic!("two windows")
        };
        assert!(to_the_view >= 1, "the window holding the view hears it");
        sends_to_the_other.push(to_the_other);
    }
    assert_eq!(sends_to_the_other, [0, 0], "at 10 and at 168 folders");
}

#[test]
fn with_no_window_holding_the_plane_the_event_goes_nowhere() {
    // R-282, R-305: a held plane no window has said it holds. `emit_for_plane` would send to
    // every window; this event goes to none, even a window that once asked for its model.
    let ours = plane("ours");
    let (app, counts) = windows_hearing(&[MAIN, "window-2"]);
    app.state::<Viewers>().holds(MAIN, &ours, || {});
    assert!(app.state::<Showing>().window_set(&ours).is_empty());

    let clock = model::a_clock();
    let source = Source::of(a_model(10, None));
    let emitter = an_emitter(
        &ours,
        &clock,
        &source,
        through_the_window(&app),
        Carried::default(),
    );
    changes_every(&clock, &emitter, &source, 3, 300);
    settled(&clock, &emitter);
    assert!(emitter.generation() >= 1, "events were made");
    assert_eq!(heard(&counts), [0, 0]);
}

/// `model` with one disk at `/`, `free` GB free of 400, at `pressure`, and alpha's notice of it
/// where pressure is on.
fn on_one_disk(mut model: ReposModel, free: f64, pressure: Pressure) -> ReposModel {
    let on = pressure != Pressure::Off;
    model.disks = vec![Disk {
        mount: "/".to_owned(),
        free_bytes: free * 1e9,
        size_bytes: 400e9,
        read_at: jiff::Timestamp::from_second(1_764_000_000).expect("a moment"),
        pressure,
        waiting_for_disk: vec![],
        hysteresis: 5e9,
        cleared: None,
    }];
    model.workspaces[0].notices = if on {
        vec![DiskNotice {
            mount: "/".to_owned(),
        }]
    } else {
        vec![]
    };
    model
}

#[test]
fn pressure_on_emits_the_chip_notice_and_the_icon_state() {
    // R-258, R-305: the tab window does not hold the view, so it gets no rows and no head; it
    // gets the pressure state and the disk notice when they change, and what is free with them,
    // which the notice says (#10747). While every disk has room, a free figure that moves is
    // nothing to say. When pressure ends, both go. The window holding the view reads them from
    // the head.
    let ours = plane("ours");
    let tab = "tab-1";
    let (app, counts) = windows_hearing(&[MAIN, tab]);
    let showing = app.state::<Showing>();
    showing.in_window(
        MAIN,
        Holding {
            planes: vec![ours.clone()],
            active: Some(0),
        },
    );
    showing.tab_window_made(tab, &ours, 1);
    app.state::<Viewers>().holds(MAIN, &ours, || {});
    let glances: Vec<Arc<Mutex<Vec<serde_json::Value>>>> = [MAIN, tab]
        .iter()
        .map(|label| {
            let heard: Arc<Mutex<Vec<serde_json::Value>>> = Arc::default();
            let into = Arc::clone(&heard);
            app.get_webview_window(label)
                .expect("the window")
                .listen(REPOS_GLANCE, move |event| {
                    into.lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .push(serde_json::from_str(event.payload()).expect("json"));
                });
            heard
        })
        .collect();
    let glanced = |n: usize| {
        glances[n]
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    };

    let clock = model::a_clock();
    let source = Source::of(on_one_disk(a_model(10, None), 120.0, Pressure::Off));
    let emitter = an_emitter(
        &ours,
        &clock,
        &source,
        through_the_window(&app),
        Carried::default(),
    );
    let then = |model: ReposModel| {
        source.set(model);
        emitter.changed();
        settled(&clock, &emitter);
    };
    then(on_one_disk(a_model(10, None), 121.0, Pressure::Off));
    assert!(glanced(1).is_empty(), "no pressure, nothing to say");

    let on = Pressure::On { threshold: 50e9 };
    then(on_one_disk(a_model(10, None), 49.0, on.clone()));
    assert_eq!(
        glanced(1),
        [serde_json::json!({
            "plane": "/projects/ours",
            "pressure": [{
                "mount": "/",
                "pressure": { "kind": "on", "threshold": 50e9 },
                "free_bytes": 49e9,
                "hysteresis": 5e9,
                "named": false,
            }],
            "notices": [{ "workspace": "alpha", "notices": [{ "mount": "/" }] }],
            "badge": 0,
        })],
        "the icon's state and the chip's notice"
    );
    assert!(
        glanced(0).is_empty(),
        "the window holding the view reads the head"
    );
    assert!(heard(&counts)[0] >= 1, "and it is sent the head");
    assert_eq!(heard(&counts)[1], 0, "the tab is sent no rows and no head");

    then(on_one_disk(a_model(10, None), 47.0, on));
    assert_eq!(glanced(1).len(), 2, "the free figure the notice says moved");
    assert_eq!(glanced(1)[1]["pressure"][0]["free_bytes"], 47e9);

    then(on_one_disk(a_model(10, None), 56.0, Pressure::Off));
    assert_eq!(
        glanced(1).last(),
        Some(&serde_json::json!({
            "plane": "/projects/ours",
            "pressure": [],
            "notices": [],
            "badge": 0,
        })),
        "pressure off withdraws both"
    );
    assert_eq!(glanced(1).len(), 3);

    // The badge is the model's own count (M2, R-293): when it moves, the tab is told it, in
    // the same coalesced event, and nothing else is sent.
    then(ReposModel {
        badge: 4,
        ..on_one_disk(a_model(10, None), 56.0, Pressure::Off)
    });
    assert_eq!(
        glanced(1).last(),
        Some(&serde_json::json!({
            "plane": "/projects/ours",
            "pressure": [],
            "notices": [],
            "badge": 4,
        })),
        "the badge moved"
    );
    assert_eq!(glanced(1).len(), 4);
    assert_eq!(
        heard(&counts)[1],
        0,
        "still no rows and no head for the tab"
    );
}

#[test]
fn a_window_that_closes_the_view_no_longer_holds_it() {
    // V3: the Repos view tells the app as it goes (`repos_view_closed`). Only that window's
    // hold on that plane goes: its hold on another plane, and another window's on this one,
    // stay.
    let (ours, theirs) = (plane("ours"), plane("theirs"));
    let viewers = Viewers::default();
    viewers.holds(MAIN, &ours, || {});
    viewers.holds(MAIN, &theirs, || {});
    viewers.holds("tab-1", &ours, || {});

    viewers.closes(MAIN, &ours, || {});
    assert!(!viewers.is_holding(MAIN, &ours), "the view it closed");
    assert!(
        viewers.is_holding(MAIN, &theirs),
        "its view of another plane"
    );
    assert!(viewers.is_holding("tab-1", &ours), "another window's view");

    viewers.closes("tab-1", &ours, || {});
    viewers.closes("tab-1", &ours, || {});
    assert!(
        !viewers.is_holding("tab-1", &ours),
        "closed twice is closed"
    );
    assert!(viewers.is_holding(MAIN, &theirs));
}

/// Every `.rs` file under `dir`.
fn sources(dir: &Path, into: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("a source folder").flatten() {
        let path = entry.path();
        if path.is_dir() {
            sources(&path, into);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            into.push(path);
        }
    }
}

#[test]
fn repos_model_changed_is_emitted_to_this_apps_windows_only() {
    sent_to_this_apps_windows_only(REPOS_MODEL_CHANGED, "REPOS_MODEL_CHANGED");
}

#[test]
fn repos_glance_is_emitted_to_this_apps_windows_only() {
    // R-282 holds for the glance the other windows get (R-258) as for the model.
    sent_to_this_apps_windows_only(REPOS_GLANCE, "REPOS_GLANCE");
}

/// **R-282, for the event `event` its const `name` holds**: the name is written in `windows.rs`
/// alone, which sends it from one function that never broadcasts; it is named nowhere in the
/// session host, whose link to other hosts carries only what it names.
fn sent_to_this_apps_windows_only(event: &str, name: &str) {
    let app = Path::new(env!("CARGO_MANIFEST_DIR"));
    let host = app.join("../../crates/host/src");
    let mut files = Vec::new();
    sources(&app.join("src"), &mut files);
    sources(&host, &mut files);
    // In path order: a directory's listing has none of its own, and Linux's is not macOS's.
    files.sort();
    let named: Vec<String> = files
        .iter()
        .filter(|file| {
            let text = std::fs::read_to_string(file).expect("readable");
            text.contains(event) || text.contains(name)
        })
        .map(|file| file.strip_prefix(app).unwrap_or(file).display().to_string())
        .collect();
    let this = file!()
        .rsplit_once("src/")
        .map_or(file!(), |(_, tail)| tail);
    let named: Vec<&String> = named.iter().filter(|file| !file.ends_with(this)).collect();
    // `lib.rs` exports the const to the window's bindings, once, and sends nothing.
    let lib = std::fs::read_to_string(app.join("src/lib.rs")).expect("lib.rs");
    assert_eq!(
        lib.matches(name).count(),
        2,
        "the bindings' constant, by name and by the const"
    );
    assert_eq!(named, ["src/lib.rs", "src/windows.rs"], "{named:?}");

    let windows = std::fs::read_to_string(app.join("src/windows.rs")).expect("windows.rs");
    assert_eq!(
        windows.matches(&format!("\"{event}\"")).count(),
        1,
        "its name is written once"
    );
    let start = windows
        .find("pub fn emit_repos_model_changed")
        .expect("the one emit site");
    let body = &windows[start..];
    let body = &body[..body.find("\n}\n").expect("its end")];
    assert!(body.contains(name), "it is sent from the one emit site");
    assert!(body.contains(".emit_to("), "it sends to a window by label");
    assert!(!body.contains(".emit("), "it never sends to every window");
    assert!(
        !body.contains("emit_for_plane"),
        "nor falls back as that does"
    );
    assert_eq!(
        windows.matches(name).count(),
        2,
        "the const and the one emit site's use of it"
    );
}

/// Who is open, as a test sets it.
#[derive(Clone)]
struct Open(Arc<Mutex<OpenChats>>);

impl WhoIsOpen for Open {
    fn open_chats(&self) -> OpenChats {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// The chat that claims a folder in these tests, live and back.
const CHAT: &str = "01CHAT0000000000000000000A";

fn a_live_chat() -> OpenChats {
    OpenChats {
        live: Some(vec![purlis_core::piececlaim::Live {
            id: CHAT.to_owned(),
            chat: Some(1),
            back: true,
            title: None,
        }]),
        ..OpenChats::nobody()
    }
}

/// A project held on `clock` whose model follows into `sent`, its sweeper reading who is open
/// from `open`.
fn following(
    project: &model::Project,
    clock: &Arc<VirtualClock>,
    open: &Open,
    sent: &Sent,
) -> (Planes, PlaneId) {
    let planes = Planes::telling(Arc::new(|_| {}), crate::Shipped::default(), None)
        .telling_sweeper(crate::sweeper::counted_telling(
            Arc::clone(clock) as _,
            model::a_scope(),
            project.state.clone(),
            Some(Arc::new(open.clone())),
            sent.sends(),
        ));
    let plane = planes.open(&project.root);
    (planes, plane)
}

/// Waits for the sweeper's run to tell the emitter `told` times in all, then lets the window
/// pass and waits for what it sends.
fn after_the_run(planes: &Planes, plane: &PlaneId, clock: &VirtualClock, told: usize) {
    let held = planes.held(plane).expect("held");
    held.with_repos_events(|events| events.until_told(told))
        .expect("the model follows");
    held.with_repos_events(|events| settled(clock, events))
        .expect("the model follows");
}

/// The rows of `alpha` an event upserted, as `(piece, state)`.
fn upserted(event: &ReposModelChanged) -> Vec<(Option<String>, FolderState)> {
    event
        .rows_upserted
        .iter()
        .filter(|up| up.workspace == "alpha")
        .map(|up| (up.row.piece.clone(), up.row.state.clone()))
        .collect()
}

/// The row of `alpha`'s `piece` in `model`.
fn row_of<'a>(model: &'a ReposModel, piece: &str) -> Option<&'a FolderRow> {
    model
        .workspaces
        .iter()
        .filter(|ws| ws.workspace == "alpha")
        .flat_map(|ws| &ws.repos)
        .flat_map(|repo| &repo.folders)
        .find(|row| row.piece.as_deref() == Some(piece))
}

#[test]
fn an_on_base_folder_arrives_as_finished_proposed() {
    // Design §13's V2 seam: two repos, one folder on its base and one with uncommitted work.
    // The open sweep runs on the clock; the event that carried the rows holds them in their
    // states, `repos_model` answers the same rows and the last generation, and both folders
    // are still on disk.
    let project = model::a_project();
    let (clock, sent) = (model::a_clock(), Sent::default());
    let open = Open(Arc::new(Mutex::new(OpenChats::nobody())));
    let (planes, plane) = following(&project, &clock, &open, &sent);
    // The listing, and the workspace's answers.
    after_the_run(&planes, &plane, &clock, 2);

    let events = sent.of(&plane);
    let last = events.last().expect("an event followed the open sweep");
    assert_eq!(
        upserted(last),
        [
            (
                Some("on-base".to_owned()),
                FolderState::Finished(Removal::Proposed(Because::NotChosenYet))
            ),
            (Some("dirty".to_owned()), FolderState::Unfinished),
        ],
        "{events:#?}"
    );
    let app = model::an_app(planes);
    let answer = model::asked(&app, &plane);
    for up in &last.rows_upserted {
        assert_eq!(
            row_of(&answer, up.row.piece.as_deref().unwrap_or_default()),
            Some(&up.row),
            "repos_model answers the same row"
        );
    }
    assert_eq!(
        answer.generation, last.generation,
        "and the last generation"
    );
    assert!(project.root.join("workspaces/alpha").is_dir());
    for (repo, piece) in [("api", "on-base"), ("web", "dirty")] {
        let listed = purlis_core::worktree::list(&project.root, "alpha", repo).expect("listed");
        assert!(
            listed.iter().any(|f| f.piece == piece && f.path.is_dir()),
            "{repo}'s {piece} is still on disk"
        );
    }
    drop(app);
    drop(project.dir);
}

/// What the claim log takes from a chat.
fn the_chat() -> purlis_core::pieces::Who {
    purlis_core::pieces::Who {
        chat: Some(CHAT.to_owned()),
        ..purlis_core::pieces::Who::here(None, None, None)
    }
}

/// The cut claimed by the live chat, as a started chat's is (`chatpiece::claim`).
fn claimed_by_the_chat(root: &std::path::Path, cut: &purlis_core::chatpiece::Cut) {
    purlis_core::chatpiece::claim(
        root,
        cut,
        &the_chat(),
        jiff::Timestamp::from_second(1_764_000_100).expect("a time"),
    )
    .expect("the claim is logged");
}

#[test]
fn a_sweep_run_a_claim_and_a_cut_each_emit_one_repos_model_changed() {
    // R-301: exactly one event after each cause, the clock stepped past each window. The
    // stand-in measure batch is `a_measure_batch_emits_one`.
    let project = model::a_project_of(&[("api", &["on-base"])]);
    let (clock, sent) = (model::a_clock(), Sent::default());
    let open = Open(Arc::new(Mutex::new(a_live_chat())));
    let (planes, plane) = following(&project, &clock, &open, &sent);
    let held = planes.held(&plane).expect("held");
    let root = held.root().to_path_buf();

    // The open sweep: its listing and its answers.
    after_the_run(&planes, &plane, &clock, 2);
    assert_eq!(sent.of(&plane).len(), 1, "the sweep run's");

    // A claim by a live chat: the folder is held, so its row moves.
    let folder = purlis_core::worktree::Located {
        workspace: "alpha".to_owned(),
        repo: "api".to_owned(),
        piece: "on-base".to_owned(),
    };
    let live = a_live_chat().live.expect("live");
    purlis_core::piececlaim::take(
        &root,
        &folder,
        &the_chat(),
        Some(&live),
        purlis_core::piececlaim::Act::Commit,
        jiff::Timestamp::from_second(1_764_000_100).expect("a time"),
    )
    .expect("the claim is taken");
    assert_eq!(
        held.folders_read_again(),
        1,
        "the claim had its folder read again"
    );
    after_the_run(&planes, &plane, &clock, 4);
    let events = sent.of(&plane);
    assert_eq!(events.len(), 2, "the claim's: {events:#?}");
    assert_eq!(
        events[1]
            .rows_upserted
            .iter()
            .map(|up| up.row.piece.as_deref())
            .collect::<Vec<_>>(),
        [Some("on-base")],
        "the claimed row moved"
    );

    // A cut, then its chat's claim: a new folder, a new row, read once it is held.
    let cut = purlis_core::chatpiece::cut(
        &root,
        "alpha",
        "api",
        &purlis_core::chatpiece::Naming::Exactly("cut-one".to_owned()),
    )
    .expect("cut");
    claimed_by_the_chat(&root, &cut);
    assert_eq!(
        held.folders_read_again(),
        2,
        "the claimed cut had its folder read again"
    );
    after_the_run(&planes, &plane, &clock, 6);
    let events = sent.of(&plane);
    assert_eq!(events.len(), 3, "the cut's: {events:#?}");
    assert!(
        events[2]
            .rows_upserted
            .iter()
            .any(|up| up.row.piece.as_deref() == Some(cut.piece.as_str())),
        "the cut's event names its row"
    );
    drop(planes);
    drop(project.dir);
}

/// A `Measure` that answers 4 KiB a path and walks nothing.
struct FourKib;

impl purlis_core::measure::Measure for FourKib {
    fn kb(&self, paths: &[PathBuf]) -> Vec<Option<u64>> {
        vec![Some(4); paths.len()]
    }
}

#[test]
fn the_measure_workers_batch_emits_one_repos_model_changed_carrying_its_sizes() {
    // R-540, R-301 (D2 wired to V2.5's emitter): the open sweep's event, then the measure
    // worker's launch pass. It is held back while every window is hidden, so the two are apart.
    // Its batch tells the model once, and one event follows, with the measured size.
    let project = model::a_project_of(&[("api", &["on-base"])]);
    let (clock, sent) = (model::a_clock(), Sent::default());
    let shown = purlis_core::measure::worker::Shown::new();
    shown.set_every_hidden(true);
    let data = tempfile::tempdir().expect("a data home");
    let planes = Planes::telling(Arc::new(|_| {}), crate::Shipped::default(), None)
        .telling_sweeper(crate::sweeper::counted_measuring(
            Arc::clone(&clock) as _,
            model::a_scope(),
            project.state.clone(),
            Some(Arc::new(Open(Arc::new(Mutex::new(OpenChats::nobody()))))),
            crate::sweeper::Measuring {
                measure: Arc::new(FourKib),
                // No disk: free space, read every minute where there is one, is D3's.
                volume: Arc::new(purlis_core::measure::Volumes::new()),
                shown: Arc::clone(&shown),
                data: Some(data.path().to_owned()),
            },
            Some(sent.sends()),
        ));
    let plane = planes.open(&project.root);
    after_the_run(&planes, &plane, &clock, 2);
    let events = sent.of(&plane);
    assert_eq!(events.len(), 1, "the open sweep's: {events:#?}");
    assert!(
        matches!(
            row_of(
                &crate::reposmodel::of_held(&planes.held(&plane).expect("held")),
                "on-base"
            )
            .map(|row| row.size.clone()),
            Some(Size::NotMeasured)
        ),
        "not measured while every window is hidden"
    );

    // Shown: the worker measures and tells, then waits again (its next wait, or the emitter's
    // window, begins only after the tell).
    let begun = clock.waits_begun();
    shown.set_every_hidden(false);
    clock.until_waiting(begun + 1);
    let held = planes.held(&plane).expect("held");
    assert_eq!(
        held.with_repos_events(Emitter::told),
        Some(3),
        "the batch told the model once"
    );
    after_the_run(&planes, &plane, &clock, 3);

    let events = sent.of(&plane);
    assert_eq!(events.len(), 2, "one event for the batch: {events:#?}");
    let upserted: Vec<_> = events[1]
        .rows_upserted
        .iter()
        .map(|up| (up.row.piece.as_deref(), &up.row.size))
        .collect();
    assert!(
        matches!(
            upserted[..],
            [(Some("on-base"), Size::Known { total, stale: false, .. })] if *total == 4096.0
        ),
        "{upserted:?}"
    );
    drop(planes);
    drop(project.dir);
}

#[test]
fn a_measure_batch_emits_one() {
    // R-301's measure batch, by a stand-in: phase 2's D2 measures; here a row's size moves.
    let (clock, sent, ours) = (model::a_clock(), Sent::default(), plane("ours"));
    let source = Source::of(a_model(10, None));
    let emitter = an_emitter(&ours, &clock, &source, sent.sends(), Carried::default());
    emitter.changed();
    settled(&clock, &emitter);
    let mut measured = a_model(10, None);
    measured.workspaces[0].repos[0].folders[3].size = Size::Known {
        total: 1e9,
        build_outputs: 1e8,
        measured_at: jiff::Timestamp::from_second(1_764_000_000).expect("a time"),
        stale: false,
    };
    source.set(measured);
    emitter.measuring(true);
    emitter.changed();
    settled(&clock, &emitter);
    let events = sent.of(&ours);
    assert_eq!(events.len(), 2, "{events:#?}");
    assert_eq!(events[1].rows_upserted.len(), 1, "the one row measured");
}

#[test]
fn a_cut_emits_one_repos_model_changed_naming_the_new_row() {
    // R-046: a task's cut through `dispatchplace::cut`, and a chat's through `chatpiece::cut`,
    // each claimed by its chat once started (`chatpiece::claim`, as `handoff` and `worktrees`
    // do), each yield one event whose `rows_upserted` holds the new row's id from `row_id`.
    let project = model::a_project_of(&[("api", &[])]);
    let (clock, sent) = (model::a_clock(), Sent::default());
    let open = Open(Arc::new(Mutex::new(OpenChats::nobody())));
    let (planes, plane) = following(&project, &clock, &open, &sent);
    let held = planes.held(&plane).expect("held");
    let root = held.root().to_path_buf();
    after_the_run(&planes, &plane, &clock, 2);
    let before = sent.of(&plane).len();

    let task = purlis_core::dispatchplace::cut(
        &root,
        &purlis_core::dispatchplace::Repo {
            workspace: "alpha".to_owned(),
            repo: "api".to_owned(),
            piece: None,
            from_default: false,
            on: None,
            branch: None,
        },
        "check the queue",
        &purlis_core::dispatchrecord::mint(),
        &crate::gitbroker::isolation(),
    )
    .expect("the task's cut");
    claimed_by_the_chat(&root, &task);
    assert_eq!(
        held.folders_read_again(),
        1,
        "the task's claimed cut is read"
    );
    after_the_run(&planes, &plane, &clock, 4);
    let chat = purlis_core::chatpiece::cut(
        &root,
        "alpha",
        "api",
        &purlis_core::chatpiece::Naming::Exactly("a-chats".to_owned()),
    )
    .expect("the chat's cut");
    claimed_by_the_chat(&root, &chat);
    assert_eq!(
        held.folders_read_again(),
        2,
        "the chat's claimed cut is read"
    );
    after_the_run(&planes, &plane, &clock, 6);

    let events = sent.of(&plane);
    assert_eq!(events.len(), before + 2, "one each: {events:#?}");
    for (event, branch) in events[before..].iter().zip([&task.branch, &chat.branch]) {
        let id = purlis_core::reposmodel::row_id(RowKind::Branch, "api", Some(branch), None)
            .expect("an id");
        assert!(
            event.rows_upserted.iter().any(|up| up.row.id == id),
            "{id} in {event:#?}"
        );
    }
    drop(planes);
    drop(project.dir);
}

#[test]
fn a_cut_with_no_claim_yet_hands_no_refresh() {
    // D28.15: until its chat has started and claimed it, nobody holds a folder just cut, so a
    // read then would propose it. A task's cut and a chat's cut each hand nothing, and no event
    // follows.
    let project = model::a_project_of(&[("api", &[])]);
    let (clock, sent) = (model::a_clock(), Sent::default());
    let open = Open(Arc::new(Mutex::new(a_live_chat())));
    let (planes, plane) = following(&project, &clock, &open, &sent);
    let held = planes.held(&plane).expect("held");
    let root = held.root().to_path_buf();
    after_the_run(&planes, &plane, &clock, 2);
    let before = sent.of(&plane).len();

    purlis_core::dispatchplace::cut(
        &root,
        &purlis_core::dispatchplace::Repo {
            workspace: "alpha".to_owned(),
            repo: "api".to_owned(),
            piece: None,
            from_default: false,
            on: None,
            branch: None,
        },
        "check the queue",
        &purlis_core::dispatchrecord::mint(),
        &crate::gitbroker::isolation(),
    )
    .expect("the task's cut");
    purlis_core::chatpiece::cut(
        &root,
        "alpha",
        "api",
        &purlis_core::chatpiece::Naming::Exactly("unclaimed".to_owned()),
    )
    .expect("the chat's cut");
    assert_eq!(
        held.folders_read_again(),
        0,
        "no cut is read before it is claimed"
    );
    held.with_repos_events(|events| settled(&clock, events))
        .expect("the model follows");
    assert_eq!(sent.of(&plane).len(), before, "and no event follows");
    drop(held);
    drop(planes);
    drop(project.dir);
}

#[test]
fn a_cut_or_claim_scoped_run_proposes_nothing_removable_and_writes_no_removed_line() {
    // D28.15's guard: the refresh is handed as `ProjectOpened`, a word that can reach a Removed
    // line. A folder cut and then claimed by its chat, in the order a chat's start does it, and
    // one taken by a live chat's claim, are each read as held, `Finished(Held)` (D28.6):
    // neither is proposed, and nothing is removed. Nothing stands in either beforehand.
    let project = model::a_project_of(&[("api", &["claimed"])]);
    let (clock, sent) = (model::a_clock(), Sent::default());
    let open = Open(Arc::new(Mutex::new(a_live_chat())));
    let (planes, plane) = following(&project, &clock, &open, &sent);
    let held = planes.held(&plane).expect("held");
    let root = held.root().to_path_buf();
    after_the_run(&planes, &plane, &clock, 2);

    let cut = purlis_core::chatpiece::cut(
        &root,
        "alpha",
        "api",
        &purlis_core::chatpiece::Naming::Exactly("cut-then-claimed".to_owned()),
    )
    .expect("cut");
    assert_eq!(
        held.folders_read_again(),
        0,
        "not read before its chat holds it"
    );
    claimed_by_the_chat(&root, &cut);
    assert_eq!(held.folders_read_again(), 1, "read once its chat holds it");
    after_the_run(&planes, &plane, &clock, 4);
    let live = a_live_chat().live.expect("live");
    purlis_core::piececlaim::take(
        &root,
        &purlis_core::worktree::Located {
            workspace: "alpha".to_owned(),
            repo: "api".to_owned(),
            piece: "claimed".to_owned(),
        },
        &the_chat(),
        Some(&live),
        purlis_core::piececlaim::Act::Commit,
        jiff::Timestamp::from_second(1_764_000_100).expect("a time"),
    )
    .expect("claimed");
    assert_eq!(held.folders_read_again(), 2, "the claim is read");
    after_the_run(&planes, &plane, &clock, 6);

    drop(held);
    let app = model::an_app(planes);
    let answer = model::asked(&app, &plane);
    for piece in ["cut-then-claimed", "claimed"] {
        let row = row_of(&answer, piece).expect("its row");
        assert!(
            matches!(row.state, FolderState::Finished(Removal::Held { .. })),
            "{piece} is held, so nothing proposes it (D28.6): {row:#?}"
        );
        assert!(
            purlis_core::worktree::list(&root, "alpha", "api")
                .expect("listed")
                .iter()
                .any(|f| f.piece == piece && f.path.is_dir()),
            "{piece} is on disk"
        );
    }
    for record in purlis_core::sweep::sweeper::RECORDS {
        let at = project.state.join(record);
        let written: Vec<_> = std::fs::read_dir(&at)
            .into_iter()
            .flatten()
            .flatten()
            .collect();
        assert!(
            written.is_empty(),
            "nothing in {}: {written:?}",
            at.display()
        );
    }
    drop(app);
    drop(project.dir);
}

#[test]
fn each_planes_repos_model_answer_carries_its_own_last_generation() {
    // R-304, the answer's side: two projects held at once, each with its own count; a cut in
    // one steps its count alone, and each `repos_model` answer carries its own last.
    let (ours, theirs) = (
        model::a_project_of(&[("api", &["one"])]),
        model::a_project_of(&[("api", &["two"])]),
    );
    let (clock, sent) = (model::a_clock(), Sent::default());
    let open = Open(Arc::new(Mutex::new(OpenChats::nobody())));
    // Each project its own app state, as the app makes one per project: a sweeper of each.
    let telling = |project: &model::Project| {
        crate::sweeper::counted_telling(
            Arc::clone(&clock) as _,
            model::a_scope(),
            project.state.clone(),
            Some(Arc::new(open.clone())),
            sent.sends(),
        )
    };
    let (our_root, our_sweeper, their_sweeper) = (
        std::fs::canonicalize(&ours.root).expect("ours"),
        telling(&ours),
        telling(&theirs),
    );
    let planes = Planes::telling(Arc::new(|_| {}), crate::Shipped::default(), None)
        .telling_sweeper(Arc::new(move |held: &Arc<crate::planes::Held>| {
            if std::fs::canonicalize(held.root()).ok().as_ref() == Some(&our_root) {
                our_sweeper(held)
            } else {
                their_sweeper(held)
            }
        }));
    let (our_plane, their_plane) = (planes.open(&ours.root), planes.open(&theirs.root));
    after_the_run(&planes, &our_plane, &clock, 2);
    after_the_run(&planes, &their_plane, &clock, 2);
    let last = |plane: &PlaneId| {
        sent.of(plane)
            .last()
            .map(|event| event.generation)
            .expect("an event")
    };
    // Their run may end in one window or two, as our settling moves the shared clock.
    let (our_before, their_before) = (last(&our_plane), last(&their_plane));
    let root = planes.held(&our_plane).expect("held").root().to_path_buf();
    // Two cuts, one window each: ours ends at 3 or more, theirs at 2 or less.
    for (piece, told) in [("three", 4), ("four", 6)] {
        let cut = purlis_core::chatpiece::cut(
            &root,
            "alpha",
            "api",
            &purlis_core::chatpiece::Naming::Exactly(piece.to_owned()),
        )
        .expect("cut");
        claimed_by_the_chat(&root, &cut);
        after_the_run(&planes, &our_plane, &clock, told);
    }

    let (ours_now, theirs_now) = (last(&our_plane), last(&their_plane));
    assert_eq!(
        (ours_now, theirs_now),
        (our_before + 2, their_before),
        "each cut steps our count alone"
    );
    assert_ne!(ours_now, theirs_now, "the answers below tell the two apart");
    let app = model::an_app(planes);
    assert_eq!(model::asked(&app, &our_plane).generation, ours_now);
    assert_eq!(model::asked(&app, &their_plane).generation, theirs_now);
    drop(app);
    drop((ours.dir, theirs.dir));
}

#[test]
fn a_project_held_again_carries_its_generation_on() {
    // R-304 across holds: a window keeps holding the view while its project is let go and held
    // again, so the count it patches by goes on from the last event, never back to 1.
    let project = model::a_project_of(&[("api", &["one"])]);
    let (clock, sent) = (model::a_clock(), Sent::default());
    let open = Open(Arc::new(Mutex::new(OpenChats::nobody())));
    let (planes, plane) = following(&project, &clock, &open, &sent);
    after_the_run(&planes, &plane, &clock, 2);
    let first = sent.of(&plane).last().expect("an event").generation;

    planes.close(&plane).expect("let go");
    let again = planes.open(&project.root);
    assert_eq!(again, plane, "the same project");
    after_the_run(&planes, &again, &clock, 2);
    let events = sent.of(&plane);
    assert_eq!(
        events.last().expect("an event").generation,
        first + 1,
        "{events:#?}"
    );
    let app = model::an_app(planes);
    assert_eq!(model::asked(&app, &plane).generation, first + 1);
    drop(app);
    drop(project.dir);
}

/// **`folder_why_kept` answers at once, and one event follows with a fresh reading** (F2.1,
/// R-310): the answer is the kept reading's, before any git runs for it; the folder is then read
/// again on the sweeper's thread, and the one event that follows carries what it holds now.
#[test]
fn why_kept_answers_at_once_and_a_fresh_reading_follows() {
    let project = model::a_project_of(&[("api", &["dirty"])]);
    let folder = purlis_core::worktree::list(&project.root, "alpha", "api")
        .expect("listed")
        .into_iter()
        .find(|found| found.piece == "dirty")
        .expect("the folder")
        .path;
    // The open sweep reads it with `a.md`; then `b.md` is written, which no reading holds yet.
    std::fs::write(folder.join("a.md"), "one\n").unwrap();
    let (clock, sent) = (model::a_clock(), Sent::default());
    let open = Open(Arc::new(Mutex::new(OpenChats::nobody())));
    let (planes, plane) = following(&project, &clock, &open, &sent);
    after_the_run(&planes, &plane, &clock, 2);
    std::fs::write(folder.join("b.md"), "two\n").unwrap();
    let before = sent.of(&plane).len();
    let app = model::an_app(planes);

    let id = model::id_of("api", "dirty");
    let (said, tally) =
        purlis_core::forklock::counting::counted(|| model::why_kept(&app, &plane, &id));
    assert_eq!(
        said,
        ["Has uncommitted changes (`a.md`). Commit or discard them."],
        "the kept reading, at once"
    );
    assert_eq!(tally.started, 0, "no process: {:?}", tally.programs);

    let held = app.state::<Planes>().held(&plane).expect("held");
    assert_eq!(held.folders_read_again(), 1, "read again");
    let planes = app.state::<Planes>();
    after_the_run(&planes, &plane, &clock, 4);
    let events = sent.of(&plane);
    assert_eq!(events.len(), before + 1, "one event follows: {events:#?}");
    let row = events[before]
        .rows_upserted
        .iter()
        .find(|up| up.row.id == id)
        .expect("the folder's row");
    assert_eq!(
        row.row
            .reasons
            .iter()
            .map(purlis_core::reposmodel::Reason::sentence)
            .collect::<Vec<_>>(),
        ["Has uncommitted changes (`a.md`, `b.md`). Commit or discard them."],
        "the fresh reading"
    );
    drop(project.dir);
}

/// Every `repos-model-changed` one window heard, as the window reads it.
type Heard = Arc<Mutex<Vec<serde_json::Value>>>;

/// An app on the mock runtime with windows `labels`, each keeping every `repos-model-changed`
/// it hears, as the window reads it.
fn windows_keeping(labels: &[&str]) -> (tauri::App<MockRuntime>, Vec<Heard>) {
    let app = tauri::test::mock_builder()
        .build(tauri_context!(test = true))
        .expect("the app builds");
    app.manage(Showing::default());
    app.manage(Viewers::default());
    let kept = labels
        .iter()
        .map(|label| {
            let window =
                tauri::WebviewWindowBuilder::new(&app, *label, tauri::WebviewUrl::default())
                    .build()
                    .expect("a window");
            let kept = Arc::new(Mutex::new(Vec::new()));
            let into = Arc::clone(&kept);
            window.listen(REPOS_MODEL_CHANGED, move |event| {
                let read = serde_json::from_str(event.payload()).expect("an event");
                into.lock().unwrap().push(read);
            });
            kept
        })
        .collect();
    (app, kept)
}

#[test]
fn only_the_asking_window_gets_the_act_result() {
    // F2.1, R-303: two windows hold the view; one asks an act. The model does not move, and
    // still one event goes to each: the asking window's carries the act's result, the other's
    // carries none.
    use purlis_core::reposmodel::changed::{ActOutcome, ActResult, Applied, InWorkspace};
    let ours = plane("ours");
    let tab = "tab-1";
    let (app, kept) = windows_keeping(&[MAIN, tab]);
    let showing = app.state::<Showing>();
    showing.in_window(
        MAIN,
        Holding {
            planes: vec![ours.clone()],
            active: Some(0),
        },
    );
    showing.tab_window_made(tab, &ours, 1);
    for window in [MAIN, tab] {
        app.state::<Viewers>().holds(window, &ours, || {});
    }
    let clock = model::a_clock();
    let source = Source::of(a_model(3, None));
    let emitter = an_emitter(
        &ours,
        &clock,
        &source,
        through_the_window(&app),
        Carried::default(),
    );
    emitter.changed();
    settled(&clock, &emitter);
    let before: Vec<usize> = kept.iter().map(|k| k.lock().unwrap().len()).collect();
    assert_eq!(before, [1, 1], "the first event, to both");

    let result = ActResult {
        id: "act-1".to_owned(),
        outcome: ActOutcome::Applied(Applied {
            removed: vec![InWorkspace {
                workspace: "alpha".to_owned(),
                id: "api · done".to_owned(),
            }],
            ..Applied::default()
        }),
    };
    emitter.acted(tab, result.clone());
    settled(&clock, &emitter);

    let acts = |at: usize| -> Vec<serde_json::Value> {
        let heard = kept[at].lock().unwrap();
        assert_eq!(
            heard.len(),
            2,
            "one event more, unchanged model and all: {heard:#?}"
        );
        heard[1]["acts"].as_array().expect("acts").clone()
    };
    assert_eq!(acts(0), Vec::<serde_json::Value>::new(), "the other window");
    assert_eq!(
        acts(1),
        [serde_json::to_value(&result).expect("a result")],
        "the asking window"
    );
}

/// What `f` logs, as the log's formatter writes it, on this thread.
fn logged(f: impl FnOnce()) -> String {
    #[derive(Clone, Default)]
    struct Kept(Arc<Mutex<Vec<u8>>>);
    impl std::io::Write for Kept {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let kept = Kept::default();
    let writer = kept.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    tracing::subscriber::with_default(subscriber, f);
    String::from_utf8(kept.0.lock().unwrap().clone()).expect("text")
}

fn an_act(id: &str) -> purlis_core::reposmodel::changed::ActResult {
    use purlis_core::reposmodel::changed::{ActOutcome, ActResult, Applied, InWorkspace};
    ActResult {
        id: id.to_owned(),
        outcome: ActOutcome::Applied(Applied {
            removed: vec![InWorkspace {
                workspace: "alpha".to_owned(),
                id: "api · secret-name".to_owned(),
            }],
            ..Applied::default()
        }),
    }
}

#[test]
fn an_act_result_no_window_holds_is_logged_by_its_id_alone() {
    // R-303: the asking window let the view go; its result is logged by id, never its content.
    let ours = plane("ours");
    let (app, _kept) = windows_keeping(&[MAIN]);
    app.state::<Showing>().in_window(
        MAIN,
        Holding {
            planes: vec![ours.clone()],
            active: Some(0),
        },
    );
    let event = purlis_core::reposmodel::changed::unmoved(&a_model(1, None))
        .numbered(ours.as_str().to_owned(), 1);
    let said = logged(|| {
        crate::windows::emit_repos_model_changed(
            app.handle(),
            &ours,
            &event,
            &[(MAIN.to_owned(), an_act("act-7"))],
        );
    });
    assert!(said.contains("act-7"), "{said}");
    assert!(!said.contains("secret-name"), "{said}");
}

#[test]
fn an_act_result_told_as_the_emitter_stops_is_logged() {
    // R-303: an act told just before the project is let go of has no event to go in.
    let ours = plane("ours");
    let (clock, sent) = (model::a_clock(), Sent::default());
    let source = Source::of(a_model(1, None));
    let emitter = an_emitter(&ours, &clock, &source, sent.sends(), Carried::default());
    emitter.acted(MAIN, an_act("act-8"));
    let said = logged(|| drop(emitter));
    assert!(said.contains("act-8"), "{said}");
    assert!(!said.contains("secret-name"), "{said}");
}
