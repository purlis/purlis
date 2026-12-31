// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What each run of `docker` purlis makes is given** (#2752, the person's ruling of
//! 2026-10-20). purlis never hands `docker` the person's own settings as they are. Each run
//! gets:
//!
//! - **a checked copy of them** ([`checked`]), made fresh for the run in a folder of its own
//!   under `<data>/docker-settings/`, `0600` in a `0700` folder, and removed once the run ends.
//!   It keeps `auths`, and `credsStore` and `credHelpers` only where the helper they name is in
//!   one of Docker's own folders (where its installers put `docker`, never the home's folders
//!   or the window's `PATH`). Nothing else is kept: no plugin folder, no hook, no context, no
//!   host;
//! - **the engine pinned** ([`engine`]): the window's own `DOCKER_HOST` where it has one, else
//!   the system's socket, else the socket of the installer whose `docker` this is, each only
//!   where no chat can put another socket in its place, and never a context (`DOCKER_CONTEXT`
//!   is cleared; `docker context` is not followed);
//! - **a `PATH` of Docker's own folders and the system's** ([`run_path`]), where each helper it
//!   is handed was found.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use super::{Refused, refused};

/// The folder under `<data>` each run's copy of Docker's settings is made in.
pub const DIR: &str = "docker-settings";

/// The most of Docker's own `config.json` purlis reads: one larger is taken as holding nothing.
const MOST_READ: u64 = 1024 * 1024;

/// The variables a run is given, and those it is not handed from the window: Docker's context,
/// and Podman's named connection, either of which would reach an engine other than the one a run
/// is pointed at (#6269).
pub const CLEARED: &[&str] = &["DOCKER_CONTEXT", "CONTAINER_CONNECTION"];

/// **Docker's settings `read`, as purlis hands them on**: `auths` as it is, and `credsStore`
/// and each of `credHelpers` where `held` says the helper of that name is in Docker's own
/// folders. Nothing else.
pub fn checked(read: &serde_json::Value, held: &dyn Fn(&str) -> bool) -> serde_json::Value {
    let mut out = serde_json::Map::new();
    if let Some(auths @ serde_json::Value::Object(_)) = read.get("auths") {
        out.insert("auths".into(), auths.clone());
    }
    let kept = |name: &str| a_helper_name(name) && held(name);
    if let Some(store) = read
        .get("credsStore")
        .and_then(serde_json::Value::as_str)
        .filter(|name| kept(name))
    {
        out.insert("credsStore".into(), store.into());
    }
    if let Some(helpers) = read
        .get("credHelpers")
        .and_then(serde_json::Value::as_object)
    {
        let helpers: serde_json::Map<String, serde_json::Value> = helpers
            .iter()
            .filter(|(_, helper)| helper.as_str().is_some_and(kept))
            .map(|(registry, helper)| (registry.clone(), helper.clone()))
            .collect();
        if !helpers.is_empty() {
            out.insert("credHelpers".into(), helpers.into());
        }
    }
    serde_json::Value::Object(out)
}

/// Whether `name` can be a helper's: what Docker puts after `docker-credential-`, letters,
/// digits, dashes, dots and underscores, so it can never name a path.
fn a_helper_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && !name.starts_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// Docker's own folders: where its installers put `docker` ([`super::DOCKER_INSTALLED`]),
/// never the home's folders or the window's `PATH`.
pub fn docker_folders() -> Vec<PathBuf> {
    super::DOCKER_INSTALLED
        .iter()
        .filter_map(|at| Path::new(at).parent().map(Path::to_path_buf))
        .collect()
}

/// **The `PATH` a run of `docker` is given**: Docker's own folders ([`docker_folders`]), where
/// every helper it is handed was found, then the system's own (`/bin`, `/usr/sbin`, `/sbin`),
/// which only root writes. Nothing of the home and nothing of the window's `PATH`.
pub fn run_path() -> Vec<PathBuf> {
    let mut out = docker_folders();
    for system in ["/bin", "/usr/sbin", "/sbin"] {
        let system = PathBuf::from(system);
        if !out.contains(&system) {
            out.push(system);
        }
    }
    out
}

