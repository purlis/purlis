// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use crate::reopen::layout::{Direction, Layout, Node, Pane, PaneView, Side, Tab};
use crate::reopen::{Record, View};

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

    assert_eq!(
        back.tabs,
        vec![
            tab(0, true, false, Node::chat(3)),
            tab(0, false, false, pane(saving())),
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
    assert_eq!(back.tabs, vec![collapsed, tab(1, true, false, Node::chat(7))]);
    assert_eq!(back.tab_windows(), vec![1], "the tab window keeps its chat");
    assert!(
        back.tabs.iter().all(|tab| tab.workspace.as_deref() != Some("docs")),
        "the docs strip held only Settings, so it has no tab and is drawn as a strip with none"
    );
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
