// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A pool's code settings** (D3 of the code-to-runners design, #9342): how its code goes to
//! its runners, set by the person for each pool on this machine.
//!
//! - **They live in [`FILE`], beside `runners.json`, keyed by pool name**, never as rows of
//!   `runners.json`: a purlis that meets a key it does not know in a pool's row refuses the
//!   whole file, and this file it never reads, as [`crate::runners::NOT_WARMED_FILE`].
//! - **The file is this user's alone**, `0600` in the config home's own folder, written whole
//!   under `runners.json.lock`, and denied to chats, reading and writing: no chat reads or sets
//!   a pool's code settings (ADR 0067 as amended 2026-12-10).
//! - **Each key is read on its own** ([`NotRead`]): an unknown key or a bad value costs only that
//!   key, which acts on its safe value and is said not read. **A file that cannot be read**
//!   makes every pool act on safe values, and says so ([`File::Unreadable`]). **A file from a
//!   newer purlis** is read where its keys are known, and says so ([`File::Newer`]).
//! - **A pool's entry goes with the pool**, as it is removed and again as a pool is added under
//!   its name ([`forget_locked`]), so an old name added again starts from defaults whatever a
//!   removal that could not read the file, an older purlis or a restore left. A rename carries
//!   the entry ([`rename_locked`]); its caller arrives with pool rename.
//! - **The file is read and written to at most [`AT_MOST`]**, never through a link.
//! - **A pool's Code group in force** ([`view`], #9343) is each code setting and both code limits,
//!   each with where its value comes from, as the Pool page and `purlis pool code` show it; a chat
//!   is shown [`defaults`]. **Reset** ([`reset`]) writes a file that cannot be read anew, every
//!   pool on its defaults, and never touches a newer purlis's.
//!
//! Each key ([`KEYS`]) arrives with its behaviour, the first `codeTries` ([`CODE_TRIES`]), and is
//! set with [`set`] and returned to its default with [`reset_key`] (#9346).

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::Value;

/// **The file of every pool's code settings**, in the config home's own folder.
pub const FILE: &str = "pool-code.json";

/// The version this build writes and reads whole.
const VERSION: u64 = 1;

/// **The most the file is read to, and written to.** A pool's entry is some hundreds of bytes,
/// so some thousands of pools; `read_private_file`'s 64 KiB is a credential's.
pub(crate) const AT_MOST: u64 = 1024 * 1024;

/// **A key of a pool's entry**: its name in the file, its value where the person set none, the
/// value it acts on where it could not be read, and the values it accepts.
#[derive(Debug, Clone, Copy)]
pub struct Key {
    pub name: &'static str,
    /// Its name in plain words, as the Pool page's Code group and `purlis pool code` say it.
    pub plain: &'static str,
    /// What it does, in a sentence or two, under its control on the Pool page.
    pub help: &'static str,
    /// The values it takes, in words: "a whole number from 1 to 10".
    pub takes: &'static str,
    pub default: fn() -> Value,
    /// Where the default would widen what goes to a runner, the narrower value; otherwise the
    /// default.
    pub safe: fn() -> Value,
    pub accepts: fn(&Value) -> bool,
    /// Every value its control offers, in order.
    pub choices: fn() -> Vec<Value>,
    /// **Why its default is what it is** (D3, R-036), in the shape of a limit's.
    pub measured: crate::poollimits::Measurement,
}

/// **Every key this build reads**, each shipped with its behaviour.
pub const KEYS: &[Key] = &[CODE_TRIES];

/// Every key this build reads (G1, #9361): not yet.
pub const READ: &[Key] = KEYS;

/// **Where a pool's history comes from**, as it acts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeSource {
    Link,
    Auto,
}

/// **The bounds `auto` weighs the forge by** (D4.0).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ForgeBounds {
    pub floor_mib: u64,
    pub margin: f64,
}

/// **A pool's `codeSource`**, as it acts.
#[derive(Debug, Clone, PartialEq)]
pub struct SourceInForce {
    pub acts: CodeSource,
    pub set: InForce,
    pub held_to_link_by: Option<&'static str>,
}

