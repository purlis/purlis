// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A program for the Linux sandbox's tests, never shipped: as `sandbox-probe _sandbox …` it is
//! the wrap itself, exactly as `purlis _sandbox …` is; otherwise it tries one thing and prints
//! `ok` or the error's name, so a test reads what the sandbox let it do.

#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    if let Some(code) = purlis_linux_sandbox::serve_if_asked_telling(told_to) {
        std::process::exit(code);
    }
    let words: Vec<String> = std::env::args().skip(1).collect();
    let said = match probe::run(&words) {
        Ok(()) => "ok".to_owned(),
        Err(why) => why,
    };
    println!("{said}");
    std::process::ExitCode::SUCCESS
}

/// Where a test reads what the wrap told (#3396): each refusal as `<operation> <target>` on a line
/// of the file `PROBE_TOLD` names in the chat's environment, opened before the wrap holds itself,
/// so what the supervisor tells is written to a descriptor it already holds. None without one.
#[cfg(target_os = "linux")]
fn told_to(
    env: &[(std::ffi::OsString, std::ffi::OsString)],
) -> Option<purlis_linux_sandbox::refusal::Tell> {
    use std::io::Write;
    let (_, path) = env.iter().rev().find(|(key, _)| key == "PROBE_TOLD")?;
    let file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .ok()?;
    let file = std::sync::Mutex::new(file);
    Some(Box::new(move |refusal| {
        if let Ok(mut file) = file.lock() {
            let _ = writeln!(file, "{} {}", refusal.operation, refusal.target);
        }
    }))
}

#[cfg(not(target_os = "linux"))]
fn main() {}

#[cfg(target_os = "linux")]
mod probe {
    use std::io::{Read, Write};
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::UnixStream;

    fn name(why: &std::io::Error) -> String {
        match why.raw_os_error() {
            Some(code) => format!("{:?}", nix::errno::Errno::from_raw(code)),
            None => why.to_string(),
        }
    }

    /// The terminal at `path`, never taken as a controlling one and never waited for.
    fn terminal(path: &str, writes: bool) -> std::io::Result<std::fs::File> {
        use std::os::unix::fs::OpenOptionsExt;
        std::fs::OpenOptions::new()
            .read(!writes)
            .write(writes)
            .custom_flags(libc::O_NOCTTY | libc::O_NONBLOCK)
            .open(path)
    }

    fn name_of(at: &std::path::Path, why: &std::io::Error) -> String {
        format!("{}: {}", at.display(), name(why))
    }

    fn io<T>(got: std::io::Result<T>) -> Result<(), String> {
        got.map(drop).map_err(|why| name(&why))
    }

    fn nix<T>(got: nix::Result<T>) -> Result<(), String> {
        got.map(drop).map_err(|why| format!("{why:?}"))
    }

