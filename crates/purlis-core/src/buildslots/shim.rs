// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A chat's `cargo`, in its build slot** (#9561, the design's part 2,
//! `docs/design/build-slots.md`): `purlis build-slot <program> -- <args>`, which a sandboxed
//! chat's `cargo` shim runs ([`shim_text`]).
//!
//! - **It asks for the chat's slot** on the chat's own hook socket, with the chat's token
//!   ([`ask`]), and waits its turn, saying its place on stderr once per change, and that it
//!   still waits every [`STILL_WAITS_EVERY`].
//! - **It runs the real program under a private jobserver of the slot's width** ([`Jobserver`]):
//!   a fifo in the chat's temp folder holding `width - 1` tokens, named in `CARGO_MAKEFLAGS` and
//!   `MAKEFLAGS` (`--jobserver-auth=fifo:PATH`), which cargo and the rustc it runs honour over
//!   their own `-j`.
//! - **The slot is the connection**: held open while the program runs and closed as this
//!   process ends, however it ends. The kernel closes it on a kill, and the host frees the slot.
//! - **Fails open, never wide**: with no host, or one that does not answer as this reads, the
//!   program runs at once, but still under a private jobserver no wider than a slot
//!   ([`Next::without_a_host`]). A host that takes the line and says nothing for
//!   [`FIRST_ANSWER_WITHIN`] is no host. A waiting build is told its place again each minute
//!   ([`super::SAYS_A_PLACE_AGAIN_EVERY`]), however long it waits, so one that hears nothing
//!   for [`QUIET_AT_MOST`] lets the build go narrow, as a host past its wait would have said.
//! - **Light commands are never held** ([`read_cargo`]), help included, and a build inside a
//!   slotted build runs at once under the jobserver it inherited ([`inherited_fifo`]), or it
//!   would wait behind its own parent ([`INSIDE_ENV`] marks one where no fifo could be named).
//!   `cargo run`'s run half is handed neither, so a cargo its program starts asks for a slot of
//!   its own.
//! - **cargo stays in this process's group**, so a kill of the group ends it too; TERM, INT and
//!   HUP sent to this process alone are passed on to cargo, and this process then ends as cargo
//!   did ([`Ended`]).
//! - **A build a signal ends says so** (#10468), running ([`ended_by`]) or still waiting for its
//!   slot ([`Watching`]): the last line of its log is why it ended, never a place in line.

use std::ffi::{OsStr, OsString};
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::os::unix::fs::{FileTypeExt as _, MetadataExt as _};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use super::{Ask, How, Label, Next, Said, Shape};

/// The word after `purlis` that runs a program in a build slot.
pub const WORD: &str = "build-slot";

/// The variable a shim names itself in, so the real program found on `PATH` is never the shim.
pub const SHIM_ENV: &str = "PURLIS_BUILD_SLOT_SHIM";

/// The variable naming the fifo a slotted build runs under: a build inside it, whose make may
/// rewrite the `MAKEFLAGS` variables, still finds it ([`inherited_fifo`]).
pub const FIFO_ENV: &str = "PURLIS_BUILD_SLOT_FIFO";

/// The variable that marks a slotted build's own processes, set beside [`FIFO_ENV`] and also
/// where no fifo could be named (a temp folder whose path has whitespace): a build inside it
/// runs at once, never behind its own parent ([`inside_a_slotted_build`]).
pub const INSIDE_ENV: &str = "PURLIS_BUILD_SLOT_INSIDE";

/// The line every shim carries, by which one is never taken for the real program.
pub const MARK: &str = "# purlis build-slot shim (#9561)";

/// How long a build whose host went away while it waited tries to reach one again before it
/// builds at once.
pub const RECONNECTS_FOR: Duration = Duration::from_secs(60);

/// How long the host may take to answer a build's line at all: it answers at once, with a place
/// or a grant, so an app that took the line and says nothing is not keeping slots.
pub const FIRST_ANSWER_WITHIN: Duration = Duration::from_secs(10);

/// How long a waiting build hears nothing from the host before it gives up and builds narrow:
/// the host says each waiter's place again every [`super::SAYS_A_PLACE_AGAIN_EVERY`], so five
/// of those missed is a host that no longer keeps slots. Counted from the host's last line,
/// never from the ask: a healthy host can hold a build past [`super::WAITS_AT_MOST`] while every
/// narrow seat is taken, and a deadline from the ask would send every such build narrow,
/// uncounted (#9579's re-review).
pub const QUIET_AT_MOST: Duration = Duration::from_secs(5 * 60);

/// How often a waiting build whose place has not changed says that it still waits, and for how
/// long (#10468): its log then tells a long wait from a build that is gone.
pub const STILL_WAITS_EVERY: Duration = Duration::from_secs(10 * 60);

/// How often a running build says that it still runs, and for how long (#10468): cargo prints
/// nothing while it compiles one large crate, which took over an hour on a machine out of
/// memory, and a chat that read its quiet log as a hang stopped a build that was working.
pub const STILL_RUNS_EVERY: Duration = Duration::from_secs(30 * 60);

/// The mark, in the chat's temp folder, that it was told once already that it builds unslotted.
pub const TOLD_UNSLOTTED: &str = "purlis-build-slot.unslotted";

/// The text of a chat's `cargo` shim: it runs `purlis` at `purlis`, an absolute path.
pub fn shim_text(purlis: &Path, program: &str) -> String {
    let quoted = crate::sandbox::tunnel::sh_quoted(&purlis.display().to_string());
    format!(
        "#!/bin/sh\n{MARK}\n# Written by purlis as a chat starts: this chat's {program} takes a \
         build slot first.\n{SHIM_ENV}=\"$0\" exec {quoted} {WORD} {program} -- \"$@\"\n"
    )
}

/// The folder a chat's shims are written in, inside the chat's own folder under the app's
/// state, where no chat writes ([`write_shims`]).
pub const FOLDER: &str = "purlis-build-slot";

