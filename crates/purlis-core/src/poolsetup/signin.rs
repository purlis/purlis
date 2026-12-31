// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The person's yes to the program a context signs in with.** A kubeconfig may name a program
//! that kubectl starts, as the person, on every run that reaches the cluster. purlis starts none on
//! a context until the person has seen what it is and said yes.
//!
//! - **What is asked** ([`asked`]): the program's whole path, its arguments, its variables, and how
//!   the cluster is reached ([`Question`]). It holds no window words: whoever asks says it.
//! - **What isn't shown**: the value of an argument whose name says token, password, secret or key,
//!   and of every variable but those that make a program load other code. The question marks each,
//!   and [`value`] answers one at a time. A user name or password inside an address is left out of
//!   both.
//! - **What is kept** ([`confirm`]): on this machine alone, one digest for each part, keyed by a
//!   key of this machine's own, never the parts themselves. The kubeconfig's path is one of the
//!   parts. Any part that changes asks again, and says which ([`Question::changed`]).
//! - **A yes is to what was shown**: it names the question it answers ([`Yes`]), so a kubeconfig
//!   that changed between the two is asked about again.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::plugin::Wanted;

/// The yeses given, in the config home's own folder.
pub const FILE: &str = "sign-in-programs.json";

/// The key their digests are made with, beside it.
pub const KEY: &str = "sign-in-programs.key";

const KEY_BYTES: usize = 32;

/// The most yeses kept, the newest first: one that falls off is asked for again.
const MOST_KEPT: usize = 40;

/// **What a context signs in with, whole**: the kubeconfig it is in, the program as it was found,
/// and what the kubeconfig says of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignsIn {
    pub kubeconfig: PathBuf,
    pub context: String,
    /// The program's whole path, as a run of kubectl finds it.
    pub program: PathBuf,
    pub wanted: Wanted,
}

/// One part of a sign-in, as a changed one is named.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Part {
    Kubeconfig,
    Context,
    Program,
    Arguments,
    Variables,
    Server,
    Proxy,
    Certificate,
    CertificateName,
    CertificateCheck,
}

const PARTS: [Part; 10] = [
    Part::Kubeconfig,
    Part::Context,
    Part::Program,
    Part::Arguments,
    Part::Variables,
    Part::Server,
    Part::Proxy,
    Part::Certificate,
    Part::CertificateName,
    Part::CertificateCheck,
];

/// Text to show, and whether a value that isn't shown follows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Shown {
    pub text: String,
    pub hidden: bool,
}

/// A variable the program is handed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Variable {
    pub name: String,
    pub value: Shown,
}

/// **What the person is asked**, each text safe to show on one line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Question {
    /// Names exactly this question, for [`Yes::Shown`]: a digest, which says nothing of it.
    pub id: String,
    pub context: String,
    pub kubeconfig: String,
    pub program: String,
    pub arguments: Vec<Shown>,
    pub variables: Vec<Variable>,
    pub server: Option<String>,
    pub proxy: Option<String>,
    pub certificate: Option<String>,
    /// The name the server's certificate is checked for, where it isn't the server's own.
    pub certificate_name: Option<String>,
    /// Whether the server's certificate isn't checked.
    pub unchecked: bool,
    /// What changed since the person last said yes. Empty where they never did.
    pub changed: Vec<Part>,
}

/// What a yes answers.
#[derive(Debug, Clone, Copy)]
pub enum Yes<'a> {
    /// The question shown, by its [`Question::id`].
    Shown(&'a str),
    /// The program, by its whole path.
    Named(&'a Path),
}

/// A value the question didn't show, by its place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Which {
    Argument(usize),
    Variable(usize),
}

/// Why nothing was kept or answered.
#[derive(Debug)]
pub enum Not {
    /// What was answered isn't what the kubeconfig says now.
    Changed,
    /// The path named isn't the program's.
    AnotherProgram,
    /// There is no hidden value at that place.
    NoValue,
    /// The key or the file could not be read or written.
    Unkept(std::io::Error),
}

impl From<std::io::Error> for Not {
    fn from(why: std::io::Error) -> Not {
        Not::Unkept(why)
    }
}