/// Whether the helper `name` is a program in one of `folders`.
pub fn held_in(folders: &[PathBuf], name: &str) -> bool {
    a_helper_name(name)
        && folders.iter().any(|folder| {
            let program = folder.join(format!("docker-credential-{name}"));
            crate::secrets::run::which(&program.display().to_string(), None).is_some()
        })
}

/// The system's own Docker socket.
pub const SYSTEM_SOCKET: &str = "/var/run/docker.sock";

/// Where Docker Desktop, OrbStack and Rancher Desktop keep their engine's socket in the home,
/// in the order their `docker` is looked for ([`super::DOCKER_IN_HOME`]).
pub const HOME_SOCKETS: [&str; 3] = [
    ".docker/run/docker.sock",
    ".orbstack/run/docker.sock",
    ".rd/docker.sock",
];

/// Where Colima and Lima keep each machine's folder in the home, and its engine's socket in that.
const MACHINE_SOCKETS: [(&str, &str); 2] =
    [(".colima", "docker.sock"), (".lima", "sock/docker.sock")];

/// **The sockets of Colima's and Lima's machines in `home`**, each only in the tool's own folder
/// and where it is there: `default` first, then the others by name.
fn machine_sockets(home: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for (tool, socket) in MACHINE_SOCKETS {
        if !super::its_own_in(home, tool) {
            continue;
        }
        let mut machines: Vec<_> = std::fs::read_dir(home.join(tool))
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.file_name())
            .collect();
        machines.sort_by_key(|name| (name != "default", name.clone()));
        out.extend(
            machines
                .iter()
                .map(|name| home.join(tool).join(name).join(socket))
                .filter(|at| at.exists()),
        );
    }
    out
}

/// **Whether no engine listens at `socket` any more.** Any other refusal (this user may not use
/// it) is the engine's to say. It never waits: the connection is asked for without blocking, and
/// an engine too busy to take it yet is still one that listens.
fn dead(socket: &Path) -> bool {
    use rustix::io::Errno;
    use rustix::net::{AddressFamily, SocketAddrUnix, SocketType};
    let asked = || -> rustix::io::Result<()> {
        let at = SocketAddrUnix::new(socket)?;
        let asks = rustix::net::socket(AddressFamily::UNIX, SocketType::STREAM, None)?;
        rustix::io::fcntl_setfd(&asks, rustix::io::FdFlags::CLOEXEC)?;
        rustix::io::ioctl_fionbio(&asks, true)?;
        rustix::net::connect(&asks, &at)
    };
    matches!(asked(), Err(Errno::NOENT | Errno::CONNREFUSED))
}

/// **Where in the home an engine's socket is held from every chat's writes** (D-2752-7): the
/// folders Docker Desktop and OrbStack keep theirs in, Rancher Desktop's socket itself, and
/// the folders Colima and Lima keep each machine's in. A run is pointed only at a socket under
/// one of these, or in a folder only root writes ([`trusted`]).
pub const HELD_IN_HOME: [&str; 5] = [
    ".docker/run",
    ".orbstack/run",
    ".rd/docker.sock",
    ".colima",
    ".lima",
];

/// The folder in the temporary folder where a Podman machine's helper keeps the socket it
/// links `/var/run/docker.sock` to: held from every chat's writes too.
pub const HELD_IN_TMP: &str = "podman";

/// Where in the runtime folder (`$XDG_RUNTIME_DIR`) a rootless engine keeps its socket:
/// rootless Docker's, and Podman's own service's folder. Held from every chat's writes too.
pub const HELD_IN_RUNTIME: [&str; 2] = ["docker.sock", "podman"];

/// What [`engine`] judges a socket against: the person's home, the window's temporary folder
/// and the system's own socket.
pub struct Places<'a> {
    pub home: Option<&'a Path>,
    pub tmp: Option<&'a Path>,
    pub runtime: Option<&'a Path>,
    pub system: &'a Path,
}

/// `socket` as `DOCKER_HOST` names it.
fn at_socket(socket: &Path) -> String {
    format!("unix://{}", socket.display())
}