/// The programs a chat's shims stand in front of.
pub const SHIMMED: &[&str] = &["cargo"];

/// **Writes a chat's shims** in `within`'s [`FOLDER`]`/bin`, each running `purlis`: the folder
/// to put first on the chat's `PATH` ([`path_script`]). Written beside, then moved into place,
/// so a command starting now never runs half a shim.
pub fn write_shims(within: &Path, purlis: &Path) -> std::io::Result<PathBuf> {
    use std::os::unix::fs::PermissionsExt as _;
    let bin = within.join(FOLDER).join("bin");
    std::fs::create_dir_all(&bin)?;
    std::fs::set_permissions(within.join(FOLDER), std::fs::Permissions::from_mode(0o700))?;
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o700))?;
    for program in SHIMMED {
        let shim = bin.join(program);
        let beside = bin.join(format!(".{program}.purlis-{}", std::process::id()));
        std::fs::write(&beside, shim_text(purlis, program))?;
        std::fs::set_permissions(&beside, std::fs::Permissions::from_mode(0o700))?;
        std::fs::rename(&beside, &shim).inspect_err(|_| {
            let _ = std::fs::remove_file(&beside);
        })?;
    }
    Ok(bin)
}

/// **The `purlis` a chat's shims may run**: `found` as its real file, outside every folder in
/// `writable` (the folders the chat may write), and neither it nor its folder writable by its
/// group or by others. The same program the chat's hooks run; a chat must never point its
/// builds at a program it could change.
pub fn judged_purlis(found: &Path, writable: &[PathBuf]) -> Option<PathBuf> {
    if !found.is_absolute() {
        return None;
    }
    let real = found.canonicalize().ok()?;
    let folder = real.parent()?;
    let (file, folder_meta) = (
        std::fs::metadata(&real).ok()?,
        std::fs::metadata(folder).ok()?,
    );
    let inside = |path: &Path| {
        writable.iter().any(|dir| {
            path.starts_with(dir) || dir.canonicalize().is_ok_and(|dir| path.starts_with(dir))
        })
    };
    (file.is_file()
        && file.mode() & 0o022 == 0
        && folder_meta.mode() & 0o022 == 0
        && !inside(found)
        && !inside(&real))
    .then_some(real)
}

/// **What the file Claude Code reads before each command says for build slots**: the shims'
/// folder `bin` first on `PATH`, only inside the chat's sandbox. Claude Code reads that file
/// before a command the person runs with `!` too, outside its sandbox, and the person's own
/// builds are never slotted. So, as the compile cache does (#7935), it first touches the shim
/// itself, which changes nothing: only the sandbox refuses that, with "Operation not
/// permitted". Any other answer, a missing shim included, adds nothing.
pub fn path_script(bin: &Path) -> String {
    let quoted = |path: &Path| crate::sandbox::tunnel::sh_quoted(&path.display().to_string());
    let shim = quoted(&bin.join(SHIMMED[0]));
    format!(
        "# Build slots (#9561): this chat's cargo takes a slot of the machine's first. Only inside\n\
         # the chat's sandbox: a command the person runs with `!` reads this file too, unsandboxed.\n\
         case $(LC_ALL=C /usr/bin/touch -c -r {shim} {shim} 2>&1) in\n\
         *'Operation not permitted'*) PATH={}:\"$PATH\"; export PATH ;;\n\
         esac\n",
        quoted(bin)
    )
}

/// **How a cargo command line is run** ([`read_cargo`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cargo {
    /// A heavy command: in a slot, labelled.
    Slotted(Label),
    /// Anything else, an `[alias]` and what cannot be read included: at once, as written.
    AtOnce,
    /// `cargo run`: its build, `build`, slotted; then the run itself, unslotted. `json` where
    /// it asks for JSON messages, which both halves would print.
    Run { build: Vec<OsString>, json: bool },
}

/// The subcommands that take a slot, each with the label it is asked under.
const SLOTTED: &[(&str, &str)] = &[
    ("build", "cargo build"),
    ("b", "cargo build"),
    ("check", "cargo check"),
    ("c", "cargo check"),
    ("test", "cargo test"),
    ("t", "cargo test"),
    ("bench", "cargo bench"),
    ("clippy", "cargo clippy"),
    ("doc", "cargo doc"),
    ("d", "cargo doc"),
    ("rustc", "cargo rustc"),
    ("rustdoc", "cargo rustdoc"),
    ("fix", "cargo fix"),
    ("install", "cargo install"),
    ("nextest", "cargo nextest"),
    ("llvm-cov", "cargo llvm-cov"),
    ("miri", "cargo miri"),
];

/// cargo's global flags that stand alone.
const FLAGS_ALONE: &[&str] = &[
    "--locked",
    "--offline",
    "--frozen",
    "-v",
    "-vv",
    "--verbose",
    "-q",
    "--quiet",
];

/// cargo's global flags that take the next word.
const FLAGS_WITH_A_VALUE: &[&str] = &["-C", "--config", "-Z", "--color"];

/// **Which cargo command `args` is**: the first word after the global flags.
pub fn read_cargo(args: &[OsString]) -> Cargo {
    let mut at = 0;
    while let Some(word) = args.get(at).and_then(|word| word.to_str()) {
        if FLAGS_WITH_A_VALUE.contains(&word) {
            at += 2;
        } else if word.starts_with('+')
            || FLAGS_ALONE.contains(&word)
            || word.starts_with("--config=")
            || word.starts_with("--color=")
            || (word.len() > 2 && (word.starts_with("-Z") || word.starts_with("-C")))
        {
            at += 1;
        } else {
            break;
        }
    }
    let Some(sub) = args.get(at).and_then(|word| word.to_str()) else {
        return Cargo::AtOnce;
    };
    // cargo's own words, up to the dashes after which they are the program's.
    let own = &args[at + 1..];
    let own = own
        .iter()
        .position(|word| word == "--")
        .map_or(own, |dashes| &own[..dashes]);
    if own.iter().any(|word| word == "--help" || word == "-h") {
        return Cargo::AtOnce;
    }
    if sub == "run" || sub == "r" {
        let mut build = args[..at].to_vec();
        build.push(OsString::from("build"));
        build.extend_from_slice(own);
        return Cargo::Run {
            build,
            json: asks_for_json(own),
        };
    }
    SLOTTED
        .iter()
        .find(|(word, _)| *word == sub)
        .map_or(Cargo::AtOnce, |(_, label)| Cargo::Slotted(Label::of(label)))
}

