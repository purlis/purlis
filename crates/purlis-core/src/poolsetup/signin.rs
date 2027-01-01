// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The person's yes to the program a context signs in with.** A kubeconfig may name a program
//! that kubectl starts, as the person, on every run that reaches the cluster. purlis starts none on
//! a context until the person has seen what it is and said yes.
//!
//! - **What is asked** ([`asked`]): the program's whole path, its arguments, its variables, and how
//!   the cluster is reached ([`Question`]). It holds no window words: whoever asks says it.
//! - **What isn't shown**: the value of an argument, a variable or a detail of the cluster whose name
//!   says it is a credential, of every other variable but those that make a program run or load
//!   something, and of any text that may hold an address with a user in it. The question marks each,
//!   and [`value`] answers one at a time, whole. Only text that is an address from end to end
//!   ([`address`]) has its user name and password left out, and is said to.
//! - **What is kept** ([`confirm`]): on this machine alone, one digest for each part, keyed by a
//!   key of this machine's own, never the parts themselves. The kubeconfig's path is one of the
//!   parts. Any part that changes asks again, and says which ([`Question::changed`]).
//! - **A yes is to what was shown**: it names the question it answers ([`Yes`]), so a kubeconfig
//!   that changed between the two is asked about again.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::plugin::Wanted;

pub mod address;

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
    /// The file the certificate is read from.
    CertificateFile,
    /// What the certificate is.
    Certificate,
    CertificateName,
    CertificateCheck,
    ActsAs,
    InteractiveMode,
    /// What the program is handed about its cluster.
    ClusterDetails,
}

const PARTS: [Part; 14] = [
    Part::Kubeconfig,
    Part::Context,
    Part::Program,
    Part::Arguments,
    Part::Variables,
    Part::Server,
    Part::Proxy,
    Part::CertificateFile,
    Part::Certificate,
    Part::CertificateName,
    Part::CertificateCheck,
    Part::ActsAs,
    Part::InteractiveMode,
    Part::ClusterDetails,
];

/// Text to show, and what of it isn't.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Shown {
    pub text: String,
    /// Whether a value that isn't shown follows it, which [`value`] answers.
    pub hidden: bool,
    /// Whether that value holds more than one word, so it may be more than a credential.
    pub several: bool,
    /// Whether a user name or password inside an address is left out of the text.
    pub left_out: bool,
    /// Whether the text is only the start of it, which [`value`] answers whole.
    pub cut: bool,
}

/// The most of a value that is shown before the person asks for all of it.
const MOST_SHOWN: usize = 500;

impl Shown {
    fn all_of(text: String) -> Shown {
        Shown {
            text,
            ..Shown::default()
        }
    }

    /// `text`, followed by `value`, which isn't shown.
    fn hiding(text: String, value: &str) -> Shown {
        Shown {
            text,
            hidden: true,
            several: holds_several_words(value),
            ..Shown::default()
        }
    }
}

/// A variable the program is handed, or a detail of its cluster.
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
    pub server: Option<Shown>,
    pub proxy: Option<Shown>,
    /// Whether the server is reached without encryption.
    pub unencrypted: bool,
    /// The file the server's certificate is checked against.
    pub certificate_file: Option<String>,
    /// The SHA-256 of the certificate, in hex: of the file's contents, or of what the kubeconfig
    /// holds itself.
    pub certificate: Option<String>,
    /// The name the server's certificate is checked for, where it isn't the server's own.
    pub certificate_name: Option<String>,
    /// Whether the server's certificate isn't checked.
    pub unchecked: bool,
    /// Whom the cluster is asked to take the person for, each as the kubeconfig names it (`as: ada`).
    pub acts_as: Vec<String>,
    /// Whether the program may ask the person itself (`interactiveMode`).
    pub interactive_mode: Option<String>,
    /// What the program is handed about its cluster beyond how it is reached, each by its place in
    /// what the kubeconfig holds. None where it is handed nothing of its cluster.
    pub cluster_details: Option<Vec<Variable>>,
    /// What changed since the person last said yes. Empty where they never did.
    pub changed: Vec<Part>,
}

/// How many characters of a question's id its short code is, and how many stand together.
const CODE: usize = 16;
const CODE_GROUP: usize = 4;

impl Question {
    /// **A short code for exactly this question**, made from all of its parts, for
    /// [`Yes::Named`]: a person types it, so what they read is what they say yes to.
    #[must_use]
    pub fn code(&self) -> String {
        code_of(&self.id)
    }
}