/// **The engine a run is pointed at, as `DOCKER_HOST`**: `None` where the window has a
/// `DOCKER_HOST` of its own (`window`) that is no socket, which the run inherits, and the socket
/// it names where it is one; else the system's socket where
/// it is there; else the first installer's socket in the home that is there and in the
/// installer's own folder ([`super::its_own_in`]), then a Colima or Lima machine's
/// ([`machine_sockets`]). Of several, the first an engine listens on: one that ended leaves its
/// socket, or the system's link to it, behind. Each is held to [`trusted`] before it is asked, so
/// purlis connects to none it wouldn't use, and **is named as it was judged**: by the path it
/// resolved to. One that isn't trusted gives way to a trusted one an engine listens on, which is
/// logged, and Pool setup says so ([`passed_over`]); where none does, the first refusal is given.
/// `None` too where none is, and `docker` then says it reaches no engine. A `docker context` is
/// never followed.
///
/// **The socket is used only where no chat can put another in its place** ([`trusted`]): as it
/// resolves, in a folder only root writes, or in one every chat's sandbox holds. One elsewhere,
/// the window's own included, is refused, naming its folder.
pub fn engine(window: Option<&str>, places: &Places<'_>) -> Result<Option<String>, Refused> {
    let found = chosen(window, places);
    log_passed_over(match &found {
        Ok((Some(engine), Some(first))) => Some((first.clone(), engine.clone())),
        _ => None,
    });
    found.map(|(engine, _)| engine)
}

/// **The socket a run would have used and doesn't**: the first there is, where it isn't trusted and
/// [`engine`] names the engine at `used` in its place. It may be another engine than the one the
/// person's own `docker` reaches, so they are told of both.
pub fn passed_over(window: Option<&str>, places: &Places<'_>, used: &Path) -> Option<PathBuf> {
    match chosen(window, places) {
        Ok((Some(engine), first)) if engine == at_socket(used) => first,
        _ => None,
    }
}

/// The socket passed over, and the engine used in its place.
type PassedOver = Option<(PathBuf, String)>;

/// Logs what was passed over `now`, once for as long as it stays so: every run of `docker` asks.
fn log_passed_over(now: PassedOver) {
    static LOGGED: std::sync::Mutex<PassedOver> = std::sync::Mutex::new(None);
    let mut logged = LOGGED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((first, engine)) = to_log(&mut logged, now) {
        tracing::warn!(
            passed_over = %first.display(),
            used = %engine,
            "purlis passed over a Docker socket it doesn't use for the next one it does"
        );
    }
}

/// What of `now` is to be logged, where `logged` was last: nothing while it stays the same. Nothing
/// passed over is kept too, so the same one is logged again when it comes back.
fn to_log(logged: &mut PassedOver, now: PassedOver) -> PassedOver {
    if *logged == now {
        return None;
    }
    logged.clone_from(&now);
    now
}

/// [`engine`], and the socket passed over for it.
fn chosen(
    window: Option<&str>,
    places: &Places<'_>,
) -> Result<(Option<String>, Option<PathBuf>), Refused> {
    if let Some(host) = window.filter(|host| !host.is_empty()) {
        return match host.strip_prefix("unix://") {
            Some(socket) => {
                trusted(Path::new(socket), places).map(|at| (Some(at_socket(&at)), None))
            }
            // A host on the network is the person's own to name: nothing here can be swapped.
            None => Ok((None, None)),
        };
    }
    let homes = places.home.into_iter().flat_map(|home| {
        HOME_SOCKETS
            .iter()
            .filter(move |at| super::its_own_in(home, at))
            .map(move |at| home.join(at))
            .chain(machine_sockets(home))
    });
    let there: Vec<PathBuf> = std::iter::once(places.system.to_path_buf())
        .chain(homes)
        .filter(|socket| std::fs::symlink_metadata(socket).is_ok())
        .collect();
    let mut first_refused = None;
    let mut first_silent = None;
    for at in &there {
        match trusted(at, places) {
            // The only one there is named without being asked: docker says what it finds.
            Ok(socket) if there.len() == 1 || !dead(&socket) => {
                let passed_over = first_refused.map(|(at, _): (PathBuf, Refused)| at);
                return Ok((Some(at_socket(&socket)), passed_over));
            }
            Ok(socket) => {
                first_silent.get_or_insert(socket);
            }
            Err(why) => {
                first_refused.get_or_insert((at.clone(), why));
            }
        }
    }
    match first_refused {
        Some((_, why)) => Err(why),
        None => Ok((first_silent.as_deref().map(at_socket), None)),
    }
}