/// Whether cargo's own words ask for JSON messages (`--message-format=json…`, in either form).
fn asks_for_json(own: &[OsString]) -> bool {
    own.iter().enumerate().any(|(at, word)| {
        let format = match word.to_str() {
            Some("--message-format") => own.get(at + 1).and_then(|value| value.to_str()),
            Some(word) => word.strip_prefix("--message-format="),
            None => None,
        };
        format.is_some_and(|format| format.contains("json"))
    })
}

/// **The real `name` on `path`**: the first runnable file of that name in an absolute folder
/// that is not the shim at `shim` (by file identity, not by path) nor any other shim
/// ([`MARK`]). An error where there is none, so a shim never starts itself again.
pub fn real_program(
    name: &str,
    path: Option<&OsStr>,
    shim: Option<&Path>,
) -> Result<PathBuf, String> {
    let identity = |path: &Path| std::fs::metadata(path).ok().map(|m| (m.dev(), m.ino()));
    let the_shim = shim.and_then(identity);
    for dir in std::env::split_paths(path.unwrap_or_default()) {
        if !dir.is_absolute() {
            continue;
        }
        let candidate = dir.join(name);
        let Ok(meta) = std::fs::metadata(&candidate) else {
            continue;
        };
        if !meta.is_file() || meta.mode() & 0o111 == 0 {
            continue;
        }
        if the_shim == Some((meta.dev(), meta.ino())) || is_a_shim(&candidate) {
            continue;
        }
        return Ok(candidate);
    }
    Err(format!(
        "purlis: no {name} was found on PATH but this chat's build-slot shim"
    ))
}

/// Whether the file at `path` is a shim: its first lines carry [`MARK`].
fn is_a_shim(path: &Path) -> bool {
    let mut head = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| file.take(256).read_to_end(&mut head))
        .is_ok_and(|_| head.windows(MARK.len()).any(|w| w == MARK.as_bytes()))
}

/// **The fifo a build inside a slotted build inherited**: named by [`FIFO_ENV`], or by
/// `--jobserver-auth=fifo:` in `CARGO_MAKEFLAGS` or `MAKEFLAGS`, and still there as a fifo.
pub fn inherited_fifo(env: &dyn Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    named_fifos(env).into_iter().find(|path| {
        path.is_absolute() && std::fs::metadata(path).is_ok_and(|meta| meta.file_type().is_fifo())
    })
}

/// The fifos `env` names: by [`FIFO_ENV`], then by `--jobserver-auth=fifo:` in
/// `CARGO_MAKEFLAGS` or `MAKEFLAGS`, there or not.
fn named_fifos(env: &dyn Fn(&str) -> Option<OsString>) -> Vec<PathBuf> {
    let named = env(FIFO_ENV).map(PathBuf::from);
    let in_flags = ["CARGO_MAKEFLAGS", "MAKEFLAGS"]
        .into_iter()
        .find_map(|name| {
            let flags = env(name)?.into_string().ok()?;
            flags
                .split_whitespace()
                .find_map(|word| word.strip_prefix("--jobserver-auth=fifo:"))
                .map(PathBuf::from)
        });
    named.into_iter().chain(in_flags).collect()
}

/// **Whether this command runs inside a slotted build**, read from its environment `env`: it
/// then runs at once, or it would wait behind its own parent. Where a fifo is named, only that
/// fifo still being there says so: a process that outlived its slotted build keeps the build's
/// [`INSIDE_ENV`] after the fifo is gone, and its later builds ask for a slot of their own
/// (#9586). The marker alone counts only where no fifo is named.
pub fn inside_a_slotted_build(env: &dyn Fn(&str) -> Option<OsString>) -> bool {
    if named_fifos(env).is_empty() {
        env(INSIDE_ENV).is_some_and(|marked| !marked.is_empty())
    } else {
        inherited_fifo(env).is_some()
    }
}

/// **A private jobserver of `width`**: a fifo of this process's own, held open read-write for
/// as long as this lives (a fifo drops its tokens when its last opener closes it), holding
/// `width - 1` tokens: the program's own implicit token makes `width`. Removed when dropped.
pub struct Jobserver {
    path: PathBuf,
    width: usize,
    _held: std::fs::File,
}

/// Tells this process's fifos apart.
static FIFOS: AtomicUsize = AtomicUsize::new(0);

impl Jobserver {
    /// Makes one in `dir`, a folder of the chat's own. Never where `dir`'s path has whitespace,
    /// or is not UTF-8: make and cargo split `MAKEFLAGS` at whitespace and quote nothing, so
    /// the fifo would be read as some other path.
    pub fn make(dir: &Path, width: usize) -> std::io::Result<Jobserver> {
        if dir
            .to_str()
            .is_none_or(|dir| dir.chars().any(char::is_whitespace))
        {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "a fifo named in MAKEFLAGS cannot have whitespace in its path",
            ));
        }
        let width = width.max(1);
        let path = dir.join(format!(
            "purlis-build-slot-{}-{}.fifo",
            std::process::id(),
            FIFOS.fetch_add(1, Ordering::Relaxed)
        ));
        nix::unistd::mkfifo(
            &path,
            nix::sys::stat::Mode::S_IRUSR | nix::sys::stat::Mode::S_IWUSR,
        )
        .map_err(std::io::Error::from)?;
        let opened = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
            .and_then(|mut file| {
                file.write_all(&vec![b'+'; width - 1])?;
                Ok(file)
            });
        match opened {
            Ok(held) => Ok(Jobserver {
                path,
                width,
                _held: held,
            }),
            Err(err) => {
                let _ = std::fs::remove_file(&path);
                Err(err)
            }
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// What `CARGO_MAKEFLAGS` and `MAKEFLAGS` say: GNU make 4.4's form, as measured.
    pub fn flags(&self) -> String {
        format!(
            "-j{} --jobserver-auth=fifo:{}",
            self.width,
            self.path.display()
        )
    }
}