    /// One `openat2` of `path` from the folder `from`, and what is done with what it gives.
    fn opened_by_openat2(from: &str, kind: &str, resolve: &str, path: &str) -> Result<(), String> {
        use nix::fcntl::{OFlag, OpenHow, ResolveFlag, open, openat, openat2};
        use nix::sys::stat::Mode;
        let said = |why: nix::errno::Errno| format!("{why:?}");
        let mut held = ResolveFlag::empty();
        for word in resolve.split('+').filter(|word| !word.is_empty()) {
            held |= match word {
                "beneath" => ResolveFlag::RESOLVE_BENEATH,
                "in-root" => ResolveFlag::RESOLVE_IN_ROOT,
                "no-links" => ResolveFlag::RESOLVE_NO_SYMLINKS,
                "no-magic" => ResolveFlag::RESOLVE_NO_MAGICLINKS,
                "no-xdev" => ResolveFlag::RESOLVE_NO_XDEV,
                other => return Err(format!("no resolve flag {other}")),
            };
        }
        // As GNU tar opens each folder it unpacks into.
        let folder = OFlag::O_PATH | OFlag::O_DIRECTORY | OFlag::O_NOFOLLOW;
        let (flags, mode) = match kind {
            "read" => (OFlag::O_RDONLY, Mode::empty()),
            "folder" | "make-in" => (folder, Mode::empty()),
            "path" => (OFlag::O_PATH, Mode::empty()),
            "make" => (
                OFlag::O_CREAT | OFlag::O_EXCL | OFlag::O_WRONLY,
                Mode::from_bits_truncate(0o644),
            ),
            "write" => (OFlag::O_WRONLY, Mode::empty()),
            other => return Err(format!("no kind {other}")),
        };
        let start = open(from, OFlag::O_PATH | OFlag::O_DIRECTORY, Mode::empty()).map_err(said)?;
        let how = OpenHow::new()
            .flags(flags | OFlag::O_CLOEXEC)
            .mode(mode)
            .resolve(held);
        let got = openat2(&start, path, how).map_err(said)?;
        match kind {
            "read" => io(std::fs::File::from(got).read(&mut [0u8; 1])),
            "make" | "write" => io(std::fs::File::from(got).write_all(b"x")),
            "make-in" => {
                let made = openat(
                    &got,
                    "made",
                    OFlag::O_CREAT | OFlag::O_EXCL | OFlag::O_WRONLY,
                    Mode::from_bits_truncate(0o644),
                )
                .map_err(said)?;
                io(std::fs::File::from(made).write_all(b"x"))
            }
            _ => Ok(()),
        }
    }

