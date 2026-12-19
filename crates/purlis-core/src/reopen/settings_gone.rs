// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Settings never comes back at a launch** (#9996, spec #9987): Settings covers the window
//! and is never a tab, so a record written while it was one puts back neither its Settings tabs,
//! pinned or not, nor a tab window that held only them. The Saving tab still comes back.
//!
//! **Only where a launch hands the record to the window** (`Chats::begin_put_back` in the app),
//! never in the record's own reading: a workspace rename reads and writes the record whole
//! (`wscmd::rename`), and it still follows the Settings tabs it holds until the rename arms go.

use super::Record;
use super::layout::{Layout, Node, Pane, Tab};

/// charter's own views that were Settings, under every name a record has held: Settings at You
/// or Project (and `settings` keyed empty, the old Project settings page), Settings at a
/// workspace's level, and the old Preferences tab. An extension's view is never one of them.
const SETTINGS_VIEWS: [&str; 3] = ["settings", "workspace-settings", "preferences"];

fn is_settings(from: Option<&str>, view: &str) -> bool {
    from.is_none() && SETTINGS_VIEWS.contains(&view)
}

impl Record {
    /// **This record as a launch puts it back**, with no Settings tab: each is taken out of the
    /// view tabs and out of every pane of the layout ([`Layout::without_settings`]).
    #[must_use]
    pub fn without_settings(mut self) -> Self {
        self.views
            .retain(|view| !is_settings(view.from.as_deref(), &view.view));
        self.layout = self.layout.map(Layout::without_settings);
        self
    }
}

impl Layout {
    /// This layout with every pane of a Settings view taken out. A split that loses one child is
    /// its other child, and takes the focus where the Settings pane had it. A tab left with
    /// nothing goes, and a tab window goes with its last tab. A strip whose front tab went has
    /// its first remaining tab in front; a strip with none left has no tab, and the window draws
    /// it as it draws any strip without one.
    #[must_use]
    fn without_settings(mut self) -> Self {
        let settings = |pane: &Pane| {
            matches!(pane, Pane::View(view) if is_settings(view.from.as_deref(), &view.view))
        };
        // The strips whose front tab went: its window, and its workspace in the project window
        // (a tab window has one strip whatever workspaces its tabs are on).
        let mut lost_front: Vec<(u32, Option<String>)> = Vec::new();
        self.tabs = std::mem::take(&mut self.tabs)
            .into_iter()
            .filter_map(|mut tab| {
                let tree = std::mem::replace(&mut tab.tree, Node::Pane(Pane::Empty));
                match tree.without(&settings, Some(&tab.focused)) {
                    Some((tree, focused)) => {
                        tab.focused = tree.to_a_pane(&focused.unwrap_or_default());
                        tab.tree = tree;
                        Some(tab)
                    }
                    None => {
                        if tab.front {
                            lost_front.push((tab.window, tab.workspace));
                        }
                        None
                    }
                }
            })
            .collect();
        for (window, workspace) in lost_front {
            let on_strip = |tab: &Tab| {
                tab.window == window && (window != 0 || tab.workspace == workspace)
            };
            if !self.tabs.iter().any(|tab| on_strip(tab) && tab.front)
                && let Some(first) = self.tabs.iter_mut().find(|tab| on_strip(tab))
            {
                first.front = true;
            }
        }
        self
    }
}

#[cfg(test)]
#[path = "settings_gone_tests.rs"]
mod tests;
