// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A kubeconfig's credential plugin** (#7192, #7191): the command a context signs in with
//! (`users[].user.exec.command`, as `gke-gcloud-auth-plugin` is), where it is found, and, where
//! it isn't, a folder the person names.
//!
//! The plugin's command, arguments and variables are read from the chosen context's `exec`, through
//! `kubectl config view`. That leaves the user's own token and keys out, and an `exec`'s arguments
//! and values in, so [`super::signin`] says which of them are shown. It is looked for in the known install folders ([`KNOWN`]), then in the
//! folder the person named. **Only the folder it is found in is added to a run's `PATH`**, never
//! the person's whole shell `PATH`, and the `exec`'s own `env` is left for kubectl to pass on, as
//! it does: nothing here reads or drops it.

use std::path::{Path, PathBuf};

use serde_json::Value;

/// The folders credential plugins are installed in, under the home (`~/`) or absolute: Homebrew,
/// `/usr/local/bin`, the gcloud SDK's, krew's, and the two Oracle's installer puts `oci` in.
pub const KNOWN: &[&str] = &[
    "/opt/homebrew/bin",
    "/usr/local/bin",
    "/usr/bin",
    "/opt/homebrew/share/google-cloud-sdk/bin",
    "/usr/local/Caskroom/google-cloud-sdk/latest/google-cloud-sdk/bin",
    "/usr/lib/google-cloud-sdk/bin",
    "~/google-cloud-sdk/bin",
    "~/.krew/bin",
    "~/bin",
    "~/lib/oracle-cli/bin",
];

/// What a context's `exec` asks for, and what the context reaches its cluster by.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Wanted {
    /// The plugin's command, as the kubeconfig names it: a bare name, or a path.
    pub command: String,
    pub args: Vec<String>,
    /// The variables its `exec` hands it, each with its value.
    pub env: Vec<(String, String)>,
    /// The API server's address.
    pub server: Option<String>,
    /// The proxy the cluster is reached through.
    pub proxy: Option<String>,
    /// The file the server's certificate is checked against.
    pub certificate: Option<String>,
    /// The name the server's certificate is checked for, where it isn't the server's own.
    pub certificate_name: Option<String>,
    /// Whether the server's certificate isn't checked.
    pub unchecked: bool,
}

/// Its arguments and values may hold a credential, so they are never printed.
impl std::fmt::Debug for Wanted {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Wanted")
            .field("command", &self.command)
            .field("args", &self.args.len())
            .field("env", &self.names())
            .finish_non_exhaustive()
    }
}

impl Wanted {
    /// The names of the variables its `exec` hands it.
    #[must_use]
    pub fn names(&self) -> Vec<&str> {
        self.env.iter().map(|(name, _)| name.as_str()).collect()
    }
}

/// Why a context's sign-in is never run, whatever the person says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unusable {
    /// The command's name has a line break in it.
    LineBreak,
    /// It signs in with kubectl's old Google sign-in (`auth-provider`), which names its program
    /// outside `exec`.
    OldGoogle,
}

/// Where the plugin is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Where {
    /// In this folder, which a run's `PATH` then holds.
    In(PathBuf),
    /// In none of the known folders, nor the one named.
    Missing,
}

/// **The plugin `kubectl config view --minify --output json` shows for a context**, or none where
/// the context signs in with something else. Refused where its command could not be shown for what
/// it is.
pub fn wanted(view: &Value) -> Result<Option<Wanted>, Unusable> {
    let old = view.pointer("/users/0/user/auth-provider");
    if old.is_some_and(|old| {
        old.get("name").and_then(Value::as_str) == Some("gcp")
            || old.pointer("/config/cmd-path").is_some()
    }) {
        return Err(Unusable::OldGoogle);
    }
    let Some(exec) = view.pointer("/users/0/user/exec") else {
        return Ok(None);
    };
    // As it is written, blanks and all: kubectl runs exactly that.
    let command = text(exec.get("command")).unwrap_or_default();
    if command.is_empty() {
        return Ok(None);
    }
    if command.contains(breaks_a_line) {
        return Err(Unusable::LineBreak);
    }
    let cluster = |key: &str| {
        view.pointer("/clusters/0/cluster")
            .and_then(|cluster| cluster.get(key))
    };
    Ok(Some(Wanted {
        command,
        args: list(exec.get("args"))
            .iter()
            .map(|one| text(Some(one)).unwrap_or_default())
            .collect(),
        env: list(exec.get("env"))
            .iter()
            .map(|one| {
                (
                    text(one.get("name")).unwrap_or_default(),
                    text(one.get("value")).unwrap_or_default(),
                )
            })
            .collect(),
        server: text(cluster("server")),
        proxy: text(cluster("proxy-url")),
        certificate: text(cluster("certificate-authority")),
        certificate_name: text(cluster("tls-server-name")),
        unchecked: cluster("insecure-skip-tls-verify").and_then(Value::as_bool) == Some(true),
    }))
}

fn text(value: Option<&Value>) -> Option<String> {
    value.and_then(Value::as_str).map(str::to_owned)
}

fn list(value: Option<&Value>) -> &[Value] {
    value
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice)
}

/// Whether `c` ends a line, in any of the ways Unicode names.
fn breaks_a_line(c: char) -> bool {
    matches!(
        c,
        '\n' | '\r' | '\u{0b}' | '\u{0c}' | '\u{85}' | '\u{2028}' | '\u{2029}'
    )
}

/// **Where `command` is**: an absolute command where it is, else the folder named, then the known
/// folders ([`KNOWN`], `~/` under `home`). Never this process's `PATH`: the app's own `PATH` is
/// not the person's shell's, and a plugin is run from a folder purlis was told or knows.
#[must_use]
pub fn find(command: &str, named: Option<&Path>, home: Option<&Path>) -> Where {
    let as_path = Path::new(command);
    if as_path.is_absolute() {
        return match as_path.parent() {
            Some(folder) if crate::programs::runnable(as_path) => Where::In(folder.to_path_buf()),
            _ => Where::Missing,
        };
    }
    if command.contains('/') {
        return Where::Missing;
    }
    let known = KNOWN
        .iter()
        .filter_map(|folder| match folder.strip_prefix("~/") {
            Some(under) => home.map(|home| home.join(under)),
            None => Some(PathBuf::from(folder)),
        });
    named
        .map(Path::to_path_buf)
        .into_iter()
        .chain(known)
        .find(|folder| folder.is_absolute() && crate::programs::runnable(&folder.join(command)))
        .map_or(Where::Missing, Where::In)
}

/// **The words for a plugin that is missing**, as Check the cluster says them.
#[must_use]
pub fn needs(command: &str) -> String {
    format!(
        "Needs {}, not found. Your kubeconfig signs in with it, and purlis looks in the usual \
         install folders only. Name the folder it is in.",
        crate::shown::short(command)
    )
}

#[cfg(test)]
mod tests;