impl Drop for Jobserver {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// **Where a build asks for its slot**: a way to reach the chat's hook socket, and the chat.
pub struct Asking<'a> {
    pub connect: &'a mut dyn FnMut() -> Option<UnixStream>,
    pub chat: u32,
    pub token: Option<crate::hookwire::ChatToken>,
    /// How long it tries to reach a host that went away while it waited ([`RECONNECTS_FOR`]).
    pub reconnects_for: Duration,
    /// How long the host may take to answer at all ([`FIRST_ANSWER_WITHIN`]).
    pub first_answer_within: Duration,
    /// How long it waits with the host silent, from the host's last line ([`QUIET_AT_MOST`]).
    pub quiet_at_most: Duration,
    /// How often a build whose place has not changed says that it still waits
    /// ([`STILL_WAITS_EVERY`]).
    pub still_waits_every: Duration,
}

/// **What the asking came to**: how wide to build and how, why where it is unslotted, and the
/// connection that is the lease, held for as long as the build runs.
pub struct Asked {
    pub width: usize,
    pub how: How,
    pub why: Option<String>,
    pub lease: Option<UnixStream>,
    /// Whether it was told a place in line first: how its wait ended is then always said.
    pub waited: bool,
}

/// **Asks for a slot for a build labelled `label`**, on a machine of `shape`, telling `say` its
/// place once per change and its grant where it waited. Without `asking`, or with no host that
/// answers, it builds at once a slot wide.
pub fn ask(
    asking: Option<&mut Asking<'_>>,
    label: Label,
    shape: Shape,
    say: &mut dyn FnMut(&str),
) -> Asked {
    let gone_at = |width: usize, why: &str, waited: bool| Asked {
        width,
        how: How::Unslotted,
        why: Some(why.to_owned()),
        lease: None,
        waited,
    };
    let gone = |why: &str, waited: bool| gone_at(shape.width, why, waited);
    let Some(asking) = asking else {
        return gone("this command runs outside a chat purlis started", false);
    };
    let started = Instant::now();
    let mut told = Waited {
        started,
        every: asking.still_waits_every,
        place: None,
        said: started,
    };
    let mut host_went: Option<Instant> = None;
    let mut tries = 0u32;
    loop {
        let reached = (asking.connect)().and_then(|mut connection| {
            let line = crate::hookwire::line_with(
                asking.token.as_ref(),
                &Ask {
                    chat: asking.chat,
                    build_slot: label.as_str().to_owned(),
                },
            )
            .ok()?;
            connection.write_all(&line).ok()?;
            Some(connection)
        });
        if let Some(connection) = reached {
            let within = (asking.first_answer_within, asking.quiet_at_most);
            match answers(connection, shape, &mut told, say, within) {
                Answered::Run(width, how, why, lease) => {
                    if how == How::Slotted && told.any() {
                        say(&format!(
                            "purlis: build slot taken after {}: {width} cores",
                            spoken(started.elapsed())
                        ));
                    }
                    return Asked {
                        width,
                        how,
                        why,
                        lease,
                        waited: told.any(),
                    };
                }
                // Told a place, then nothing, though the host says it again each minute: as
                // one past its wait would, narrow.
                Answered::Silent if told.any() => {
                    return gone_at(
                        shape.narrow(),
                        &format!(
                            "the app said nothing more for {}",
                            spoken(asking.quiet_at_most)
                        ),
                        true,
                    );
                }
                Answered::Silent => {
                    return gone(
                        &format!(
                            "the app did not answer within {}",
                            spoken(asking.first_answer_within)
                        ),
                        false,
                    );
                }
                Answered::Ended if !told.any() && host_went.is_none() => {
                    return gone("the app ended the request without an answer", false);
                }
                Answered::Ended => {}
            }
        } else if !told.any() && host_went.is_none() {
            return gone("the app's hook socket did not answer", false);
        }
        // The host went away while this waited: reach one again, a while, with jitter.
        let since = *host_went.get_or_insert_with(Instant::now);
        if since.elapsed() >= asking.reconnects_for {
            return gone("the app went away while this build waited", true);
        }
        tries += 1;
        let jitter = u64::from(std::process::id() % 7) * 37;
        let pause = Duration::from_millis((200u64 << tries.min(4)) + jitter)
            .min(asking.reconnects_for.saturating_sub(since.elapsed()));
        std::thread::sleep(pause);
    }
}

/// What a waiting build has said of its wait: its last place, and when it last said anything.
struct Waited {
    started: Instant,
    every: Duration,
    place: Option<(usize, usize, usize)>,
    said: Instant,
}

impl Waited {
    /// Whether it was told a place at all.
    fn any(&self) -> bool {
        self.place.is_some()
    }