/// **Whether the engine a run is pointed at is on this machine** (#2050), and its socket if it
/// is: a `unix://` `DOCKER_HOST` of the window's (`window`) whose socket is trusted, or, with
/// none, the socket [`engine`] finds. Every other engine (`tcp://`, `ssh://`, any other
/// scheme) is another machine's as far as purlis can tell, and is refused in words, as is no
/// engine at all.
pub fn engine_on_this_machine(
    window: Option<&str>,
    places: &Places<'_>,
) -> Result<PathBuf, String> {
    if let Some(host) = window.filter(|host| !host.is_empty()) {
        return match host.strip_prefix("unix://") {
            Some(socket) => trusted(Path::new(socket), places).map_err(|why| why.0),
            None => Err(format!(
                "this machine's DOCKER_HOST is {}, an engine purlis cannot tell is on this \
                 machine",
                named_by_scheme(host)
            )),
        };
    }
    match engine(None, places).map_err(|why| why.0)? {
        Some(host) => Ok(PathBuf::from(host.trim_start_matches("unix://"))),
        None => Err("purlis finds no Docker engine on this machine".to_owned()),
    }
}

/// **A `DOCKER_HOST` named by its scheme alone** ("a tcp:// address"): the rest of the address
/// may hold a user and a password, and a refusal reaches whoever prints it. A value with no
/// scheme, or one that is not a plain word, is not quoted at all.
fn named_by_scheme(host: &str) -> String {
    match host.split_once("://") {
        Some((scheme, _))
            if !scheme.is_empty()
                && scheme
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')) =>
        {
            format!("a {scheme}:// address")
        }
        _ => "not a unix:// address".to_owned(),
    }
}

/// **`socket` as it resolves, where that is a place no chat can put another in**: in a
/// folder only root writes, or under one of [`HELD_IN_HOME`], [`HELD_IN_TMP`] or
/// [`HELD_IN_RUNTIME`] as they are themselves. Refused otherwise, with a sentence that names its
/// folder. **The path answered is the one judged**, and the one to use.
pub fn trusted(socket: &Path, places: &Places<'_>) -> Result<PathBuf, Refused> {
    let led = leads_to(socket);
    let resolved = led.as_deref().unwrap_or(socket);
    let folder = resolved.parent().unwrap_or(Path::new("/")).to_path_buf();
    let held = held_places(places);
    if let Some(judged) = &led
        && (only_root_writes(&folder) || held.iter().any(|place| judged.starts_with(place)))
    {
        return fits(judged).map(|()| judged.clone());
    }
    Err(refused(format!(
        "purlis points docker only at an engine whose socket is in a folder only root writes or \
         one no chat may write, and {} is in {}, so purlis ran no docker command; set \
         DOCKER_HOST, or link {SYSTEM_SOCKET}, to such a socket (purlis does not follow \
         `docker context`)",
        socket.display(),
        folder.display()
    )))
}

/// Refused where `socket` is longer than this system's sockets can be (`sun_path`, less its
/// closing zero), which a shorter link to it hides, saying what makes it shorter.
fn fits(socket: &Path) -> Result<(), Refused> {
    let most = if cfg!(target_os = "linux") {
        107
    } else {
        crate::sshroute::SOCKET_PATH_MOST
    };
    let long = socket.as_os_str().len();
    if long <= most {
        return Ok(());
    }
    Err(refused(format!(
        "the engine's socket is at {}, a path of {long} bytes, and a socket's path can have at most \
         {most} on this system, so purlis ran no docker command; a shorter link to it doesn't \
         help: give a Colima or Lima machine a shorter name, or use a Docker whose socket has a \
         shorter path, such as {SYSTEM_SOCKET}",
        socket.display()
    )))
}

