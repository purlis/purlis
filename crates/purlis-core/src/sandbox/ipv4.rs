// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What purlis sets so programs connect over IPv4 at the floor on macOS** (ADR 0067 as amended
//! 2026-12-17), where a chat's IPv6 hosts are reached through its proxy
//! ([`super::seatbelt::FLOOR_IPV6`]). Java and .NET open IPv6 sockets for IPv4 hosts too, and each
//! has a documented setting that makes it open IPv4 ones.
//!
//! It is set where the whole environment is known: a chat's as it is composed
//! ([`crate::chatenv::compose`]), which its line asks for by [`MARKER`], and a brokered run's once
//! the chat's own variables are taken out of it. What a person set stays and wins.

use std::ffi::OsString;

use super::Level;

/// The variable a chat's line carries so its composition sets these ([`arm`]): never the chat's.
pub const MARKER: &str = "PURLIS_PREFER_IPV4";

/// The variable every Java program reads options from.
pub const JAVA: &str = "JAVA_TOOL_OPTIONS";

/// The Java option that sets the property, whatever it sets it to, and the one purlis adds.
const JAVA_SETS: &str = "-Djava.net.preferIPv4Stack=";
pub const JAVA_OPTION: &str = "-Djava.net.preferIPv4Stack=true";

/// The variable .NET reads whether IPv6 is off from: `1` is off.
pub const DOTNET: &str = "DOTNET_SYSTEM_NET_DISABLEIPV6";

/// Whether what runs at `level` on this system is started with these.
pub fn wanted(level: Level) -> bool {
    level == Level::Floor && cfg!(target_os = "macos")
}

/// `env`, a whole environment, with these set. The last of a name is the one read. Java's options
/// go before the ones already there, so a person's win, and nothing is added where one of
/// theirs sets the property; .NET's variable is set only where there is none.
pub fn arm(mut env: Vec<(OsString, OsString)>) -> Vec<(OsString, OsString)> {
    let set = |env: &[(OsString, OsString)], name: &str| {
        env.iter()
            .rev()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.clone())
    };
    let java = set(&env, JAVA).unwrap_or_default();
    let theirs_sets_it = java
        .to_string_lossy()
        .split_whitespace()
        .any(|option| option.starts_with(JAVA_SETS));
    if !theirs_sets_it {
        let mut options = OsString::from(JAVA_OPTION);
        if !java.is_empty() {
            options.push(" ");
            options.push(&java);
        }
        env.retain(|(key, _)| key != JAVA);
        env.push((JAVA.into(), options));
    }
    if set(&env, DOTNET).is_none() {
        env.push((DOTNET.into(), "1".into()));
    }
    env
}

#[cfg(test)]
#[path = "ipv4/tests.rs"]
mod tests;