    /// **The host said it is `place` in line, `held` of `slots` slots held**: said where that
    /// changed, and otherwise once every [`Asking::still_waits_every`] with when it goes on
    /// without a slot (#10468). Both say how long it has waited, and whether that hit the limit
    /// (#10684).
    fn told(&mut self, place: usize, held: usize, slots: usize, narrow: usize) -> Option<String> {
        let at = format!("{} in line, {held} of {slots} slots held.", ordinal(place));
        let waited = self.started.elapsed();
        let limit = if waited >= super::WAITS_AT_MOST {
            limit_hit()
        } else {
            format!("{} not hit", the_limit())
        };
        let line = if self.place != Some((place, held, slots)) {
            format!(
                "purlis: waiting for a build slot: {at} Waited {} ({limit}). Run long builds in \
                 the background.",
                spoken(waited)
            )
        } else if self.said.elapsed() >= self.every {
            format!(
                "purlis: still waiting for a build slot after {} ({limit}): {at} Past {} \
                 minutes a build goes on without a slot, {narrow} cores wide, as soon as fewer \
                 than {slots} do.",
                spoken(waited),
                super::WAITS_AT_MOST.as_secs() / 60
            )
        } else {
            return None;
        };
        self.place = Some((place, held, slots));
        self.said = Instant::now();
        Some(line)
    }

    /// **The host sent it on, `width` cores wide**: how long it waited, and whose wait hit the
    /// limit. The host counts from its chat's first unmet request, so a build that asked later
    /// goes on before its own wait gets there (#10684).
    fn sent_on(&self, width: usize) -> String {
        let waited = self.started.elapsed();
        let limit = if waited >= super::WAITS_AT_MOST {
            limit_hit()
        } else {
            format!("its chat hit the {}", the_limit())
        };
        format!(
            "purlis: waited {} for a build slot ({limit}): building now, {width} cores wide",
            spoken(waited)
        )
    }
}

/// `20-minute limit`: how long a chat waits for a slot ([`super::WAITS_AT_MOST`]).
fn the_limit() -> String {
    format!("{}-minute limit", super::WAITS_AT_MOST.as_secs() / 60)
}

/// `20-minute limit hit`.
fn limit_hit() -> String {
    format!("{} hit", the_limit())
}

enum Answered {
    Run(usize, How, Option<String>, Option<UnixStream>),
    /// The connection ended before a build was told to run.
    Ended,
    /// The host said nothing in its time: its first answer within the first span of `within`,
    /// each later one within the second, from the line before.
    Silent,
}

/// Reads the host's answers on `connection` until one says to build, or the host is silent
/// for longer than `within` allows (the first answer's span, then the span after each line).
fn answers(
    connection: UnixStream,
    shape: Shape,
    told: &mut Waited,
    say: &mut dyn FnMut(&str),
    within: (Duration, Duration),
) -> Answered {
    let Ok(reading) = connection.try_clone() else {
        return Answered::Ended;
    };
    let mut lines = BufReader::new(reading);
    let mut by = Instant::now() + within.0;
    loop {
        let left = by.saturating_duration_since(Instant::now());
        if left.is_zero() || lines.get_ref().set_read_timeout(Some(left)).is_err() {
            return Answered::Silent;
        }
        let mut line = String::new();
        match lines.read_line(&mut line) {
            Ok(0) => return Answered::Ended,
            Ok(_) => by = Instant::now() + within.1,
            Err(err)
                if matches!(
                    err.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                return Answered::Silent;
            }
            Err(_) => return Answered::Ended,
        }
        let why = match serde_json::from_str::<Said>(line.trim_end()) {
            Ok(Said::Refused { refused, .. }) => Some(refused),
            Ok(_) => None,
            Err(_) => Some("the app did not take the request".to_owned()),
        };
        match Next::of(&line, shape) {
            Next::Wait { place, held, slots } => {
                if let Some(line) = told.told(place, held, slots, shape.narrow()) {
                    say(&line);
                }
            }
            Next::Run { width, how } => {
                let lease = match how {
                    How::Slotted | How::Overflow => Some(connection),
                    How::Unslotted => None,
                };
                if how == How::Overflow {
                    say(&told.sent_on(width));
                }
                return Answered::Run(width, how, why, lease);
            }
        }
    }
}

/// `1st`, `2nd`, `3rd`, `4th`, `11th`, `21st`.
fn ordinal(n: usize) -> String {
    let suffix = match (n % 10, n % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{n}{suffix}")
}

/// `40s`, `1m 40s`.
fn spoken(took: Duration) -> String {
    let secs = took.as_secs();
    if secs < 60 {
        format!("{secs}s")
    } else {
        format!("{}m {}s", secs / 60, secs % 60)
    }
}

/// **A build to run in a slot.**
pub struct Build {
    /// The real program.
    pub program: PathBuf,
    /// Its arguments for the slotted part.
    pub args: Vec<OsString>,
    /// Where it is `cargo run`, the run's own arguments, run once the build part succeeded,
    /// with the slot let go and no jobserver: its program may start a build of its own, which
    /// asks for its own slot.
    pub then: Option<Vec<OsString>>,
    pub label: Label,
    /// The chat's own temp folder, where the fifo is made.
    pub temp: PathBuf,
    pub shape: Shape,
    /// How many jobs the chat asked for (`CARGO_BUILD_JOBS`), where it did: the build is no wider.
    /// cargo reads no such number under a jobserver, so it is taken here (#10429).
    pub jobs: Option<usize>,
    /// Whether this process passes TERM, INT and HUP on to the program: the command line's run
    /// does; a test, which shares its process with others, does not.
    pub forwards_signals: bool,
    /// Where `then` is a `cargo run` that asked for JSON messages: the build half's output is
    /// held back, and shown only where the build fails, because the run half prints every
    /// message again.
    pub holds_build_output: bool,
    /// How often the build half says that it still runs ([`STILL_RUNS_EVERY`]).
    pub still_runs_every: Duration,
}

/// **How a build ended**, for the process that ran it to end the same way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    /// The program exited with this code; 127 where it did not start.
    Exited(i32),
    /// A signal ended the program, or this process was sent one the program never got.
    Signalled(i32),
}

impl Ended {
    /// The exit code a shell reads: the program's, or 128 and the signal.
    pub fn code(self) -> i32 {
        match self {
            Ended::Exited(code) => code,
            Ended::Signalled(signal) => 128 + signal,
        }
    }
}