fn code_of(id: &str) -> String {
    let mut code = String::new();
    for (at, c) in id.chars().take(CODE).enumerate() {
        if at > 0 && at % CODE_GROUP == 0 {
            code.push('-');
        }
        code.push(c);
    }
    code
}

/// Whether `typed` is the code `code`, with its groups set apart or not.
fn is_code(typed: &str, code: &str) -> bool {
    let plain = |text: &str| text.replace('-', "").to_ascii_lowercase();
    plain(typed.trim()) == plain(code)
}

/// What a yes answers.
#[derive(Debug, Clone, Copy)]
pub enum Yes<'a> {
    /// The question shown, by its [`Question::id`].
    Shown(&'a str),
    /// The program by its whole path, and the code of the question that showed it
    /// ([`Question::code`]).
    Named { program: &'a Path, code: &'a str },
}

/// A value the question didn't show, by its place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Which {
    Argument(usize),
    Variable(usize),
    /// A detail of the cluster ([`Question::cluster_details`]).
    Detail(usize),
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
        Yes::Named { program, .. } if program != signs_in.program => {
            return Err(Not::AnotherProgram);
        }
        Yes::Named { code, .. } if !is_code(code, &code_of(&id_of(&key, &now))) => {
            return Err(Not::Changed);
        }
        Yes::Shown(_) | Yes::Named { .. } => {}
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

/// **One value the question `id` didn't show whole**, for the person who asked to see it: all of it,
/// safe to show on one line. Only one that is an address from end to end has its user name and
/// password left out, and says so. The caller never logs or keeps it.
pub fn value(config: &Path, signs_in: &SignsIn, id: &str, which: Which) -> Result<Shown, Not> {
    let key = key(config)?;
    if id != id_of(&key, &digests(&key, signs_in)) {
        return Err(Not::Changed);
    }
    let wanted = &signs_in.wanted;
    let row = match which {
        Which::Argument(at) => arguments(&wanted.args).into_iter().nth(at),
        Which::Variable(at) => variables(&wanted.env)
            .into_iter()
            .nth(at)
            .map(|(_, row)| row),
        Which::Detail(at) => wanted
            .cluster_details
            .as_ref()
            .and_then(|details| cluster_details(details).into_iter().nth(at))
            .map(|(_, row)| row),
    };
    row.and_then(|row| row.asked_for).ok_or(Not::NoValue)
}

fn question(signs_in: &SignsIn, id: String, changed: Vec<Part>) -> Question {
    let wanted = &signs_in.wanted;
    let all = |text: &Option<String>| text.as_deref().map(whole);
    let server = wanted.server.as_deref().map(address::server);
    // One that can't be read as an address is refused before it is asked about.
    let reached = |read: &Option<address::Address>| match read {
        Some(read) => Shown {
            left_out: read.left_out,
            ..Shown::all_of(whole(&read.text))
        },
        None => Shown {
            left_out: true,
            ..Shown::default()
        },
    };
    let named = |rows: Vec<(String, Row)>| {
        rows.into_iter()
            .map(|(name, row)| Variable {
                name: whole(&name),
                value: row.shown,
            })
            .collect()
    };
    Question {
        id,
        context: whole(&signs_in.context),
        kubeconfig: whole(&signs_in.kubeconfig.to_string_lossy()),
        program: whole(&signs_in.program.to_string_lossy()),
        arguments: arguments(&wanted.args)
            .into_iter()
            .map(|row| row.shown)
            .collect(),
        variables: named(variables(&wanted.env)),
        unencrypted: server.iter().flatten().any(address::unencrypted),
        server: server.as_ref().map(reached),
        proxy: wanted
            .proxy
            .as_deref()
            .map(|text| reached(&address::proxy(text))),
        certificate_file: all(&wanted.certificate_file),
        certificate: all(&wanted.certificate),
        certificate_name: all(&wanted.certificate_name),
        unchecked: wanted.unchecked,
        acts_as: wanted
            .acts_as
            .iter()
            .map(|(name, value)| whole(&format!("{name}: {value}")))
            .collect(),
        interactive_mode: all(&wanted.interactive_mode),
        cluster_details: wanted
            .cluster_details
            .as_ref()
            .map(|details| named(cluster_details(details))),
        changed,
    }
}

