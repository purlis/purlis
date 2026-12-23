// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use crate::reopen::layout::{Direction, Layout, Node, Pane, PaneView, Side, Tab};
use crate::reopen::{Record, View, read, write};

fn own(view: &str, key: &str) -> PaneView {
    PaneView {
        from: None,
        view: view.to_owned(),
        key: key.to_owned(),
        title: view.to_owned(),
        split: None,
    }
}

fn pane(view: PaneView) -> Node {
    Node::Pane(Pane::View(view))
}

fn tab(window: u32, front: bool, pinned: bool, tree: Node) -> Tab {
    Tab {
        workspace: Some("ops".to_owned()),
        pinned,
        window,
        front,
        focused: Vec::new(),
        tree,
    }
}

fn saving() -> PaneView {
    own("saving", "")
}

#[test]
fn a_launch_puts_back_no_settings_tab_no_settings_only_tab_window_and_keeps_saving() {
    let record = Record {
        layout: Some(Layout {
            strip: Some("ops".to_owned()),
            tabs: vec![
                tab(0, false, false, Node::chat(3)),
                tab(0, true, true, pane(own("settings", "you"))),
                tab(0, false, false, pane(saving())),
                tab(1, true, false, pane(own("workspace-settings", "ops"))),
                tab(2, true, false, Node::chat(5)),
            ],
        }),
        ..Record::default()
    };

    let back = record.without_settings().layout.unwrap();

    // The tab beside the one of Settings comes forward, as when the person closes it.
    assert_eq!(
        back.tabs,
        vec![
            tab(0, false, false, Node::chat(3)),
            tab(0, true, false, pane(saving())),
            tab(2, true, false, Node::chat(5)),
        ]
    );
    assert_eq!(back.tab_windows(), vec![2]);
}

#[test]
fn a_settings_pane_in_a_split_closes_into_its_neighbour_and_leaves_no_window_or_strip_empty() {
    let mut split = tab(
        0,
        true,
        false,
        Node::split(
            Direction::Row,
            400,
            Node::chat(3),
            Node::split(
                Direction::Column,
                500,
                pane(own("settings", "project")),
                pane(saving()),
            ),
        ),
    );
    split.focused = vec![Side::B, Side::A];
    let mut docs_settings = tab(0, true, false, pane(own("workspace-settings", "docs")));
    docs_settings.workspace = Some("docs".to_owned());
    let record = Record {
        layout: Some(Layout {
            strip: Some("ops".to_owned()),
            tabs: vec![
                split,
                docs_settings,
                tab(1, true, false, pane(own("settings", "you"))),
                tab(1, false, false, Node::chat(7)),
            ],
        }),
        ..Record::default()
    };

    let back = record.without_settings().layout.unwrap();

    let mut collapsed = tab(
        0,
        true,
        false,
        Node::split(Direction::Row, 400, Node::chat(3), pane(saving())),
    );
    collapsed.focused = vec![Side::B];
    // The docs strip held only Settings, so it keeps one empty pane, as a strip whose last tab
    // the person closes does.
    let mut docs_empty = tab(0, true, false, Node::Pane(Pane::Empty));
    docs_empty.workspace = Some("docs".to_owned());
    assert_eq!(
        back.tabs,
        vec![collapsed, docs_empty, tab(1, true, false, Node::chat(7))]
    );
    assert_eq!(back.tab_windows(), vec![1], "the tab window keeps its chat");
}

fn view_tab(from: Option<&str>, view: &str, key: &str) -> View {
    View {
        from: from.map(str::to_owned),
        ..own(view, key).as_tab(Some("ops".to_owned()))
    }
}

#[test]
fn every_name_settings_had_is_dropped_and_an_extensions_view_called_settings_is_kept() {
    let record = Record {
        views: vec![
            view_tab(None, "preferences", ""),
            view_tab(None, "settings", ""),
            view_tab(None, "settings", "you"),
            view_tab(None, "workspace-settings", "ops"),
            view_tab(None, "saving", ""),
            view_tab(Some("an-extension"), "settings", ""),
        ],
        layout: Some(Layout {
            strip: Some("ops".to_owned()),
            tabs: vec![
                tab(0, true, false, pane(own("preferences", ""))),
                tab(0, false, false, pane(own("settings", ""))),
                tab(0, false, false, Node::chat(2)),
            ],
        }),
        ..Record::default()
    };

    let back = record.without_settings();

    assert_eq!(
        back.views,
        vec![
            view_tab(None, "saving", ""),
            view_tab(Some("an-extension"), "settings", ""),
        ]
    );
    assert_eq!(
        back.layout.unwrap().tabs,
        vec![tab(0, true, false, Node::chat(2))]
    );
}

#[test]
fn the_record_read_whole_as_a_workspace_rename_reads_it_still_holds_its_settings_tabs() {
    // Only a launch leaves them out: a rename reads and writes the record whole (#9996).
    let settings = view_tab(None, "workspace-settings", "ops");
    let layout = Layout {
        strip: Some("ops".to_owned()),
        tabs: vec![tab(0, true, true, pane(own("workspace-settings", "ops")))],
    };
    let plane = tempfile::tempdir().unwrap();
    write(
        plane.path(),
        &Record {
            views: vec![settings.clone()],
            layout: Some(layout.clone()),
            ..Record::default()
        },
    )
    .unwrap();

    let back = read(plane.path());

    assert_eq!(back.views, vec![settings]);
    assert_eq!(back.layout, Some(layout));
}
