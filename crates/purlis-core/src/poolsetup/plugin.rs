// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A kubeconfig's credential plugin** (#7192, #7191): the command a context signs in with
//! (`users[].user.exec.command`, as `gke-gcloud-auth-plugin` is), where it is found, and, where
//! it isn't, a folder the person names.
//!
//! The plugin's command, arguments and variables are read from the chosen context's `exec`, through
//! `kubectl config view`. Of what that answers only [`Wanted`] is kept: never the user's own token or
//! keys. An `exec`'s arguments and values are in it, so [`super::signin`] says which of them are
//! shown. It is looked for in the known install folders ([`KNOWN`]), then in the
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
    /// The file the server's certificate is checked against, where the kubeconfig names one.
    pub certificate_file: Option<String>,
    /// The SHA-256 of the certificate it is checked against, in hex: of that file's contents, or of
    /// what the kubeconfig holds itself, so both ways of naming one certificate read the same.
    pub certificate: Option<String>,
    /// The name the server's certificate is checked for, where it isn't the server's own.
    pub certificate_name: Option<String>,
    /// Whether the server's certificate isn't checked.
    pub unchecked: bool,
    /// Whom the cluster is asked to take the person for: each of `as`, `as-uid`, `as-groups` and
    /// `as-user-extra`, by its name in the kubeconfig.
    pub acts_as: Vec<(String, String)>,
    /// Whether the program may ask the person itself.
    pub interactive_mode: Option<String>,
    /// What the kubeconfig has kubectl hand the program about its cluster, as written: the `exec`
    /// extension of the cluster ([`EXEC_EXTENSION`]), `Null` where it has none. `None` where the
    /// program is handed nothing of its cluster (`provideClusterInfo`).
    pub cluster_details: Option<Value>,
}

/// The cluster's extension whose content kubectl hands a program in `KUBERNETES_EXEC_INFO`.
pub const EXEC_EXTENSION: &str = "client.authentication.k8s.io/exec";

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
    /// It signs in the old way (`auth-provider`), and names its program there (`cmd-path`), outside
    /// `exec`.
    OldWay,
    /// Its server's or proxy's address can't be read as one ([`super::signin::address`]), so the
    /// person couldn't be shown where it leads.
    Address,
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
    if view
        .pointer("/users/0/user/auth-provider/config/cmd-path")
        .is_some()
    {
        return Err(Unusable::OldWay);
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
    let reached = |key: &str| text(cluster(key)).filter(|text| !text.is_empty());
    let (server, proxy) = (reached("server"), reached("proxy-url"));
    if server
        .as_deref()
        .is_some_and(|text| super::signin::address::server(text).is_none())
        || proxy
            .as_deref()
            .is_some_and(|text| super::signin::address::proxy(text).is_none())
    {
        return Err(Unusable::Address);
    }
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
        server,
        proxy,
        certificate_file: text(cluster("certificate-authority")).filter(|file| !file.is_empty()),
        certificate: text(cluster("certificate-authority-data"))
            .filter(|data| !data.is_empty())
            .map(|data| {
                use base64::Engine as _;
                let held = base64::engine::general_purpose::STANDARD.decode(&data);
                sha256(&held.unwrap_or_else(|_| data.into_bytes()))
            }),
        certificate_name: text(cluster("tls-server-name")),
        unchecked: cluster("insecure-skip-tls-verify").and_then(Value::as_bool) == Some(true),
        acts_as: acts_as(view.pointer("/users/0/user")),
        interactive_mode: text(exec.get("interactiveMode")),
        cluster_details: (exec.get("provideClusterInfo").and_then(Value::as_bool) == Some(true))
            .then(|| {
                list(cluster("extensions"))
                    .iter()
                    .rfind(|one| text(one.get("name")).as_deref() == Some(EXEC_EXTENSION))
                    .and_then(|one| one.get("extension"))
                    .cloned()
                    .unwrap_or_default()
            }),
    }))
}

/// The SHA-256 of `bytes`, in hex.
pub(super) fn sha256(bytes: &[u8]) -> String {
    use sha2::Digest as _;
    crate::extension::hex(&sha2::Sha256::digest(bytes))
}

/// Whom a kubeconfig's `user` has the cluster take the person for.
fn acts_as(user: Option<&Value>) -> Vec<(String, String)> {
    let field = |name: &str| user.and_then(|user| user.get(name));
    let one = |name: &str| text(field(name)).map(|value| (name.to_owned(), value));
    let each = |name: String, values: Option<&Value>| -> Vec<(String, String)> {
        list(values)
            .iter()
            .filter_map(|value| text(Some(value)))
            .map(|value| (name.clone(), value))
            .collect()
    };
    one("as")
        .into_iter()
        .chain(one("as-uid"))
        .chain(each("as-groups".into(), field("as-groups")))
        .chain(
            field("as-user-extra")
                .and_then(Value::as_object)
                .into_iter()
                .flatten()
                .flat_map(|(name, values)| each(format!("as-user-extra {name}"), Some(values))),
        )
        .collect()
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