/// A yes, as it is kept: a digest of each part, in [`PARTS`]' order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Kept(Vec<String>);

impl Kept {
    fn of(&self, part: Part) -> Option<&String> {
        let at = PARTS.iter().position(|one| *one == part)?;
        self.0.get(at)
    }

    fn same(&self, other: &Kept, part: Part) -> bool {
        self.of(part).is_some() && self.of(part) == other.of(part)
    }

    fn changed_from(&self, other: &Kept) -> Vec<Part> {
        PARTS
            .into_iter()
            .filter(|part| !self.same(other, *part))
            .collect()
    }
}

#[derive(Serialize, Deserialize)]
struct Held {
    version: u32,
    programs: Vec<Kept>,
}

/// **The question for `signs_in`**, or none where the person said yes to all of it.
pub fn asked(config: &Path, signs_in: &SignsIn) -> Result<Option<Question>, Not> {
    let key = key(config)?;
    let now = digests(&key, signs_in);
    let before = read(config);
    if before.contains(&now) {
        return Ok(None);
    }
    Ok(Some(question(
        signs_in,
        id_of(&key, &now),
        changed(&before, &now),
    )))
}

/// **Whether the person said yes to all of `signs_in`.** No, where that can't be read.
#[must_use]
pub fn confirmed(config: &Path, signs_in: &SignsIn) -> bool {
    match key(config) {
        Ok(key) => read(config).contains(&digests(&key, signs_in)),
        Err(why) => {
            tracing::warn!("purlis: the yeses to sign-in programs can't be read: {why}");
            false
        }
    }
}

/// **Keeps the person's yes to `signs_in`**, where `yes` answers it as it is now.
pub fn confirm(config: &Path, signs_in: &SignsIn, yes: Yes<'_>) -> Result<(), Not> {
    let key = key(config)?;
    let now = digests(&key, signs_in);
    match yes {
        Yes::Shown(id) if id != id_of(&key, &now) => return Err(Not::Changed),
        Yes::Named(program) if program != signs_in.program => return Err(Not::AnotherProgram),
        Yes::Shown(_) | Yes::Named(_) => {}
    }
    keep(config, now)
}

/// **Keeps the yes already given to `said` for `copy` too**: the same context, as purlis itself
/// copied it for a pool. Refused where the person never said yes to `said`.
pub fn carry(config: &Path, said: &SignsIn, copy: &SignsIn) -> Result<(), Not> {
    if !confirmed(config, said) {
        return Err(Not::Changed);
    }
    let key = key(config)?;
    keep(config, digests(&key, copy))
}

/// **One value the question `id` didn't show**, for the person who asked to see it: safe to show on
/// one line, and still without a user name or password inside an address. The caller never logs or
/// keeps it.
pub fn value(config: &Path, signs_in: &SignsIn, id: &str, which: Which) -> Result<String, Not> {
    let key = key(config)?;
    if id != id_of(&key, &digests(&key, signs_in)) {
        return Err(Not::Changed);
    }
    let found = match which {
        Which::Argument(at) => arguments(&signs_in.wanted.args)
            .into_iter()
            .nth(at)
            .and_then(|(_, hidden)| hidden)
            .map(plainly),
        Which::Variable(at) => signs_in
            .wanted
            .env
            .get(at)
            .filter(|(name, value)| hides(name, value))
            .map(|(name, value)| {
                // A proxy's address is often written without its scheme.
                if name.to_ascii_lowercase().ends_with("proxy") {
                    address(value)
                } else {
                    plainly(value)
                }
            }),
    };
    found.ok_or(Not::NoValue)
}

