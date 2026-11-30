// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A stand-in for Claude Code's `auth status`, for the tests of the lock on its state file.

use std::path::Path;

/// **Claude Code 2.1.332's `auth status`, as it treats the state file** (#8057), measured on the
/// operator's Mac: where the file lacks its first-run marks it saves them as it starts, under its
/// lock, and exits with that lock still there, untouched, as often as not. Where the lock is
/// already held it saves without it (after about 1.5 s, which this stand-in does not wait), and
/// never makes one. It exits with its `.0` either way: 0 signed in, 1 signed out.
pub(crate) struct ClaudeCodesAuthStatus(pub(crate) i32);

impl crate::profilestore::sign_in::Look for ClaudeCodesAuthStatus {
    fn status(&self, _: &str, args: &[&str], env: &[(String, String)]) -> Option<i32> {
        assert_eq!(args, ["auth", "status"]);
        let (_, config) = env.iter().find(|(name, _)| name == "CLAUDE_CONFIG_DIR")?;
        let state = Path::new(config).join(super::super::STATE_FILE);
        // Made here, the lock is left behind: the process exits before it lets go. Held by
        // another, the file is saved without it.
        let _ = std::fs::create_dir(super::super::state_lock_of(&state));
        let mut doc: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&state).ok()?).ok()?;
        doc["firstStartTime"] = "2026-11-30T00:00:00.000Z".into();
        doc["migrationVersion"] = 15.into();
        std::fs::write(&state, doc.to_string()).ok()?;
        Some(self.0)
    }

    fn is_there(&self, _: &Path) -> bool {
        false
    }
}