/// **Runs `build`**: asks for its slot, then runs it under a private jobserver of the width it
/// was given, telling `say` what the chat should know.
pub fn run(build: &Build, asking: Option<&mut Asking<'_>>, say: &mut dyn FnMut(&str)) -> Ended {
    // Caught from before the wait to after the last half ends, so no signal falls between.
    let catching = build.forwards_signals.then(Catching::new);
    let watching = catching
        .as_ref()
        .and_then(|catching| Watching::start(catching, build.label));
    let mut asked = ask(asking, build.label, build.shape, say);
    drop(watching);
    asked.width = asked.width.min(build.jobs.unwrap_or(usize::MAX)).max(1);
    if asked.how == How::Unslotted {
        let why = asked.why.as_deref().unwrap_or("no slot was handed");
        if asked.waited {
            say(&format!(
                "purlis: this build waits no more: it goes on without a build slot, {} cores \
                 wide ({why}).",
                asked.width
            ));
        } else {
            told_unslotted_once(&build.temp, asked.width, why, say);
        }
    }
    let jobserver = Jobserver::make(&build.temp, asked.width);
    let held = (build.then.is_some() && build.holds_build_output)
        .then(|| tempfile::tempfile_in(&build.temp).ok())
        .flatten();
    let began = Instant::now();
    let built = spawned(
        build,
        Half {
            args: &build.args,
            width: asked.width,
            slotted: true,
            jobserver: jobserver.as_ref().ok(),
            stdout: held.as_ref().and_then(|file| file.try_clone().ok()),
        },
        catching.as_ref(),
        say,
    );
    drop(asked.lease);
    drop(jobserver);
    if let Ended::Signalled(signal) = built {
        say(&format!(
            "{}. {}",
            ended_by(build.label, signal, began.elapsed()),
            sent_by(signal)
        ));
    }
    match (&build.then, built) {
        (Some(run), Ended::Exited(0)) => spawned(
            build,
            Half {
                args: run,
                width: asked.width,
                slotted: false,
                jobserver: None,
                stdout: None,
            },
            catching.as_ref(),
            say,
        ),
        (_, ended) => {
            if let Some(mut held) = held {
                use std::io::Seek as _;
                let _ = held.rewind();
                let _ = std::io::copy(&mut held, &mut std::io::stdout());
            }
            ended
        }
    }
}

/// Says once per chat (a mark in its temp folder) that its builds run unslotted, and why.
fn told_unslotted_once(temp: &Path, width: usize, why: &str, say: &mut dyn FnMut(&str)) {
    let mark = temp.join(TOLD_UNSLOTTED);
    if std::fs::symlink_metadata(&mark).is_ok() {
        return;
    }
    let _ = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&mark);
    say(&format!(
        "purlis: building without a build slot, {width} cores wide ({why}). Said once per chat."
    ));
}

/// `purlis: cargo test was ended by SIGHUP after 1m 40s`: what a build a signal ended says.
fn ended_by(label: Label, signal: i32, after: Duration) -> String {
    let name = nix::sys::signal::Signal::try_from(signal).map_or_else(
        |_| format!("signal {signal}"),
        |known| known.as_str().to_owned(),
    );
    format!(
        "purlis: {} was ended by {name} after {}",
        label.as_str(),
        spoken(after)
    )
}

/// What usually sends `signal`, and what to do.
fn sent_by(signal: i32) -> &'static str {
    use signal_hook::consts::{SIGHUP, SIGINT, SIGKILL, SIGTERM};
    match signal {
        SIGHUP => {
            "Its chat's program or terminal ended, as when purlis restarts. Run it again if you \
             still need it."
        }
        SIGKILL => {
            "The system does that when memory runs out, and so does a kill -9. Run it again if \
             you still need it."
        }
        SIGTERM | SIGINT => "Something asked it to stop. Run it again if you still need it.",
        _ => "Run it again if you still need it.",
    }
}

/// **TERM, INT and HUP, caught** while this process runs its program, to pass on to the
/// program. Let go when dropped.
struct Catching {
    caught: Arc<AtomicUsize>,
    ids: Vec<signal_hook::SigId>,
}

impl Catching {
    fn new() -> Catching {
        let caught = Arc::new(AtomicUsize::new(0));
        let ids = [
            signal_hook::consts::SIGTERM,
            signal_hook::consts::SIGINT,
            signal_hook::consts::SIGHUP,
        ]
        .into_iter()
        .filter_map(|signal| {
            signal_hook::flag::register_usize(signal, Arc::clone(&caught), signal as usize).ok()
        })
        .collect();
        Catching { caught, ids }
    }

    /// The signal caught since last asked, if any.
    fn take(&self) -> Option<i32> {
        taken(&self.caught)
    }
}

impl Drop for Catching {
    fn drop(&mut self) {
        for id in self.ids.drain(..) {
            signal_hook::low_level::unregister(id);
        }
    }
}

/// How often [`Watching`] looks for a signal: well within the 500 ms a chat's end gives what the
/// chat started, between its hangup and its kill.
const LOOKS_FOR_A_SIGNAL_EVERY: Duration = Duration::from_millis(50);

/// **What ends a build that still waits for its slot, on a signal** (#10468): the signal is
/// caught, so the build can say it was ended before it ends by it, wherever its asking is
/// (reading, connecting, or between two tries). Dropped as the wait ends, it leaves a signal it
/// has not taken to [`waited`].
struct Watching {
    over: Arc<AtomicBool>,
    looking: Option<std::thread::JoinHandle<()>>,
}