/// **`codeTries`: the most tries of a code send** (D8 of the code-to-runners design, #9346): how
/// many times a chat's code is sent to the pool's runner before the send fails. All the tries
/// together, waits included, fit within Longest code send. Its safe value is its default, since fewer tries protects nothing.
pub const CODE_TRIES: Key = Key {
    name: "codeTries",
    plain: "Most tries of a code send",
    help: "How many times purlis sends a chat's code to this pool's runner before it gives up, \
           when the link drops during a send. Each try waits for the link to be back first. All \
           the tries together, waits included, fit within Longest code send.",
    takes: "a whole number from 1 to 10",
    default: || Value::from(3),
    safe: || Value::from(3),
    accepts: |value| value.as_u64().is_some_and(|n| (1..=10).contains(&n)),
    choices: || (1..=10).map(Value::from).collect(),
    measured: crate::poollimits::Measurement {
        on: "not measured: the drop that started the code-to-runners effort on 2026-12-09 \
             (#9337) was seen once, not timed",
        found: "none yet; P0b's reproductions and measurements (#9340, #9341) give the number",
        chosen_because: "stated, not measured: three tries ride out a link that drops twice in \
                         one send, and all tries together, waits included, fit within Longest \
                         code send",
    },
};

/// **What became of the file as it was read.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum File {
    /// Not there: every pool is on its defaults.
    Absent,
    /// Read, at the version this build writes.
    Read,
    /// It could not be read, or is not as purlis writes it, with why: every pool acts on safe
    /// values. The why names the file by its name, never by where it is.
    Unreadable(String),
    /// Written by a newer purlis: read where its keys are known.
    Newer { version: u64 },
}

/// **Why one key of a pool's entry was not read.**
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotRead {
    /// This build does not know the key.
    UnknownKey,
    /// The key is known and its value is not one it accepts.
    BadValue,
    /// The pool's entry is not a table of keys, so none of its keys was read.
    NotAnEntry,
}

/// **Where a key's value in force comes from.**
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// The person set none.
    Default,
    /// The person set it.
    Person,
    /// It could not be read, so it acts on its safe value.
    CouldNotBeRead(NotRead),
    /// The file could not be read, so it acts on its safe value.
    FileUnreadable,
}

impl Source {
    /// Where the value comes from, in the words the Pool page and `purlis pool code` say it.
    #[must_use]
    pub fn said(self) -> &'static str {
        match self {
            Source::Default => "the default",
            Source::Person => "set by you",
            Source::CouldNotBeRead(_) => "could not be read, so purlis uses its safe value",
            Source::FileUnreadable => "the file could not be read, so purlis uses its safe value",
        }
    }
}

/// **A key's value in force**, and where it comes from.
#[derive(Debug, Clone, PartialEq)]
pub struct InForce {
    pub value: Value,
    pub from: Source,
}

/// One pool's entry as read.
#[derive(Debug, Clone, Default)]
struct Entry {
    set: BTreeMap<String, Value>,
    not_read: BTreeMap<String, NotRead>,
    not_an_entry: bool,
}

/// **Every pool's code settings, as read from [`FILE`].**
#[derive(Debug, Clone)]
pub struct PoolCodes {
    /// What became of the file.
    pub file: File,
    keys: &'static [Key],
    pools: BTreeMap<String, Entry>,
}

impl PoolCodes {
    /// Pool `pool`'s value in force for the key named `key`, and where it comes from; `None` for
    /// a key this build does not know.
    pub fn in_force(&self, pool: &str, key: &str) -> Option<InForce> {
        let key = self.keys.iter().find(|known| known.name == key)?;
        let safe = |from| {
            Some(InForce {
                value: (key.safe)(),
                from,
            })
        };
        if matches!(self.file, File::Unreadable(_)) {
            return safe(Source::FileUnreadable);
        }
        let Some(entry) = self.pools.get(pool) else {
            return Some(InForce {
                value: (key.default)(),
                from: Source::Default,
            });
        };
        if entry.not_an_entry {
            return safe(Source::CouldNotBeRead(NotRead::NotAnEntry));
        }
        if let Some(why) = entry.not_read.get(key.name) {
            return safe(Source::CouldNotBeRead(*why));
        }
        Some(match entry.set.get(key.name) {
            Some(value) => InForce {
                value: value.clone(),
                from: Source::Person,
            },
            None => InForce {
                value: (key.default)(),
                from: Source::Default,
            },
        })
    }

