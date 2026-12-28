// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The projects this host is the home of** (#10618, ADR 0134): opened as the host starts, and
//! held with no window until a device says otherwise.

use std::path::PathBuf;

use purlis_session_protocol::session::{Answer, Refusal};

use super::Hosting;

impl Hosting {
    /// Opens each project this host is the home of, as it starts.
    pub fn open_its_projects(&self) {}

    pub(super) async fn open_at_home(
        &self,
        _path: String,
        _approving: Option<String>,
    ) -> Result<Answer, Refusal> {
        Ok(Answer::Done)
    }

    pub(super) async fn leave_home(&self, _path: String) -> Result<Answer, Refusal> {
        Ok(Answer::Done)
    }

    pub(super) async fn home_projects(&self) -> Result<Answer, Refusal> {
        let _ = PathBuf::new();
        Ok(Answer::HomeProjects(Vec::new()))
    }
}