fn question(signs_in: &SignsIn, id: String, changed: Vec<Part>) -> Question {
    let wanted = &signs_in.wanted;
    Question {
        id,
        context: plainly(&signs_in.context),
        kubeconfig: whole(&signs_in.kubeconfig.to_string_lossy()),
        program: whole(&signs_in.program.to_string_lossy()),
        arguments: arguments(&wanted.args)
            .into_iter()
            .map(|(text, hidden)| Shown {
                text: if text.is_empty() && hidden.is_some() {
                    String::new()
                } else {
                    plainly(text)
                },
                hidden: hidden.is_some(),
            })
            .collect(),
        variables: wanted
            .env
            .iter()
            .map(|(name, value)| Variable {
                name: plainly(name),
                value: if hides(name, value) {
                    Shown {
                        text: String::new(),
                        hidden: true,
                    }
                } else {
                    Shown {
                        text: plainly(value),
                        hidden: false,
                    }
                },
            })
            .collect(),
        server: wanted.server.as_deref().map(address),
        proxy: wanted.proxy.as_deref().map(address),
        certificate: wanted.certificate.as_deref().map(whole),
        certificate_name: wanted.certificate_name.as_deref().map(plainly),
        unchecked: wanted.unchecked,
        changed,
    }
}

/// Each argument as what is shown of it and the value that isn't, where there is one.
fn arguments(args: &[String]) -> Vec<(&str, Option<&str>)> {
    let mut follows = false;
    args.iter()
        .map(|arg| {
            let hidden = std::mem::take(&mut follows);
            // A hidden value may itself be a flag, where the one before it takes none.
            follows = arg.starts_with('-') && !arg.contains('=') && says_secret(arg);
            if hidden {
                return ("", Some(arg.as_str()));
            }
            match arg.split_once('=') {
                Some((name, value)) if !value.is_empty() && says_secret(name) => {
                    (&arg[..=name.len()], Some(value))
                }
                _ => (arg.as_str(), None),
            }
        })
        .collect()
}

fn says_secret(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    ["token", "password", "secret", "key"]
        .iter()
        .any(|word| name.contains(word))
}

/// Whether a variable's value isn't shown: every one but those that make a program find or load
/// other code. An empty value hides nothing.
fn hides(name: &str, value: &str) -> bool {
    const NAMES: [&str; 14] = [
        "PATH",
        "NODE_OPTIONS",
        "NODE_PATH",
        "CLASSPATH",
        "JAVA_HOME",
        "JAVA_TOOL_OPTIONS",
        "JDK_JAVA_OPTIONS",
        "_JAVA_OPTIONS",
        "BASH_ENV",
        "ENV",
        "SHELL",
        "CLOUDSDK_PYTHON",
        "CLOUDSDK_PYTHON_ARGS",
        "GCONV_PATH",
    ];
    const STARTS: [&str; 7] = ["PYTHON", "LD_", "DYLD_", "PERL", "RUBY", "GEM_", "BUNDLE_"];
    !value.is_empty()
        && !NAMES.contains(&name)
        && !STARTS.iter().any(|start| name.starts_with(start))
}

/// `text` on one line, whole, every character that isn't plain ASCII as its escape. For a path: an
/// `@` in one (`python@3.12`) is part of its name.
fn whole(text: &str) -> String {
    crate::shown::readable(text, usize::MAX)
}

/// [`whole`], with `...` for a user name, password or secret inside an address. Text that holds no
/// address is left as it is, so a context named `ada@team` is shown by its name.
fn plainly(text: &str) -> String {
    use crate::shown::addresses::{decoded, without_userinfo};
    if decoded(text).contains("://") {
        whole(&without_userinfo(text).replace('…', "..."))
    } else {
        whole(text)
    }
}

/// An address, which may be written without its scheme, so without its `://`.
fn address(text: &str) -> String {
    match text.rsplit_once('@') {
        Some((_, host)) if !text.contains("://") => whole(&format!("...@{host}")),
        _ => plainly(text),
    }
}

/// What changed since a yes: the parts that differ from the one given for this context of this
/// kubeconfig, or from one given for the same context elsewhere or renamed.
fn changed(before: &[Kept], now: &Kept) -> Vec<Part> {
    let here = before
        .iter()
        .find(|one| one.same(now, Part::Kubeconfig) && one.same(now, Part::Context));
    let moved = || before.iter().find(|one| one.same(now, Part::Context));
    let renamed = || {
        before
            .iter()
            .find(|one| one.changed_from(now) == [Part::Context])
    };
    here.or_else(moved)
        .or_else(renamed)
        .map(|one| one.changed_from(now))
        .unwrap_or_default()
}