    /// Not yet (#9361).
    pub fn forge_bounds(&self, _pool: &str) -> Option<ForgeBounds> {
        todo!("G1, #9361")
    }

    /// Not yet (#9361).
    pub fn code_source(&self, _pool: &str) -> SourceInForce {
        todo!("G1, #9361")
    }

    /// The keys of pool `pool`'s entry that were not read, and why, by name. A key of a newer
    /// purlis is not among them: [`File::Newer`] says why it is not read.
    pub fn not_read(&self, pool: &str) -> Vec<(String, NotRead)> {
        self.pools.get(pool).map_or_else(Vec::new, |entry| {
            entry
                .not_read
                .iter()
                .map(|(key, why)| (key.clone(), *why))
                .collect()
        })
    }
}

/// **Every pool's code settings**, as this build reads them.
pub fn read(config_root: &Path) -> PoolCodes {
    read_with(config_root, KEYS)
}

/// [`read`], for the keys `keys`.
pub(crate) fn read_with(config_root: &Path, keys: &'static [Key]) -> PoolCodes {
    let (file, pools) = match raw(config_root) {
        Raw::Absent => (File::Absent, BTreeMap::new()),
        Raw::Unreadable(why) => {
            tracing::warn!(
                "purlis could not read {}: {why}, so every pool's code settings are on safe values",
                crate::machine::dir(config_root).join(FILE).display()
            );
            (File::Unreadable(why), BTreeMap::new())
        }
        Raw::Read { version, whole } => {
            let newer = version > VERSION;
            let pools = whole
                .get("pools")
                .and_then(Value::as_object)
                .into_iter()
                .flatten()
                .map(|(pool, entry)| (pool.clone(), entry_of(entry, keys, newer)))
                .collect();
            let file = if newer {
                File::Newer { version }
            } else {
                File::Read
            };
            (file, pools)
        }
    };
    PoolCodes { file, keys, pools }
}

/// One pool's entry, each key on its own. In a newer file, a key this build does not know is
/// the newer purlis's, and is not counted against the entry.
fn entry_of(entry: &Value, keys: &[Key], newer: bool) -> Entry {
    let Some(fields) = entry.as_object() else {
        return Entry {
            not_an_entry: true,
            ..Entry::default()
        };
    };
    let mut read = Entry::default();
    for (name, value) in fields {
        match keys.iter().find(|key| key.name == name) {
            Some(key) if (key.accepts)(value) => {
                read.set.insert(name.clone(), value.clone());
            }
            Some(_) => {
                read.not_read.insert(name.clone(), NotRead::BadValue);
            }
            None if newer => {}
            None => {
                read.not_read.insert(name.clone(), NotRead::UnknownKey);
            }
        }
    }
    read
}

/// The file as it is on disk, before any key is read.
enum Raw {
    Absent,
    Unreadable(String),
    /// A table with a `version` this build reads, and its `pools` a table.
    Read {
        version: u64,
        whole: Value,
    },
}

fn raw(config_root: &Path) -> Raw {
    let path = crate::machine::dir(config_root).join(FILE);
    let text = match purlis_same_user::read_private_file_at_most(&path, AT_MOST) {
        Ok(text) => text,
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => return Raw::Absent,
        // The reason names the file, never where it is: the window shows it.
        Err(why) => {
            return Raw::Unreadable(why.to_string().replace(&path.display().to_string(), FILE));
        }
    };
    let not_as_written = || Raw::Unreadable("it is not as purlis writes it".to_owned());
    let Ok(whole) = serde_json::from_str::<Value>(&text) else {
        return not_as_written();
    };
    let Some(fields) = whole.as_object() else {
        return not_as_written();
    };
    let Some(version) = fields
        .get("version")
        .and_then(Value::as_u64)
        .filter(|version| *version >= 1)
    else {
        return not_as_written();
    };
    // A newer purlis may add a table beside `pools`; this one writes these two alone.
    let shaped = fields.get("pools").is_some_and(Value::is_object)
        && (version > VERSION || fields.len() == 2);
    if !shaped {
        return not_as_written();
    }
    Raw::Read { version, whole }
}