/// The most links [`leads_to`] follows, as many as Linux itself does.
const MOST_LINKS: usize = 40;

/// **Where `socket` leads**: its path with every link followed, and, where nothing is at the end
/// of them (an engine that is gone), the path it would be at. `None` where that can't be told.
fn leads_to(socket: &Path) -> Option<PathBuf> {
    let mut at = socket.to_path_buf();
    'links: for _ in 0..MOST_LINKS {
        let mut there = at.clone();
        let mut missing = Vec::new();
        loop {
            if let Ok(resolved) = there.canonicalize() {
                return Some(
                    missing
                        .iter()
                        .rev()
                        .fold(resolved, |at, name| at.join(name)),
                );
            }
            let folder = there.parent()?;
            if let Ok(next) = std::fs::read_link(&there) {
                let next = folder.join(next);
                at = missing.iter().rev().fold(next, |at, name| at.join(name));
                continue 'links;
            }
            // A `..` past what isn't there has no name, and leads nowhere that can be told.
            missing.push(there.file_name()?.to_owned());
            there = folder.to_path_buf();
        }
    }
    None
}

/// The places [`trusted`] takes a socket under, each as it resolves and only where it is the
/// installer's own folder by exactly its name.
fn held_places(places: &Places<'_>) -> Vec<PathBuf> {
    let exactly = |base: &Path, at: &str| -> Option<PathBuf> {
        let real_base = base.canonicalize().ok()?;
        let found = base.join(at).canonicalize().ok()?;
        (found.as_os_str() == real_base.join(at).as_os_str()).then_some(found)
    };
    let mut out: Vec<PathBuf> = Vec::new();
    if let Some(home) = places.home {
        out.extend(
            HELD_IN_HOME
                .iter()
                .filter(|at| super::its_own_in(home, at))
                .filter_map(|at| exactly(home, at)),
        );
    }
    if let Some(tmp) = places.tmp {
        out.extend(exactly(tmp, HELD_IN_TMP));
    }
    if let Some(runtime) = places.runtime {
        out.extend(HELD_IN_RUNTIME.iter().filter_map(|at| exactly(runtime, at)));
    }
    out
}

/// Whether `folder` is written by root alone: root's, and written by neither its group nor
/// anyone else.
pub fn only_root_writes(folder: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata(folder).is_ok_and(|meta| meta.uid() == 0 && meta.mode() & 0o022 == 0)
}

/// What one run of `docker` is given: the folder its settings are in, held until the run
/// ends, and the variables it is run with.
pub struct Prepared {
    /// The run's folder, removed once this is dropped.
    folder: tempfile::TempDir,
    /// Its lock, held until then.
    lock: std::fs::File,
    /// Each variable and its value.
    pub env: Vec<(&'static str, OsString)>,
}

/// Where a run of `docker` is prepared from: this machine's environment, as the window has it.
pub struct Source<'a> {
    /// Where each run's folder is made: `<data>/docker-settings`.
    pub settings_in: &'a Path,
    /// The `PATH` the run is given: Docker's own folders ([`docker_folders`]), where the
    /// helpers it is handed were found.
    pub path: OsString,
    /// The person's home.
    pub home: Option<&'a Path>,
    /// The window's `DOCKER_CONFIG`, where Docker's own settings are when it names a folder.
    pub docker_config: Option<&'a Path>,
    /// The window's `DOCKER_HOST`.
    pub docker_host: Option<&'a str>,
    /// The window's temporary folder (`TMPDIR`).
    pub tmp: Option<&'a Path>,
    /// The window's runtime folder (`XDG_RUNTIME_DIR`).
    pub runtime: Option<&'a Path>,
    /// The system's own socket: [`SYSTEM_SOCKET`].
    pub system: &'a Path,
    /// **The socket of the forward of a pool on another machine** (#6266,
    /// [`crate::sshroute`]), where the run is for one: it is the run's engine, and nothing of
    /// the window's is.
    pub forwarded: Option<&'a Path>,
    /// **The engine of a pool reached over Docker's TLS API** (#6267, [`crate::tlsroute`]), where
    /// the run is for one: its route is the run's engine, and its files, checked against the
    /// pinned CA, are written into the run's folder for that run alone.
    pub tls: Option<&'a crate::tlsroute::Through>,
}