fn digests(key: &[u8], signs_in: &SignsIn) -> Kept {
    use std::os::unix::ffi::OsStrExt;
    let wanted = &signs_in.wanted;
    let one = |value: &Option<String>| -> Vec<Vec<u8>> {
        value
            .iter()
            .map(|value| value.as_bytes().to_vec())
            .collect()
    };
    Kept(
        PARTS
            .into_iter()
            .map(|part| {
                let holds: Vec<Vec<u8>> = match part {
                    Part::Kubeconfig => vec![signs_in.kubeconfig.as_os_str().as_bytes().to_vec()],
                    Part::Context => vec![signs_in.context.as_bytes().to_vec()],
                    Part::Program => vec![signs_in.program.as_os_str().as_bytes().to_vec()],
                    Part::Arguments => wanted
                        .args
                        .iter()
                        .map(|arg| arg.as_bytes().to_vec())
                        .collect(),
                    Part::Variables => wanted
                        .env
                        .iter()
                        .flat_map(|(name, value)| {
                            [name.as_bytes().to_vec(), value.as_bytes().to_vec()]
                        })
                        .collect(),
                    Part::Server => one(&wanted.server),
                    Part::Proxy => one(&wanted.proxy),
                    Part::Certificate => one(&wanted.certificate),
                    Part::CertificateName => one(&wanted.certificate_name),
                    Part::CertificateCheck => vec![vec![u8::from(wanted.unchecked)]],
                };
                digest(key, &format!("{part:?}"), &holds)
            })
            .collect(),
    )
}

fn id_of(key: &[u8], of: &Kept) -> String {
    let parts: Vec<Vec<u8>> = of.0.iter().map(|one| one.as_bytes().to_vec()).collect();
    digest(key, "Question", &parts)
}

/// HMAC-SHA256 of `parts` under `key`, in hex: each by its length first, so no two lists read the
/// same, and all of them under `label`, so equal parts of two kinds don't either.
fn digest(key: &[u8], label: &str, parts: &[Vec<u8>]) -> String {
    use hmac::{KeyInit, Mac};
    let mut mac =
        hmac::Hmac::<sha2::Sha256>::new_from_slice(key).expect("HMAC takes a key of any length");
    for part in std::iter::once(label.as_bytes()).chain(parts.iter().map(Vec::as_slice)) {
        mac.update(&(part.len() as u64).to_be_bytes());
        mac.update(part);
    }
    crate::extension::hex(&mac.finalize().into_bytes())
}

fn key(config: &Path) -> std::io::Result<Vec<u8>> {
    let dir = crate::machine::dir(config);
    crate::secrets::key_file(&dir, &dir.join(KEY), KEY_BYTES)
}

/// The yeses kept, the newest first. None where the file can't be read or isn't one purlis wrote:
/// each is then asked for again.
fn read(config: &Path) -> Vec<Kept> {
    let path = crate::machine::dir(config).join(FILE);
    let text = match purlis_same_user::read_private_file(&path) {
        Ok(text) => text,
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
        Err(why) => {
            tracing::warn!("purlis: {} can't be read: {why}", path.display());
            return Vec::new();
        }
    };
    match serde_json::from_str::<Held>(&text) {
        Ok(held) if held.version == 1 => held.programs,
        _ => {
            tracing::warn!("purlis: {} isn't as purlis writes it", path.display());
            Vec::new()
        }
    }
}

/// Puts `yes` first, in place of the one given for the same context of the same kubeconfig.
fn keep(config: &Path, yes: Kept) -> Result<(), Not> {
    let _locked = crate::runners::lock(config);
    let mut programs = read(config);
    programs.retain(|one| !(one.same(&yes, Part::Kubeconfig) && one.same(&yes, Part::Context)));
    programs.insert(0, yes);
    programs.truncate(MOST_KEPT);
    let text = serde_json::to_string(&Held {
        version: 1,
        programs,
    })
    .map_err(std::io::Error::other)?;
    purlis_same_user::PrivateDirectory::open(&crate::machine::dir(config))
        .and_then(|folder| folder.replace_file(FILE, format!("{text}\n").as_bytes()))?;
    Ok(())
}

#[cfg(test)]
mod tests;