/// **Forgets pool `name`'s entry**, as its pool is removed and as a pool is added under the
/// name, so a pool added again under the name starts from defaults. Nothing where it has none; a file that cannot be read is left as it is,
/// and said, since what it holds is not known.
pub(crate) fn forget_locked(
    config_root: &Path,
    name: &str,
    locked: &crate::runners::Locked,
) -> std::io::Result<()> {
    change(config_root, locked, |pools| pools.remove(name).is_some())
}

/// **Carries pool `from`'s entry to `to`**, as the pool is renamed: whole, keys this build does
/// not know included, over any entry `to` had. Refused where the file cannot be read. Its
/// caller arrives with pool rename.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "its caller, pool rename, arrives after this file (#9342)"
    )
)]
pub(crate) fn rename_locked(
    config_root: &Path,
    from: &str,
    to: &str,
    locked: &crate::runners::Locked,
) -> std::io::Result<()> {
    change(config_root, locked, |pools| match pools.remove(from) {
        Some(entry) => {
            pools.insert(to.to_owned(), entry);
            true
        }
        None => false,
    })
}

/// Why a change of the file was not made.
enum Changed {
    /// The file could not be read, with why, naming it by its name alone.
    Unreadable(String),
    Io(std::io::Error),
}

/// [`change_locked`], in the words of an I/O error, naming where the file is.
fn change(
    config_root: &Path,
    locked: &crate::runners::Locked,
    how: impl FnOnce(&mut serde_json::Map<String, Value>) -> bool,
) -> std::io::Result<()> {
    change_locked(config_root, locked, how).map_err(|why| match why {
        Changed::Unreadable(why) => std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!(
                "purlis could not read {}: {why}",
                crate::machine::dir(config_root).join(FILE).display()
            ),
        ),
        Changed::Io(why) => why,
    })
}

/// Applies `how` to the file's `pools` and writes it whole, `0600`, where `how` changed them; a
/// file that is not there is an empty one, written only once `how` puts something in it. A newer
/// file keeps its version and everything this build does not know.
fn change_locked(
    config_root: &Path,
    _locked: &crate::runners::Locked,
    how: impl FnOnce(&mut serde_json::Map<String, Value>) -> bool,
) -> Result<(), Changed> {
    let mut whole = match raw(config_root) {
        Raw::Absent => serde_json::json!({"version": VERSION, "pools": {}}),
        Raw::Unreadable(why) => return Err(Changed::Unreadable(why)),
        Raw::Read { whole, .. } => whole,
    };
    let Some(pools) = whole.get_mut("pools").and_then(Value::as_object_mut) else {
        return Ok(());
    };
    if !how(pools) {
        return Ok(());
    }
    let text = format!("{whole:#}\n");
    if text.len() as u64 > AT_MOST {
        return Err(Changed::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!(
                "{FILE} would be longer than {AT_MOST} bytes, which purlis does not read, so it is \
                 left as it was"
            ),
        )));
    }
    purlis_same_user::PrivateDirectory::open(&crate::machine::dir(config_root))
        .and_then(|folder| folder.replace_file(FILE, text.as_bytes()))
        .map_err(Changed::Io)
}

/// **One value of a pool's Code group in force, and where it comes from** (design §2, #9343),
/// as the Pool page and `purlis pool code` say it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    /// Its key: in [`FILE`] for a code setting, in `runners.json` for a limit.
    pub key: &'static str,
    pub plain: &'static str,
    /// The value in force, in words.
    pub value: String,
    /// Where it comes from, in words.
    pub from: String,
    /// A limit, set with `purlis pool limit` and not here.
    pub limit: bool,
}

/// **Every value of a pool's Code group in force** (design §2): each code setting, then both code
/// limits, and what became of [`FILE`] as it was read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InForceView {
    pub file: File,
    pub values: Vec<Shown>,
}

/// **Pool `pool`'s Code group in force**, as this machine holds it; refused for a pool it does
/// not have.
pub fn view(config_root: &Path, pool: &str) -> Result<InForceView, String> {
    view_with(config_root, pool, KEYS)
}