/// **A run's own folder under `settings_in`** (#2752): made fresh, `0700`, in a `0700`
/// `settings_in`, and held locked for as long as this is kept, so no sweep takes it (#2893).
/// Removed once dropped. A run of `docker` keeps its copy of Docker's settings there, and a
/// pool's SSH forward its pinned `known_hosts` (#6266).
pub struct RunFolder {
    folder: tempfile::TempDir,
    lock: std::fs::File,
}

impl RunFolder {
    /// Where it is.
    #[must_use]
    pub fn path(&self) -> &Path {
        self.folder.path()
    }

    /// **`contents` kept as `name` in it, `0600`**, made new.
    pub fn keep(&self, name: &str, contents: &[u8]) -> std::io::Result<PathBuf> {
        keep_in(self.folder.path(), name, contents)
    }
}

fn keep_in(folder: &Path, name: &str, contents: &[u8]) -> std::io::Result<PathBuf> {
    use std::os::unix::fs::OpenOptionsExt;
    let at = folder.join(name);
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&at)?;
    std::io::Write::write_all(&mut file, contents)?;
    Ok(at)
}

/// **Makes a run's folder in `settings_in`** ([`RunFolder`]), sweeping what runs left behind.
pub fn run_folder(settings_in: &Path) -> Result<RunFolder, Refused> {
    if let Some(why) = crate::datahome::refusal(settings_in) {
        return Err(refused(why));
    }
    let private = |at: &Path| {
        purlis_same_user::PrivateDirectory::open(at).map_err(|why| {
            refused(format!(
                "purlis could not make {} for docker's settings: {why}",
                at.display()
            ))
        })
    };
    private(settings_in)?;
    sweep(settings_in, std::time::SystemTime::now());
    let folder = tempfile::Builder::new()
        .prefix("run-")
        .tempdir_in(settings_in)
        .map_err(|why| {
            refused(format!(
                "purlis could not make a folder for docker's settings in {}: {why}",
                settings_in.display()
            ))
        })?;
    let held = private(folder.path())?;
    // Held for as long as the run goes, so no sweep takes its copy (#2893).
    let lock = held
        .replace_file(HELD, b"")
        .and_then(|()| std::fs::File::open(folder.path().join(HELD)))
        .and_then(|file| file.lock().map(|()| file))
        .map_err(|why| {
            refused(format!(
                "purlis could not hold the folder for docker's settings in {}: {why}",
                folder.path().display()
            ))
        })?;
    Ok(RunFolder { folder, lock })
}