/// One text of the question: what is shown of it, and what [`value`] answers where that isn't all.
struct Row {
    shown: Shown,
    asked_for: Option<Shown>,
}

/// `name` and the `value` it is handed, the value hidden where `secret` or where it may hold an
/// address with a user in it. `bare` is whether the value may be an address without its scheme.
fn row(name: &str, value: &str, secret: bool, bare: bool) -> Row {
    let read = address::whole_address(value, bare);
    let left_out = read.as_ref().is_some_and(|read| read.left_out);
    let text = read.map_or_else(|| value.to_owned(), |read| read.text);
    let all = |text: &str| Shown {
        left_out,
        ..Shown::all_of(whole(text))
    };
    let hidden = secret || address::may_hold_a_secret(&text);
    let named = all(&format!("{name}{text}"));
    if hidden && name.len() <= MOST_SHOWN {
        return Row {
            // No name is no text: `whole` would write it as an empty value.
            shown: Shown::hiding(
                if name.is_empty() {
                    String::new()
                } else {
                    whole(name)
                },
                value,
            ),
            asked_for: Some(all(&text)),
        };
    }
    if hidden {
        return Row {
            shown: Shown::hiding(String::new(), value),
            asked_for: Some(named),
        };
    }
    // Every character of it is plain ASCII now, so it is cut between two of them.
    match named.text.get(..MOST_SHOWN) {
        Some(start) if named.text.len() > MOST_SHOWN => Row {
            shown: Shown {
                cut: true,
                ..Shown::all_of(start.to_owned())
            },
            asked_for: Some(named),
        },
        _ => Row {
            shown: named,
            asked_for: None,
        },
    }
}

fn variables(env: &[(String, String)]) -> Vec<(String, Row)> {
    env.iter()
        .map(|(name, value)| {
            // A proxy's address is often written without its scheme.
            let bare = name.to_ascii_lowercase().ends_with("proxy");
            let hidden = !value.is_empty() && hides(name);
            (name.clone(), row("", value, hidden, bare))
        })
        .collect()
}

/// Each value `details` holds, by its place in it: `audience`, `sign-in.scopes.0`. A name that says
/// a credential hides all that is under it.
fn cluster_details(details: &serde_json::Value) -> Vec<(String, Row)> {
    use serde_json::Value;
    fn under(place: &str, name: &str) -> String {
        if place.is_empty() {
            name.to_owned()
        } else {
            format!("{place}.{name}")
        }
    }
    fn add(rows: &mut Vec<(String, Row)>, place: String, value: &Value, secret: bool) {
        match value {
            Value::Object(held) if !secret && !held.is_empty() => {
                for (name, value) in held {
                    add(rows, under(&place, name), value, says_credential(name));
                }
            }
            Value::Array(held) if !secret && !held.is_empty() => {
                for (at, value) in held.iter().enumerate() {
                    add(rows, under(&place, &at.to_string()), value, false);
                }
            }
            Value::Null if place.is_empty() => {}
            Value::String(text) => {
                let hidden = secret && !text.is_empty();
                rows.push((place, row("", text, hidden, false)));
            }
            other => rows.push((place, row("", &other.to_string(), secret, false))),
        }
    }
    let mut rows = Vec::new();
    add(&mut rows, String::new(), details, false);
    rows
}

/// Each argument, as it is shown.
fn arguments(args: &[String]) -> Vec<Row> {
    let mut follows = false;
    args.iter()
        .map(|arg| {
            // A hidden value may itself be a flag, where the one before it takes none.
            let hidden = std::mem::take(&mut follows);
            let is_name = |text: &str| !text.contains(|c: char| c.is_whitespace() || c == ':');
            // A header written with its flag (`-HAuthorization: …`), which has no name of its own.
            let header = arg.strip_prefix("-H").filter(|value| !value.is_empty());
            follows = header.is_none()
                && arg.starts_with('-')
                && !arg.contains('=')
                && is_name(arg)
                && names_a_credential(arg);
            if hidden {
                return row("", arg, true, false);
            }
            if let Some(value) = header {
                let set_apart = usize::from(value.starts_with('='));
                return row(&arg[..2 + set_apart], &value[set_apart..], true, false);
            }
            match arg.split_once('=') {
                Some((name, value)) if is_name(name) => {
                    let secret = !value.is_empty() && names_a_credential(name);
                    row(&arg[..=name.len()], value, secret, false)
                }
                // A flag that says a credential, with more than a name in it: `--token:abc`.
                _ => {
                    let secret = arg.starts_with('-') && !is_name(arg) && says_credential(arg);
                    row("", arg, secret, false)
                }
            }
        })
        .collect()
}