/// [`view`], for the keys `keys`.
pub(crate) fn view_with(
    config_root: &Path,
    pool: &str,
    keys: &'static [Key],
) -> Result<InForceView, String> {
    let held = crate::runners::limits_held_of(config_root, pool).map_err(|why| why.to_string())?;
    let codes = read_with(config_root, keys);
    let mut values = settings_of(&codes, pool);
    values.extend(limits_of(&held.chosen, &held.refused));
    Ok(InForceView {
        file: codes.file,
        values,
    })
}

/// Each code setting of pool `pool` in force, as `codes` holds it.
fn settings_of(codes: &PoolCodes, pool: &str) -> Vec<Shown> {
    codes
        .keys
        .iter()
        .filter_map(|key| {
            let in_force = codes.in_force(pool, key.name)?;
            let from = in_force.from.said();
            Some(Shown {
                key: key.name,
                plain: key.plain,
                value: said(&in_force.value),
                from: from.to_owned(),
                limit: false,
            })
        })
        .collect()
}

/// Both code limits in force under `chosen`, `refused` the values of the pool's file its limits
/// can't be.
fn limits_of(
    chosen: &crate::poollimits::Chosen,
    refused: &[crate::poollimits::RefusedValue],
) -> Vec<Shown> {
    crate::poollimits::all()
        .iter()
        .filter(|limit| limit.group == crate::poollimits::Group::Code)
        .map(|limit| Shown {
            key: limit.key,
            plain: limit.plain,
            value: limit.unit.said(chosen.in_force(limit.id)),
            from: chosen.from_said(limit.id, refused).to_owned(),
            limit: true,
        })
        .collect()
}

/// **The Code group on purlis's defaults**, what a chat is shown: [`FILE`] is denied to it, and so
/// is the pool's own file of limits.
#[must_use]
pub fn defaults() -> InForceView {
    let codes = PoolCodes {
        file: File::Absent,
        keys: KEYS,
        pools: BTreeMap::new(),
    };
    let mut values = settings_of(&codes, "");
    values.extend(limits_of(&crate::poollimits::Chosen::default(), &[]));
    InForceView {
        file: File::Absent,
        values,
    }
}

/// **What Reset did** to [`FILE`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reset {
    /// It could not be read, and is written anew with every pool on its defaults.
    Fresh,
    /// It can be read, or is not there: nothing was done to it.
    Readable,
}

/// **Resets [`FILE`] where it cannot be read** (D3, #9343): written anew, `0600`, with every pool
/// on its defaults. A file from a newer purlis is never reset, and one that can be read is left
/// as it is.
pub fn reset(config_root: &Path) -> Result<Reset, String> {
    reset_locked(config_root, &crate::runners::lock(config_root))
}

fn reset_locked(config_root: &Path, _locked: &crate::runners::Locked) -> Result<Reset, String> {
    match raw(config_root) {
        Raw::Absent => Ok(Reset::Readable),
        Raw::Read { version, .. } if version > VERSION => Err(format!(
            "{FILE} was written by a newer purlis, so it is not reset: update purlis to read it all"
        )),
        Raw::Read { .. } => Ok(Reset::Readable),
        Raw::Unreadable(_) => {
            let fresh = serde_json::json!({"version": VERSION, "pools": {}});
            let folder = crate::machine::dir(config_root);
            purlis_same_user::PrivateDirectory::open(&folder)
                .and_then(|folder| folder.replace_file(FILE, format!("{fresh:#}\n").as_bytes()))
                .map_err(|why| format!("{FILE} was not written anew: {why}"))?;
            Ok(Reset::Fresh)
        }
    }
}

/// **`purlis pool code <pool> --reset`**: [`reset`] where the file cannot be read; else pool
/// `pool`'s code settings return to their defaults, its entry forgotten. A file from a newer
/// purlis is never reset, nor an entry in it forgotten.
pub fn reset_pool(config_root: &Path, pool: &str) -> Result<Reset, String> {
    let locked = crate::runners::lock(config_root);
    let reset = reset_locked(config_root, &locked)?;
    if reset == Reset::Readable {
        forget_locked(config_root, pool, &locked).map_err(|why| why.to_string())?;
    }
    Ok(reset)
}