/// **Prepares one run of `docker`**: Docker's settings read from where the window keeps them,
/// checked ([`checked`], with helpers held in [`docker_folders`]), and written to a folder made
/// for the run; `DOCKER_CONFIG` names it, `DOCKER_HOST` the engine ([`engine`]) and `PATH` the
/// folders its helpers are looked for in.
pub fn prepare(from: &Source<'_>) -> Result<Prepared, Refused> {
    let source = from
        .docker_config
        .filter(|folder| folder.is_absolute())
        .map(Path::to_path_buf)
        .or_else(|| from.home.map(|home| home.join(".docker")))
        .map(|folder| folder.join("config.json"));
    let read = source.as_deref().map(read_settings).unwrap_or_default();
    let folders = docker_folders();
    let settings = checked(&read, &|name| held_in(&folders, name));
    // A TLS pool's files are checked before anything is made: a CA that isn't the pinned one
    // refuses the run, and nothing is written (ADR 0123 §3).
    let material = from
        .tls
        .map(|tls| {
            tls.material()
                .map_err(|finding| refused(crate::poolsetup::connect_said(&finding)))
        })
        .transpose()?;

    let RunFolder { folder, lock } = run_folder(from.settings_in)?;
    let held = purlis_same_user::PrivateDirectory::open(folder.path()).map_err(|why| {
        refused(format!(
            "purlis could not make {} for docker's settings: {why}",
            folder.path().display()
        ))
    })?;
    held.replace_file("config.json", settings.to_string().as_bytes())
        .map_err(|why| {
            refused(format!(
                "purlis could not write docker's settings in {}: {why}",
                folder.path().display()
            ))
        })?;

    let mut env = vec![
        ("PATH", from.path.clone()),
        ("DOCKER_CONFIG", folder.path().as_os_str().to_owned()),
    ];
    // The key is on disk for this run alone: its folder is removed when the run ends, however it
    // ends, and one a run left behind outright is swept at the next run's start ([`sweep`]).
    if let (Some(tls), Some(material)) = (from.tls, &material) {
        for (name, contents) in [
            (crate::tlsroute::CA_PEM, material.ca.as_slice()),
            (crate::tlsroute::CERT_PEM, material.cert.as_slice()),
            (crate::tlsroute::KEY_PEM, material.key.as_slice()),
        ] {
            held.replace_file(name, contents).map_err(|why| {
                refused(format!(
                    "purlis could not write docker's TLS files in {}: {why}",
                    folder.path().display()
                ))
            })?;
        }
        env.push(("DOCKER_HOST", tls.route.spelled().into()));
        env.push(("DOCKER_TLS_VERIFY", "1".into()));
        env.push(("DOCKER_CERT_PATH", folder.path().as_os_str().to_owned()));
        return Ok(Prepared { folder, lock, env });
    }
    let places = Places {
        home: from.home,
        tmp: from.tmp,
        runtime: from.runtime,
        system: from.system,
    };
    // A pool on another machine is pointed at its own forward's socket alone (#6266): never the
    // window's DOCKER_HOST, never a context.
    let host = match from.forwarded {
        Some(socket) => Some(format!("unix://{}", socket.display())),
        None => engine(from.docker_host, &places)?,
    };
    if let Some(host) = host {
        // Podman's own client takes its engine from `CONTAINER_HOST`, and Docker's from
        // `DOCKER_HOST`: a pool's forward is named to both, so a Podman pool's runs reach it
        // too (#6269).
        if from.forwarded.is_some() {
            env.push(("CONTAINER_HOST", host.clone().into()));
        }
        env.push(("DOCKER_HOST", host.into()));
    }
    Ok(Prepared { folder, lock, env })
}

/// The folder under `settings_in` a typed sign-in on a pool's runner names as Docker's settings
/// (#2049). Not a run's, so no sweep takes it.
pub const SIGN_IN: &str = "sign-in";

/// **The settings a sign-in on a pool's runner runs `docker` with** (#2049): the folder
/// [`SIGN_IN`] under `settings_in`, private to this user and denied to every chat as the whole
/// of `settings_in` is, holding a `config.json` of `{}`. An `exec` on a local socket needs
/// nothing of Docker's own settings, so none of the person's `config.json` (its plugins, their
/// hooks, its contexts) is read by the line a shell types.
pub fn for_a_sign_in(settings_in: &Path) -> Result<PathBuf, Refused> {
    if let Some(why) = crate::datahome::refusal(settings_in) {
        return Err(refused(why));
    }
    let private = |at: &Path| {
        purlis_same_user::PrivateDirectory::open(at).map_err(|why| {
            refused(format!(
                "purlis could not make {} for docker's settings: {why}",
                at.display()
            ))
        })
    };
    private(settings_in)?;
    let folder = settings_in.join(SIGN_IN);
    private(&folder)?
        .replace_file("config.json", b"{}")
        .map_err(|why| {
            refused(format!(
                "purlis could not write docker's settings in {}: {why}",
                folder.display()
            ))
        })?;
    Ok(folder)
}

/// A run's variables, those it is not handed, and what is held until it ends.
pub type Parts = (
    Vec<(OsString, OsString)>,
    Vec<OsString>,
    Box<dyn Send + Sync>,
);

