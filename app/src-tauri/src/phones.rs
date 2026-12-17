// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What this binary tells the session host of its machine, for the route phones come in on**
//! (#9759, ADR 0136 §5 and §7): the key it is known by, and which port is purlis's own. The host
//! reads no keyring and starts no chat's sandbox itself.

/// This machine, whose stores are under `config`.
pub(crate) struct Here {
    pub(crate) config: std::path::PathBuf,
}

impl purlis_host::phones::route::OnThisMachine for Here {
    /// The key this desktop links to its runners with, made here where it has none yet.
    fn identity(&self) -> Result<purlis_session_protocol::hostlink::Identity, String> {
        let keyring = purlis_core::linkkey::this_builds_keyring(&self.config);
        purlis_core::linkkey::desktop(&self.config, &*keyring)
            .map(purlis_core::linkkey::Desktop::into_identity)
    }

    fn takes(&self, port: u16) -> bool {
        purlis_core::sandbox::localport::hold_elsewhere(&[port])
    }

    fn lets_go(&self, port: u16) {
        purlis_core::sandbox::localport::release(port);
    }
}