/// Whether an argument named `name` is handed a credential: `-p` is a password's short name, and a
/// header (`-H`) is how one is often sent.
fn names_a_credential(name: &str) -> bool {
    matches!(name, "-p" | "-H" | "--header") || says_credential(name)
}

fn says_credential(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    [
        "token",
        "passw",
        "passphrase",
        "secret",
        "key",
        "credential",
        "auth",
        "jwt",
        "bearer",
    ]
    .iter()
    .any(|word| name.contains(word))
}

/// Whether a value holds more than one word, or what a shell reads as more than one: such a value
/// may do more than sign in.
fn holds_several_words(value: &str) -> bool {
    value.contains(|c: char| c.is_whitespace() || "\"';|&$`()<>".contains(c))
}

/// Whether the value of the variable `name` isn't shown: every one but those that make a program run
/// or load something, and those too where the name says a credential.
fn hides(name: &str) -> bool {
    /// Shown by their whole name, whatever it says: each is a path to what a program loads.
    const NAMED: [&str; 2] = ["AWS_CONFIG_FILE", "AWS_SHARED_CREDENTIALS_FILE"];
    const NAMES: [&str; 21] = [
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
        "KUBECONFIG",
        "SSH_ASKPASS",
        "OPENSSL_CONF",
        "BROWSER",
        "PAGER",
        "EDITOR",
        "VISUAL",
    ];
    const STARTS: [&str; 9] = [
        "PYTHON",
        "LD_",
        "DYLD_",
        "PERL",
        "RUBY",
        "GEM_",
        "BUNDLE_",
        "GIT_",
        "BASH_FUNC_",
    ];
    const ENDS: [&str; 8] = [
        "_COMMAND",
        "_CONFIG",
        "_CONFIG_FILE",
        "_FILE",
        "_PATH",
        "_HOME",
        "_OPTIONS",
        "_OPTS",
    ];
    if NAMED.contains(&name) {
        return false;
    }
    // `BUNDLE_<host>`, each dot of the host as two underscores, is that host's sign-in, and git's
    // own settings by variable may hold a header it sends.
    let a_sign_in = (name.starts_with("BUNDLE_") && name.contains("__"))
        || name.starts_with("GIT_CONFIG_VALUE_");
    let loads = NAMES.contains(&name)
        || STARTS.iter().any(|start| name.starts_with(start))
        || ENDS.iter().any(|end| name.ends_with(end));
    a_sign_in || says_credential(name) || !loads
}

/// `text` on one line, whole, every character that isn't plain ASCII as its escape.
fn whole(text: &str) -> String {
    crate::shown::readable(text, usize::MAX)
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
    let pairs = |of: &[(String, String)]| -> Vec<Vec<u8>> {
        of.iter()
            .flat_map(|(name, value)| [name.as_bytes().to_vec(), value.as_bytes().to_vec()])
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
                    Part::Variables => pairs(&wanted.env),
                    Part::Server => one(&wanted.server),
                    Part::Proxy => one(&wanted.proxy),
                    Part::CertificateFile => one(&wanted.certificate_file),
                    Part::Certificate => one(&wanted.certificate),
                    Part::CertificateName => one(&wanted.certificate_name),
                    Part::CertificateCheck => vec![vec![u8::from(wanted.unchecked)]],
                    Part::ActsAs => pairs(&wanted.acts_as),
                    Part::InteractiveMode => one(&wanted.interactive_mode),
                    Part::ClusterDetails => wanted
                        .cluster_details
                        .iter()
                        .map(|details| in_order(details).to_string().into_bytes())
                        .collect(),
                };
                digest(key, &format!("{part:?}"), &holds)
            })
            .collect(),
    )
}

/// `value` with the names in it in one order, so the same details written in another are the same.
fn in_order(value: &serde_json::Value) -> serde_json::Value {
    use serde_json::Value;
    match value {
        Value::Object(held) => {
            let mut names: Vec<_> = held.iter().collect();
            names.sort_by_key(|(name, _)| *name);
            names
                .into_iter()
                .map(|(name, value)| (name.clone(), in_order(value)))
                .collect()
        }
        Value::Array(held) => held.iter().map(in_order).collect(),
        other => other.clone(),
    }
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