impl Prepared {
    /// **`contents` kept as `name` in the run's folder, `0600`**, for as long as the run goes:
    /// a file `docker` reads during the run (the runner's seccomp profile). Its path.
    pub fn keep(&self, name: &str, contents: &str) -> std::io::Result<PathBuf> {
        keep_in(self.folder.path(), name, contents.as_bytes())
    }

    /// Its variables, those not handed on, and what is held until the run ends, for a
    /// connector that runs `docker` itself (`purlis_host::CommandConnector::preparing`).
    pub fn into_parts(self) -> Parts {
        let env = self
            .env
            .into_iter()
            .map(|(name, value)| (OsString::from(name), value))
            .collect();
        let cleared = CLEARED.iter().map(OsString::from).collect();
        (env, cleared, Box::new((self.folder, self.lock)))
    }
}

/// How old a run's copy must be before it is taken as left behind (#2893).
pub const STALE_AFTER: std::time::Duration = std::time::Duration::from_secs(24 * 60 * 60);

/// The file in each run's folder the run holds locked for as long as it goes: a copy whose
/// lock can be taken belongs to no run.
const HELD: &str = "run.lock";

/// **Removes the copies runs left behind in `settings_in`** (#2893): each `run-*` folder not
/// changed in [`STALE_AFTER`] before `now` whose run is not going, which is a run that ended
/// outright. A run still going holds its folder's lock, and its copy stays however old. Nothing
/// but a run's folder is touched, nothing is followed through a link, and a `settings_in` that
/// is not a folder of its own sweeps nothing. How many went.
pub fn sweep(settings_in: &Path, now: std::time::SystemTime) -> usize {
    if !std::fs::symlink_metadata(settings_in).is_ok_and(|meta| meta.is_dir()) {
        return 0;
    }
    let Ok(entries) = std::fs::read_dir(settings_in) else {
        return 0;
    };
    let mut removed = 0;
    for entry in entries.flatten() {
        let a_run = entry.file_name().to_string_lossy().starts_with("run-");
        let Ok(meta) = std::fs::symlink_metadata(entry.path()) else {
            continue;
        };
        let stale = meta
            .modified()
            .ok()
            .and_then(|changed| now.duration_since(changed).ok())
            .is_some_and(|age| age >= STALE_AFTER);
        // A run's TLS key is never left for a day: a folder holding one whose run is gone goes
        // now (#6267).
        let holds_a_key =
            || std::fs::symlink_metadata(entry.path().join(crate::tlsroute::KEY_PEM)).is_ok();
        if !a_run || !meta.is_dir() || !(stale || holds_a_key()) || still_going(&entry.path()) {
            continue;
        }
        if std::fs::remove_dir_all(entry.path()).is_ok() {
            removed += 1;
        }
    }
    removed
}

/// Whether a run still holds the lock in `folder`.
fn still_going(folder: &Path) -> bool {
    let Ok(file) = std::fs::File::open(folder.join(HELD)) else {
        return false;
    };
    matches!(file.try_lock(), Err(std::fs::TryLockError::WouldBlock))
}

/// The copies left behind in this machine's `<data>/docker-settings`, swept as the app starts
/// ([`sweep`]).
pub fn sweep_at_start() -> usize {
    crate::datahome::root().map_or(0, |data| {
        sweep(&data.join(DIR), std::time::SystemTime::now())
    })
}

/// Docker's settings at `path`, read up to [`MOST_READ`]: an empty object where there are none,
/// where the file is not one, or where it is not JSON.
fn read_settings(path: &Path) -> serde_json::Value {
    use std::io::Read;
    let empty = || serde_json::Value::Object(serde_json::Map::new());
    let Ok(file) = std::fs::File::open(path) else {
        return empty();
    };
    if !file.metadata().is_ok_and(|meta| meta.is_file()) {
        return empty();
    }
    let mut text = String::new();
    if file.take(MOST_READ + 1).read_to_string(&mut text).is_err() || text.len() as u64 > MOST_READ
    {
        return empty();
    }
    serde_json::from_str(&text).unwrap_or_else(|_| empty())
}

#[cfg(test)]
mod tests;
