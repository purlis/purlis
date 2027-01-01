// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Settings never comes back at a launch** (#9996, spec #9987): Settings covers the window
//! and is never a tab, so a record written while it was one puts back neither its tabs of Settings,
//! pinned or not, nor a tab window that held only them. The Saving tab still comes back.
//!
//! **Only where a launch hands the record to the window** (`Chats::begin_put_back` in the app),
//! never in the record's own reading: a workspace rename reads and writes the record whole
//! (`wscmd::rename`), moving an old tab of Settings with its strip and leaving its key and title as
//! they were (#10006).

use super::Record;
use super::layout::{Layout, Node, Pane};

/// charter's own views that were Settings, under every name a record has held: Settings at You
/// or Project (and `settings` keyed empty, the old Project settings page), Settings at a
/// workspace's level, and the old Preferences tab. An extension's view is never one of them.
const SETTINGS_VIEWS: [&str; 3] = ["settings", "workspace-settings", "preferences"];

fn is_settings(from: Option<&str>, view: &str) -> bool {
    from.is_none() && SETTINGS_VIEWS.contains(&view)
}

impl Record {
    /// **This record as a launch puts it back**, with no tab of Settings: each is taken out of the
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
    /// nothing goes as a tab the person closes does ([`Layout::left`]): the tab beside it comes
    /// forward, a project-window strip with no tab left keeps one empty pane, and a tab window
    /// goes with its last tab.
    #[must_use]
    fn without_settings(mut self) -> Self {
        let settings = |pane: &Pane| matches!(pane, Pane::View(view) if is_settings(view.from.as_deref(), &view.view));
        let mut at = 0;
        while at < self.tabs.len() {
            let tab = &mut self.tabs[at];
            let tree = std::mem::replace(&mut tab.tree, Node::Pane(Pane::Empty));
            if let Some((tree, focused)) = tree.without(&settings, Some(&tab.focused)) {
                tab.focused = tree.to_a_pane(&focused.unwrap_or_default());
                tab.tree = tree;
                at += 1;
            } else {
                let gone = self.tabs.remove(at);
                self.left(&gone, at);
            }
        }
        self
    }
}

#[cfg(test)]
#[path = "settings_gone_tests.rs"]
mod tests;