impl Watching {
    /// None where no thread starts: a signal is then passed on once the wait is over.
    fn start(catching: &Catching, label: Label) -> Option<Watching> {
        let over = Arc::new(AtomicBool::new(false));
        let (caught, done) = (Arc::clone(&catching.caught), Arc::clone(&over));
        let began = Instant::now();
        let looking = std::thread::Builder::new()
            .name("purlis-build-slot-signals".into())
            .spawn(move || {
                while !done.load(Ordering::SeqCst) {
                    if let Some(signal) = taken(&caught) {
                        let _ = writeln!(
                            std::io::stderr(),
                            "{}, while it waited for a build slot: it never started. {}",
                            ended_by(label, signal, began.elapsed()),
                            sent_by(signal)
                        );
                        let _ = signal_hook::low_level::emulate_default_handler(signal);
                        std::process::exit(Ended::Signalled(signal).code());
                    }
                    std::thread::park_timeout(LOOKS_FOR_A_SIGNAL_EVERY);
                }
            })
            .ok()?;
        Some(Watching {
            over,
            looking: Some(looking),
        })
    }
}

impl Drop for Watching {
    fn drop(&mut self) {
        self.over.store(true, Ordering::SeqCst);
        if let Some(looking) = self.looking.take() {
            looking.thread().unpark();
            let _ = looking.join();
        }
    }
}

/// The signal in `caught`, taken from it, if any.
fn taken(caught: &AtomicUsize) -> Option<i32> {
    i32::try_from(caught.swap(0, Ordering::SeqCst))
        .ok()
        .filter(|signal| *signal != 0)
}

/// One run of the program: the build half, slotted, or `cargo run`'s run half.
struct Half<'a> {
    args: &'a [OsString],
    width: usize,
    /// The build half: test threads are held to the width too.
    slotted: bool,
    /// The slot's jobserver; with none, `CARGO_BUILD_JOBS` of `width`, and no fifo variable.
    /// The build half is marked as inside a slotted build either way ([`INSIDE_ENV`]).
    jobserver: Option<&'a Jobserver>,
    stdout: Option<std::fs::File>,
}

/// The program run as `half` says, and waited for. It stays in this process's group, so a kill
/// of the group ends it too; with `catching`, each signal this process alone is sent is
/// passed on to it.
///
/// **The build half runs below the window** (#8558, [`crate::background::below_the_window`]):
/// the app that answers every chat wins the CPU from it. Where the wrapper is not there, the
/// program runs plain. **Its exit is the program's own, and it is never run twice**: the clamp is
/// set as the wrapper spawns the program, so the wrapper has no refusal of its own to exit with
/// once it has started it. Only a program that is there and may be run is wrapped
/// ([`runnable`]): one that is not is spawned plain, and says it did not start as purlis says
/// it, with 127, where the wrapper would have exited 66 with its own message.
fn spawned(
    build: &Build,
    mut half: Half<'_>,
    catching: Option<&Catching>,
    say: &mut dyn FnMut(&str),
) -> Ended {
    let still = half
        .slotted
        .then_some((build.label, build.still_runs_every));
    let below = if half.slotted && runnable(&build.program) {
        crate::background::below_the_window(
            crate::background::Platform::this(),
            build.program.as_os_str(),
            half.args,
        )
    } else {
        None
    };
    if let Some(mut lowered) = below {
        let stdout = half.stdout.as_ref().and_then(|file| file.try_clone().ok());
        prepared(&mut lowered, &half, stdout);
        if let Ok(child) = crate::forklock::spawn(&mut lowered) {
            return waited(child, catching, still, say);
        }
    }
    let mut command = Command::new(&build.program);
    command.args(half.args);
    let stdout = half.stdout.take();
    prepared(&mut command, &half, stdout);
    match crate::forklock::spawn(&mut command) {
        Ok(child) => waited(child, catching, still, say),
        Err(err) => {
            say(&format!(
                "purlis: {} did not start: {err}",
                build.program.display()
            ));
            Ended::Exited(127)
        }
    }
}

/// Whether `program` is a file this user may run: what the clamp's wrapper is handed, so its
/// own refusal to spawn a program is never what a build ends with.
fn runnable(program: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::metadata(program)
        .is_ok_and(|found| found.is_file() && found.permissions().mode() & 0o111 != 0)
}

/// `command` given what `half` runs with: its jobserver or width, whether it is inside a
/// slotted build, and where its output goes.
fn prepared(command: &mut Command, half: &Half<'_>, stdout: Option<std::fs::File>) {
    command.env_remove(SHIM_ENV);
    let width_word = half.width.to_string();
    match half.jobserver {
        Some(jobserver) => {
            let flags = jobserver.flags();
            command
                .env("CARGO_MAKEFLAGS", &flags)
                .env("MAKEFLAGS", &flags)
                .env(FIFO_ENV, jobserver.path());
        }
        None => {
            command
                .env("CARGO_BUILD_JOBS", &width_word)
                .env_remove("CARGO_MAKEFLAGS")
                .env_remove("MAKEFLAGS")
                .env_remove(FIFO_ENV);
        }
    }
    if half.slotted {
        command.env(INSIDE_ENV, "1");
    } else {
        command.env_remove(INSIDE_ENV);
    }
    if half.slotted {
        for threads in ["RUST_TEST_THREADS", "NEXTEST_TEST_THREADS"] {
            if std::env::var_os(threads).is_none() {
                command.env(threads, &width_word);
            }
        }
    }
    if let Some(stdout) = stdout {
        command.stdout(stdout);
    }
}

/// How `child`, the program of one half, ended, waited for; with `catching`, each signal this
/// process alone is sent is passed on to it, and with `still`, its label and a span, `say` is told
/// once every span that it still runs.
fn waited(
    mut child: std::process::Child,
    catching: Option<&Catching>,
    still: Option<(Label, Duration)>,
    say: &mut dyn FnMut(&str),
) -> Ended {
    use std::os::unix::process::ExitStatusExt as _;
    let program = nix::unistd::Pid::from_raw(i32::try_from(child.id()).unwrap_or(i32::MAX));
    let began = Instant::now();
    let mut said = began;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None) => {}
            Err(err) => break Err(err),
        }
        if let Some(signal) = catching.and_then(Catching::take)
            && let Ok(signal) = nix::sys::signal::Signal::try_from(signal)
        {
            let _ = nix::sys::signal::kill(program, signal);
        }
        if let Some((label, every)) = still
            && said.elapsed() >= every
        {
            said = Instant::now();
            say(&format!(
                "purlis: {} is still running after {}. cargo prints nothing while it compiles one \
                 large crate, so a quiet log alone does not mean it hangs.",
                label.as_str(),
                spoken(began.elapsed())
            ));
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    // A signal that came as the program ended was never passed on: this process ends by it.
    let unpassed = catching.and_then(Catching::take);
    match status {
        Ok(status) => match (status.signal(), unpassed) {
            (Some(signal), _) | (None, Some(signal)) => Ended::Signalled(signal),
            (None, None) => Ended::Exited(status.code().unwrap_or(1)),
        },
        Err(_) => Ended::Exited(1),
    }
}