    pub(super) fn run(words: &[String]) -> Result<(), String> {
        let word = |at: usize| words.get(at).map(String::as_str).unwrap_or("");
        match word(0) {
            "write" => io(std::fs::write(word(1), b"x")),
            "append" => io(std::fs::OpenOptions::new()
                .append(true)
                .open(word(1))
                .and_then(|mut file| file.write_all(b"x"))),
            "read" => io(std::fs::read(word(1))),
            "list" => io(std::fs::read_dir(word(1)).map(|it| it.count())),
            "mkdir" => io(std::fs::create_dir(word(1))),
            "rename" => io(std::fs::rename(word(1), word(2))),
            "link" => io(std::fs::hard_link(word(1), word(2))),
            "symlink" => io(std::os::unix::fs::symlink(word(1), word(2))),
            "unlink" => io(std::fs::remove_file(word(1))),
            "rmdir" => io(std::fs::remove_dir(word(1))),
            "chmod" => io(std::fs::set_permissions(
                word(1),
                std::fs::Permissions::from_mode(u32::from_str_radix(word(2), 8).unwrap_or(0o755)),
            )),
            "truncate" => io(std::fs::OpenOptions::new()
                .write(true)
                .open(word(1))
                .and_then(|file| file.set_len(0))),
            "mkfifo" => nix(nix::unistd::mkfifo(
                word(1),
                nix::sys::stat::Mode::from_bits_truncate(0o644),
            )),
            "tmpfile-link" => {
                use std::os::unix::fs::OpenOptionsExt;
                let file = std::fs::OpenOptions::new()
                    .write(true)
                    .custom_flags(libc::O_TMPFILE)
                    .open(word(1))
                    .map_err(|why| name(&why))?;
                let at = format!("/proc/self/fd/{}", std::os::fd::AsRawFd::as_raw_fd(&file));
                nix(nix::unistd::linkat(
                    nix::fcntl::AT_FDCWD,
                    at.as_str(),
                    nix::fcntl::AT_FDCWD,
                    word(2),
                    nix::fcntl::AtFlags::AT_SYMLINK_FOLLOW,
                ))
            }
            "tcp" => io(std::net::TcpStream::connect((
                word(1),
                word(2).parse::<u16>().unwrap_or(0),
            ))
            .and_then(|mut stream| {
                stream.write_all(b"hi")?;
                let mut back = [0u8; 2];
                stream.read_exact(&mut back)
            })),
            "udp" => io(std::net::UdpSocket::bind("0.0.0.0:0").and_then(|socket| {
                socket.send_to(b"x", (word(1), word(2).parse::<u16>().unwrap_or(0)))
            })),
            "unix" => io(UnixStream::connect(word(1)).and_then(|mut stream| {
                stream.write_all(b"hi")?;
                let mut back = [0u8; 2];
                stream.read_exact(&mut back)
            })),
            // A socket that listens with no bind of its own: the kernel would bind it to a port
            // it picks, on every interface.
            "listen-unbound" => {
                let family = if word(1) == "6" {
                    nix::sys::socket::AddressFamily::Inet6
                } else {
                    nix::sys::socket::AddressFamily::Inet
                };
                nix(nix::sys::socket::socket(
                    family,
                    nix::sys::socket::SockType::Stream,
                    nix::sys::socket::SockFlag::empty(),
                    None,
                )
                .and_then(|socket| {
                    nix::sys::socket::listen(&socket, nix::sys::socket::Backlog::new(1)?)
                }))
            }
            // A thread with a descriptor table of its own listens on its own socket, never
            // bound, at the number where the process's table holds a bound one.
            "listen-unshared" => {
                use nix::sys::socket::{
                    AddressFamily, Backlog, SockFlag, SockType, UnixAddr, bind, listen, socket,
                };
                use std::os::fd::AsRawFd;
                let bound = socket(
                    AddressFamily::Unix,
                    SockType::Stream,
                    SockFlag::empty(),
                    None,
                )
                .map_err(|why| format!("{why:?}"))?;
                bind(
                    bound.as_raw_fd(),
                    &UnixAddr::new_abstract(word(1).as_bytes())
                        .map_err(|why| format!("{why:?}"))?,
                )
                .map_err(|why| format!("{why:?}"))?;
                std::thread::spawn(move || {
                    let mut at = bound;
                    nix(
                        nix::sched::unshare(nix::sched::CloneFlags::CLONE_FILES).and_then(|()| {
                            let own = socket(
                                AddressFamily::Inet,
                                SockType::Stream,
                                SockFlag::empty(),
                                None,
                            )?;
                            nix::unistd::dup2(&own, &mut at)?;
                            listen(&at, Backlog::new(1)?)
                        }),
                    )
                })
                .join()
                .unwrap_or_else(|_| Err("the thread panicked".to_owned()))
            }
            // A server started on an address and port, as a dev server is (#2019): bound and
            // listening, whatever it is bound to in the end.
            "serve-on" => io(std::net::TcpListener::bind((
                word(1),
                word(2).parse::<u16>().unwrap_or(0),
            ))),
            // A test server on a port the system picks (#3396), as Go's `httptest` starts one:
            // bound on the address asked for at port 0, then reached at the port it got, or at
            // the port given after the address instead, with its server still listening.
            "serve-and-dial" => {
                let listener =
                    std::net::TcpListener::bind((word(1), 0)).map_err(|why| name(&why))?;
                let port = listener.local_addr().map_err(|why| name(&why))?.port();
                let dialled = word(2).parse::<u16>().unwrap_or(port);
                std::thread::spawn(move || {
                    for mut stream in listener.incoming().flatten() {
                        let mut got = [0u8; 2];
                        if stream.read_exact(&mut got).is_ok() {
                            let _ = stream.write_all(&got);
                        }
                    }
                });
                io(
                    std::net::TcpStream::connect(("127.0.0.1", dialled)).and_then(|mut stream| {
                        stream.write_all(b"hi")?;
                        let mut back = [0u8; 2];
                        stream.read_exact(&mut back)
                    }),
                )
            }
            // A test server that stopped (#3396): bound on 127.0.0.1 at port 0, listening, closed,
            // then dialled at the port it had. It prints the port once bound and `closed` once
            // closed, and waits for a line after each. Between the two the test binds the port
            // too, which both sockets allow (`SO_REUSEADDR`) while neither listens: so the port
            // is never let go for another program to take.
            "picked-closed-dial" => {
                use nix::sys::socket::{
                    AddressFamily, Backlog, SockFlag, SockType, SockaddrIn, bind, getsockname,
                    listen, setsockopt, socket, sockopt,
                };
                use std::os::fd::AsRawFd;
                let said = |why: nix::errno::Errno| format!("{why:?}");
                let told_to_go_on = |step: &str| {
                    println!("{step}");
                    match std::io::stdin().read_line(&mut String::new()) {
                        Ok(read) if read > 0 => Ok(()),
                        _ => Err("no go".to_owned()),
                    }
                };
                let server = socket(
                    AddressFamily::Inet,
                    SockType::Stream,
                    SockFlag::SOCK_CLOEXEC,
                    None,
                )
                .map_err(said)?;
                bind(server.as_raw_fd(), &SockaddrIn::new(127, 0, 0, 1, 0)).map_err(said)?;
                // After the bind, which puts a socket of the supervisor's in this one's place.
                setsockopt(&server, sockopt::ReuseAddr, &true).map_err(said)?;
                let port = getsockname::<SockaddrIn>(server.as_raw_fd())
                    .map_err(said)?
                    .port();
                told_to_go_on(&port.to_string())?;
                listen(&server, Backlog::new(128).map_err(said)?).map_err(said)?;
                drop(server);
                told_to_go_on("closed")?;
                io(
                    std::net::TcpStream::connect(("127.0.0.1", port)).and_then(|mut stream| {
                        stream.write_all(b"hi")?;
                        let mut back = [0u8; 2];
                        stream.read_exact(&mut back)
                    }),
                )
            }
            // A datagram socket bound on 127.0.0.1 at a port the system picks (#3396).
            "udp-bind" => io(std::net::UdpSocket::bind(("127.0.0.1", 0))),
            // A user namespace of its own, as the browser engine's sandbox makes one (#3298).
            "user-namespace" => nix(nix::sched::unshare(nix::sched::CloneFlags::CLONE_NEWUSER)),
            // A server on a unix socket at a path (#2019).
            "serve-at" => io(std::os::unix::net::UnixListener::bind(word(1))),
            // A server on an abstract unix socket: bound, then listening.
            "abstract-listen" => {
                use std::os::linux::net::SocketAddrExt;
                io(std::os::unix::net::SocketAddr::from_abstract_name(word(1))
                    .and_then(|at| std::os::unix::net::UnixListener::bind_addr(&at)))
            }
            "abstract" => {
                use std::os::linux::net::SocketAddrExt;
                let at = std::os::unix::net::SocketAddr::from_abstract_name(word(1))
                    .map_err(|why| name(&why))?;
                io(UnixStream::connect_addr(&at))
            }
            "signal-parent" => nix(nix::sys::signal::kill(
                nix::unistd::getppid(),
                nix::sys::signal::Signal::SIGCONT,
            )),
            "undumpable" => {
                nix(nix::sys::prctl::set_dumpable(false))?;
                // Still served: a write the profile allows is still made.
                io(std::fs::write(word(1), b"x"))
            }
            "status" => {
                let status =
                    std::fs::read_to_string("/proc/self/status").map_err(|why| name(&why))?;
                let field = |key: &str| {
                    status
                        .lines()
                        .find_map(|line| line.strip_prefix(key))
                        .map(|it| it.trim().to_owned())
                        .unwrap_or_default()
                };
                Err(format!(
                    "seccomp={} filters={} nnp={}",
                    field("Seccomp:"),
                    field("Seccomp_filters:"),
                    field("NoNewPrivs:")
                ))
            }
            "path-then-read" => {
                use std::os::unix::fs::OpenOptionsExt;
                let held = std::fs::OpenOptions::new()
                    .read(true)
                    .custom_flags(libc::O_PATH)
                    .open(word(1))
                    .map_err(|why| name(&why))?;
                let again = format!("/proc/self/fd/{}", std::os::fd::AsRawFd::as_raw_fd(&held));
                io(std::fs::read(again))
            }
            "path-wait-read" => {
                use std::os::unix::fs::OpenOptionsExt;
                let held = std::fs::OpenOptions::new()
                    .read(true)
                    .custom_flags(libc::O_PATH)
                    .open(word(1))
                    .map_err(|why| name(&why))?;
                while std::fs::symlink_metadata(word(2)).is_err() {
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                let again = format!("/proc/self/fd/{}", std::os::fd::AsRawFd::as_raw_fd(&held));
                io(std::fs::read(again))
            }
            "read-at" => {
                use nix::fcntl::{OFlag, open, openat};
                use nix::sys::stat::Mode;
                let folder = open(word(1), OFlag::O_PATH | OFlag::O_DIRECTORY, Mode::empty())
                    .map_err(|why| format!("{why:?}"))?;
                nix(openat(&folder, word(2), OFlag::O_RDONLY, Mode::empty()))
            }
            // Each `openat2` named after the folder it starts from, as `<kind>:<resolve>:<path>`:
            // what it answered, a line each (#10408). A descriptor it gives is then used as its
            // kind says: read, listed, or a file made and written through it.
            "openat2" => {
                let mut said = Vec::new();
                for asked in &words[2..] {
                    let mut parts = asked.splitn(3, ':');
                    let mut part = || parts.next().unwrap_or("");
                    let (kind, resolve, path) = (part(), part(), part());
                    let answer = match opened_by_openat2(word(1), kind, resolve, path) {
                        Ok(()) => "ok".to_owned(),
                        Err(why) => why,
                    };
                    said.push(format!("{asked} {answer}"));
                }
                Err(said.join("\n"))
            }
            "touch" => {
                use nix::sys::stat::{UtimensatFlags, utimensat};
                use nix::sys::time::TimeSpec;
                nix(utimensat(
                    nix::fcntl::AT_FDCWD,
                    word(1),
                    &TimeSpec::new(1, 0),
                    &TimeSpec::new(1, 0),
                    UtimensatFlags::FollowSymlink,
                ))
            }
            "chown" => nix(nix::unistd::chown(
                word(1),
                Some(nix::unistd::getuid()),
                Some(nix::unistd::getgid()),
            )),
            // The terminal at a name, for writing or for reading, as a program opens one it does
            // not mean to take as its own.
            "terminal-write" => io(terminal(word(1), true).and_then(|mut it| it.write_all(b"x"))),
            "terminal-read" => io(terminal(word(1), false)),
            // The terminal on standard input by its name, then as `/dev/tty`.
            "own-terminal" => {
                let name = std::fs::read_link("/proc/self/fd/0").map_err(|why| name(&why))?;
                for at in [name.as_path(), std::path::Path::new("/dev/tty")] {
                    let mut it = terminal(&at.display().to_string(), true)
                        .map_err(|why| name_of(at, &why))?;
                    nix(nix::sys::termios::tcgetattr(&it))?;
                    io(it.write_all(b"own\r\n"))?;
                }
                Ok(())
            }
            // A terminal of the program's own, its far end opened by name as `openpty` may.
            "terminal-of-its-own" => {
                use nix::fcntl::OFlag;
                use nix::pty::{grantpt, posix_openpt, ptsname_r, unlockpt};
                let mut near = posix_openpt(OFlag::O_RDWR | OFlag::O_NOCTTY)
                    .map_err(|why| format!("{why:?}"))?;
                nix(grantpt(&near))?;
                nix(unlockpt(&near))?;
                let at = ptsname_r(&near).map_err(|why| format!("{why:?}"))?;
                let mut far = terminal(&at, true).map_err(|why| name(&why))?;
                io(far.write_all(b"m"))?;
                let mut got = [0u8; 1];
                io(near.read_exact(&mut got))?;
                (got == *b"m")
                    .then_some(())
                    .ok_or_else(|| "nothing came through".to_owned())
            }
            "exit" => std::process::exit(word(1).parse().unwrap_or(0)),
            other => Err(format!("no probe {other}")),
        }
    }
}