/// **Sets pool `pool`'s code setting `key` to the value in the words `typed`** (#9346): the
/// person's own act, from the Pool page or `purlis pool code <pool> <key> <value>`. The words are
/// read as JSON where they are JSON, and as a word where they are not, so `5` is a number and
/// `link` a word. Refused, with nothing written, for a pool this machine does not have, a key this
/// build does not know, a value the key does not take, and a file that cannot be read. The file is
/// made where there is none; a newer purlis's keeps its version and every key this build does not
/// know.
pub fn set(config_root: &Path, pool: &str, key: &str, typed: &str) -> Result<(), String> {
    set_with(config_root, pool, key, typed, KEYS)
}

/// [`set`], for the keys `keys`.
pub(crate) fn set_with(
    config_root: &Path,
    pool: &str,
    key: &str,
    typed: &str,
    keys: &'static [Key],
) -> Result<(), String> {
    let key = key_named(key, keys)?;
    let typed = typed.trim();
    let value =
        serde_json::from_str::<Value>(typed).unwrap_or_else(|_| Value::String(typed.to_owned()));
    if !(key.accepts)(&value) {
        return Err(format!(
            "{} takes {}, not {}",
            key.plain,
            key.takes,
            crate::shown::short(typed)
        ));
    }
    let locked = crate::runners::lock(config_root);
    crate::runners::limits_held_of(config_root, pool).map_err(|why| why.to_string())?;
    written(
        pool,
        change_locked(config_root, &locked, |pools| {
            let entry = pools
                .entry(pool.to_owned())
                .or_insert_with(|| Value::Object(serde_json::Map::new()));
            if !entry.is_object() {
                *entry = Value::Object(serde_json::Map::new());
            }
            entry.as_object_mut().is_some_and(|entry| {
                entry.insert(key.name.to_owned(), value.clone()) != Some(value)
            })
        }),
    )
}

/// **Returns pool `pool`'s code setting `key` to its default** (#9346), forgetting it in the
/// pool's entry, and the entry with it once it holds nothing: `purlis pool code <pool> <key>
/// --reset` and the setting's Reset on the Pool page. A value that could not be read is forgotten
/// the same way. Refused where the file cannot be read: Reset of the whole file writes it anew.
pub fn reset_key(config_root: &Path, pool: &str, key: &str) -> Result<(), String> {
    reset_key_with(config_root, pool, key, KEYS)
}

/// [`reset_key`], for the keys `keys`.
pub(crate) fn reset_key_with(
    config_root: &Path,
    pool: &str,
    key: &str,
    keys: &'static [Key],
) -> Result<(), String> {
    let key = key_named(key, keys)?;
    let locked = crate::runners::lock(config_root);
    crate::runners::limits_held_of(config_root, pool).map_err(|why| why.to_string())?;
    written(
        pool,
        change_locked(config_root, &locked, |pools| {
            let Some(entry) = pools.get_mut(pool) else {
                return false;
            };
            let forgot = entry
                .as_object_mut()
                .is_some_and(|entry| entry.remove(key.name).is_some());
            if entry.as_object().is_some_and(serde_json::Map::is_empty) {
                pools.remove(pool);
            }
            forgot
        }),
    )
}

/// The key named `name`, or why there is none, naming those there are.
fn key_named(name: &str, keys: &'static [Key]) -> Result<&'static Key, String> {
    keys.iter().find(|key| key.name == name).ok_or_else(|| {
        let known: Vec<&str> = keys.iter().map(|key| key.name).collect();
        format!(
            "a pool has no code setting named {}: this purlis knows {}",
            crate::shown::short(name),
            known.join(", ")
        )
    })
}

/// What a change of pool `pool`'s entry came to, in the words the window and the command say.
fn written(pool: &str, done: Result<(), Changed>) -> Result<(), String> {
    match done {
        Ok(()) => Ok(()),
        Err(Changed::Unreadable(why)) => Err(format!(
            "purlis could not read {FILE}: {why}, so nothing was changed. `purlis pool code {pool} \
             --reset` writes it anew, every pool on its defaults, as Reset on the Pool page does."
        )),
        Err(Changed::Io(why)) => Err(why.to_string()),
    }
}

/// **The words a value is said in**: a word as it is, anything else as JSON.
#[must_use]
pub fn said(value: &Value) -> String {
    match value {
        Value::String(said) => said.clone(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests;