/// **`purlis build-slot` itself**, where it is this process's command: its exit code, or `None`
/// where the command is another. Where a signal ended the build, this process ends by the same
/// signal, so its parent reads what happened as it would have from cargo itself.
pub fn run_if_asked() -> Option<i32> {
    let argv: Vec<OsString> = std::env::args_os().collect();
    if argv.get(1).map(OsString::as_os_str) != Some(OsStr::new(WORD)) {
        return None;
    }
    // `purlis build-slot --help` is clap's to answer, from the hidden subcommand that
    // documents this one: no program is named `--help`.
    if argv
        .get(2)
        .is_some_and(|word| word == "--help" || word == "-h")
    {
        return None;
    }
    let ended = from_the_command_line(&argv[2..], &|name| std::env::var_os(name));
    if let Ended::Signalled(signal) = ended {
        let _ = signal_hook::low_level::emulate_default_handler(signal);
    }
    Some(ended.code())
}

/// `purlis build-slot <program> [--] <args…>`, with the environment read through `env`.
pub fn from_the_command_line(words: &[OsString], env: &dyn Fn(&str) -> Option<OsString>) -> Ended {
    let mut say = |said: &str| {
        let _ = writeln!(std::io::stderr(), "{said}");
    };
    let Some(program) = words.first() else {
        say("purlis: usage: purlis build-slot <program> -- <arguments>");
        return Ended::Exited(2);
    };
    let mut args = &words[1..];
    if args.first().is_some_and(|word| word == "--") {
        args = &args[1..];
    }
    let name = program.to_string_lossy().into_owned();
    let real = if name.contains('/') {
        Ok(PathBuf::from(program))
    } else {
        real_program(
            &name,
            env("PATH").as_deref(),
            env(SHIM_ENV).as_deref().map(Path::new),
        )
    };
    let real = match real {
        Ok(real) => real,
        Err(why) => {
            say(&why);
            return Ended::Exited(127);
        }
    };
    let is_cargo = Path::new(&name).file_name() == Some(OsStr::new("cargo"));
    let (label, then, slotted_args, json) = if is_cargo {
        match read_cargo(args) {
            Cargo::AtOnce => return at_once(&real, args),
            Cargo::Slotted(label) => (label, None, args.to_vec(), false),
            Cargo::Run { build, json } => {
                (Label::of("cargo build"), Some(args.to_vec()), build, json)
            }
        }
    } else {
        (Label::ABuild, None, args.to_vec(), false)
    };
    // A build inside a slotted build: at once, under the jobserver it inherited.
    if inside_a_slotted_build(env) {
        return at_once(&real, args);
    }
    let temp = env("TMPDIR")
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .unwrap_or_else(std::env::temp_dir);
    let build = Build {
        program: real,
        args: slotted_args,
        then,
        label,
        temp,
        shape: Shape::of_this_machine(),
        jobs: env("CARGO_BUILD_JOBS")
            .and_then(|jobs| jobs.to_str()?.parse().ok())
            .filter(|jobs| *jobs > 0),
        forwards_signals: true,
        holds_build_output: json,
        still_runs_every: STILL_RUNS_EVERY,
    };
    let socket = env(crate::hookwire::SOCKET_ENV).filter(|socket| !socket.is_empty());
    let chat = env(crate::hookwire::CHAT_ENV)
        .and_then(|chat| chat.to_str().and_then(|chat| chat.parse::<u32>().ok()));
    let token = crate::hookwire::ChatToken::read(&|name| {
        env(name).and_then(|value| value.into_string().ok())
    });
    match socket.zip(chat) {
        Some((socket, chat)) => {
            let mut connect = || connected_within(&socket, FIRST_ANSWER_WITHIN);
            let mut asking = Asking {
                connect: &mut connect,
                chat,
                token,
                reconnects_for: RECONNECTS_FOR,
                first_answer_within: FIRST_ANSWER_WITHIN,
                quiet_at_most: QUIET_AT_MOST,
                still_waits_every: STILL_WAITS_EVERY,
            };
            run(&build, Some(&mut asking), &mut say)
        }
        None => run(&build, None, &mut say),
    }
}

/// The hook socket at `socket`, connected within `within`, or none: a connect a host's full
/// backlog holds would otherwise hold the build. The thread left connecting ends with this
/// process.
fn connected_within(socket: &OsStr, within: Duration) -> Option<UnixStream> {
    let (tx, rx) = std::sync::mpsc::channel();
    let socket = PathBuf::from(socket);
    std::thread::spawn(move || {
        let _ = tx.send(UnixStream::connect(&socket).ok());
    });
    rx.recv_timeout(within).ok().flatten()
}

/// Runs `program` in this process's place, as written: a light command, or a build inside a
/// slotted one.
fn at_once(program: &Path, args: &[OsString]) -> Ended {
    use std::os::unix::process::CommandExt as _;
    let err = Command::new(program).args(args).env_remove(SHIM_ENV).exec();
    let _ = writeln!(
        std::io::stderr(),
        "purlis: {} did not start: {err}",
        program.display()
    );
    Ended::Exited(127)
}

#[cfg(test)]
mod tests;
