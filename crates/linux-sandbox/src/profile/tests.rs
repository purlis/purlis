// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::net::IpAddr;
use std::path::Path;

use super::*;

fn read(text: &str) -> Profile {
    Profile::parse(text).expect("a profile purlis writes")
}

fn write(path: &str) -> Op<'_> {
    Op::File {
        what: FileOp::WriteData,
        path: Path::new(path),
        kind: Kind::Regular,
    }
}

fn create(path: &str, kind: Kind) -> Op<'_> {
    Op::File {
        what: FileOp::Create,
        path: Path::new(path),
        kind,
    }
}

fn reads(path: &str) -> Op<'_> {
    Op::File {
        what: FileOp::ReadData,
        path: Path::new(path),
        kind: Kind::Regular,
    }
}

/// A connection to `ip` on `port`, from a machine whose interfaces are at `own`.
fn tcp_from(own: Option<&[&str]>, ip: &str, port: u16) -> Op<'static> {
    let at = |ip: &str| ip.parse::<IpAddr>().expect("an address");
    let own: Option<Vec<IpAddr>> = own.map(|own| own.iter().map(|one| at(one)).collect());
    Op::Connect(Remote::Ip {
        ip: at(ip),
        port,
        here: on_this_machine(at(ip), own.as_deref()),
    })
}

const OWN: &[&str] = &["127.0.0.1", "192.168.1.7", "2001:db8::7"];

fn tcp(ip: &str, port: u16) -> Op<'static> {
    tcp_from(Some(OWN), ip, port)
}

const FULL: &str = r#"(version 1)
(deny default)
(allow process-exec)
(allow signal (target same-sandbox))
(allow file-read*)
(allow mach-lookup
  (global-name "com.apple.logd"))
(allow network-outbound (remote ip "localhost:4100"))
(allow network-outbound (remote unix-socket (path-literal "/run/purlis/hooks.sock")))
(allow file-write*
  (subpath "/home/u/p/w")
  (subpath "/tmp/chat")
  (literal "/dev/null"))
(deny file-read* file-write* (subpath "/home/u/p/.purlis/vaults"))
(deny file-write* (literal "/home/u/p/w"))
(deny file-write* (regex "^/home/u/p/w/(.*/)?\\.git/hooks(/.*)?$"))
(deny file-write-create (require-all (vnode-type DIRECTORY) (regex #"^/home/u/p/w/(.*/)?\.git/modules/.+")))
"#;

#[test]
fn a_write_inside_a_granted_folder_is_allowed_and_one_outside_is_not() {
    let profile = read(FULL);
    assert!(profile.allows(&write("/home/u/p/w/src/main.rs")));
    assert!(profile.allows(&write("/tmp/chat/x")));
    assert!(!profile.allows(&write("/home/u/p/notes.md")));
    assert!(
        !profile.allows(&write("/home/u/p/wx")),
        "a sibling sharing a prefix"
    );
    assert!(!profile.allows(&write("/etc/passwd")));
}

#[test]
fn the_last_rule_that_matches_decides() {
    let profile = read(FULL);
    assert!(profile.allows(&reads("/etc/passwd")));
    assert!(!profile.allows(&reads("/home/u/p/.purlis/vaults/ops.json")));
    assert!(!profile.allows(&reads("/home/u/p/.purlis/vaults")));
    assert!(profile.allows(&reads("/home/u/p/.purlis/vaultsx")));
}

#[test]
fn a_protected_name_is_held_at_any_depth_of_a_written_folder() {
    let profile = read(FULL);
    assert!(!profile.allows(&create(
        "/home/u/p/w/a/b/.git/hooks/pre-commit",
        Kind::Regular
    )));
    assert!(!profile.allows(&create("/home/u/p/w/.git/hooks", Kind::Directory)));
    assert!(profile.allows(&create("/home/u/p/w/a/.git/hookz", Kind::Regular)));
}

#[test]
fn a_folder_pinned_as_an_entry_is_not_written_but_what_is_in_it_is() {
    let profile = read(FULL);
    let unlink = Op::File {
        what: FileOp::Unlink,
        path: Path::new("/home/u/p/w"),
        kind: Kind::Directory,
    };
    assert!(!profile.allows(&unlink));
    assert!(profile.allows(&create("/home/u/p/w/new", Kind::Regular)));
}

#[test]
fn a_rule_on_one_kind_of_entry_leaves_the_others() {
    let profile = read(FULL);
    assert!(!profile.allows(&create("/home/u/p/w/.git/modules/x", Kind::Directory)));
    assert!(profile.allows(&create("/home/u/p/w/.git/modules/x", Kind::Regular)));
}

#[test]
fn only_the_proxy_port_on_this_machine_is_reached() {
    let profile = read(FULL);
    assert!(profile.allows(&tcp("127.0.0.1", 4100)));
    assert!(profile.allows(&tcp("::1", 4100)));
    assert!(!profile.allows(&tcp("127.0.0.1", 4101)));
    assert!(
        !profile.allows(&tcp("93.184.216.34", 4100)),
        "another machine on the proxy's port"
    );
    assert!(!profile.allows(&tcp("::ffff:93.184.216.34", 4100)));
}

#[test]
fn only_the_named_unix_socket_is_reached() {
    let profile = read(FULL);
    let unix = |path: Option<&'static str>| Op::Connect(Remote::Unix(path.map(Path::new)));
    assert!(profile.allows(&unix(Some("/run/purlis/hooks.sock"))));
    assert!(!profile.allows(&unix(Some("/run/user/1000/bus"))));
    assert!(!profile.allows(&unix(None)), "an abstract socket");
}

#[test]
fn the_floor_reaches_other_machines_but_no_port_or_socket_of_this_one() {
    let profile = read(
        r#"(version 1)
(allow default)
(deny network-outbound (remote unix-socket))
(deny network-outbound (remote ip "localhost:*"))
(allow network-outbound (remote ip "localhost:4100"))
(deny file-write* (regex #"^/(.*/)?\.git/hooks(/.*)?$"))
"#,
    );
    assert!(profile.allows(&tcp("93.184.216.34", 443)));
    assert!(profile.allows(&tcp("127.0.0.1", 4100)));
    assert!(!profile.allows(&tcp("127.0.0.1", 22)));
    assert!(!profile.allows(&tcp("127.8.0.1", 22)));
    assert!(!profile.allows(&Op::Connect(Remote::Unix(Some(Path::new("/x"))))));
    assert!(profile.allows(&write("/etc/x")));
    assert!(!profile.allows(&create("/srv/r/.git/hooks/post-merge", Kind::Regular)));
}

const FLOOR: &str = r#"(version 1)
(allow default)
(deny network-outbound (remote ip "localhost:*"))
(allow network-outbound (remote ip "localhost:4100"))
"#;

#[test]
fn the_floor_reaches_this_machine_only_on_a_given_port() {
    let profile = read(FLOOR);
    for ip in [
        "127.0.0.1",
        "127.8.0.1",
        "::1",
        "::ffff:127.0.0.1",
        "0.0.0.0",
        "::",
        "::ffff:0.0.0.0",
        "192.168.1.7",
        "::ffff:192.168.1.7",
        "2001:db8::7",
    ] {
        assert!(!profile.allows(&tcp(ip, 22)), "{ip}");
    }
    for ip in ["192.168.1.8", "::ffff:93.184.216.34", "2001:db8::8"] {
        assert!(profile.allows(&tcp(ip, 22)), "{ip} is another machine");
    }
}

#[test]
fn a_port_given_to_a_chat_is_given_on_the_loopback_interface_alone() {
    let profile = read(FLOOR);
    for ip in ["127.0.0.1", "::1", "0.0.0.0", "::"] {
        assert!(profile.allows(&tcp(ip, 4100)), "{ip}");
    }
    for ip in ["192.168.1.7", "::ffff:192.168.1.7", "2001:db8::7"] {
        assert!(!profile.allows(&tcp(ip, 4100)), "{ip}");
    }
}

#[test]
fn the_address_list_is_required_before_any_connect() {
    let profile = read(FLOOR);
    for own in [None, Some(&[][..])] {
        assert!(profile.allows(&tcp_from(own, "127.0.0.1", 4100)));
        for ip in ["93.184.216.34", "192.168.1.7", "2001:db8::8"] {
            assert!(!profile.allows(&tcp_from(own, ip, 443)), "{ip}");
        }
    }
}

/// The rule the floor's profile holds IPv6 by on macOS, read here as Seatbelt applies it.
#[test]
fn a_profile_that_denies_ipv6_still_gives_back_a_port_on_loopback() {
    let profile = read(
        r#"(version 1)
(allow default)
(deny network-outbound (remote ip "localhost:*"))
(deny network-outbound (require-all (socket-domain AF_INET6) (remote ip "*:*")))
(allow network-outbound (remote ip "localhost:4100"))
"#,
    );
    assert!(profile.allows(&tcp("93.184.216.34", 443)));
    assert!(!profile.allows(&tcp("2001:db8::8", 443)));
    assert!(profile.allows(&tcp("::1", 4100)));
    assert!(!profile.allows(&tcp("::1", 4101)));
}

#[test]
fn a_rule_held_but_inside_an_exception_is_given_back() {
    let profile = read(
        r#"(version 1)
(deny default)
(allow file-read*)
(deny file-read* file-write* (require-all (subpath "/h/.codex") (require-not (subpath "/h/.codex/packages"))))
"#,
    );
    assert!(!profile.allows(&reads("/h/.codex/auth.json")));
    assert!(profile.allows(&reads("/h/.codex/packages/codex")));
}

#[test]
fn a_rule_purlis_did_not_expect_refuses_the_whole_profile() {
    for text in [
        "(version 1)\n(allow file-write* (path-regex \"x\"))\n",
        "(version 1)\n(allow file-write-everything (subpath \"/x\"))\n",
        "(version 1)\n(import \"system.sb\")\n",
        "(version 1)\n(allow file-write* (subpath \"/x\")\n",
        "(version 1)\n(allow network-outbound (remote tcp \"*:443\"))\n",
    ] {
        assert!(Profile::parse(text).is_err(), "read: {text}");
    }
}

#[test]
fn rules_for_what_linux_has_no_counterpart_of_are_left_aside() {
    let profile = read(
        r#"(version 1)
(deny default)
(allow mach-lookup (global-name "com.apple.trustd.agent"))
(allow ipc-posix-shm-read* (ipc-posix-name-prefix "apple.cfprefs."))
(allow file-ioctl (literal "/dev/ptmx") (regex #"^/dev/ttys[0-9]+$"))
(deny process-exec (literal "/bin/launchctl"))
(deny appleevent-send)
(allow file-read*)
(deny file-read-xattr (require-all (subpath "/plane") (require-not (subpath "/plane/code"))))
"#,
    );
    assert!(profile.allows(&reads("/x")));
    assert!(!profile.allows(&write("/x")));
}

#[test]
fn a_quoted_string_keeps_its_escaped_characters() {
    let profile =
        read("(version 1)\n(deny default)\n(allow file-write* (literal \"/a \\\"b\\\" \\\\c\"))\n");
    assert!(profile.allows(&write("/a \"b\" \\c")));
}

#[test]
fn what_a_profile_writes_and_reaches_is_listed_for_the_kernel_s_own_rules() {
    let profile = read(FULL);
    let reach = profile.reach();
    assert_eq!(reach.ports, vec![4100]);
    assert!(!reach.any_host);
    assert!(
        reach
            .written
            .contains(&Path::new("/home/u/p/w").to_path_buf())
    );
    assert!(
        reach
            .written
            .contains(&Path::new("/tmp/chat").to_path_buf())
    );
    let floor = read("(version 1)\n(allow default)\n");
    assert!(floor.reach().any_host);
    assert_eq!(floor.reach().written, vec![Path::new("/").to_path_buf()]);
    let regex = read(
        "(version 1)\n(deny default)\n(allow file-write* (regex \"^/d/opencode/log/.+$\") (regex \"^/d/opencode\\\\.db(-wal)?$\"))\n",
    );
    assert_eq!(
        regex.reach().written,
        vec![
            Path::new("/d/opencode/log").to_path_buf(),
            Path::new("/d").to_path_buf()
        ]
    );
}

/// #2019: a chat may bind the one socket its profile names to serve on, and no other; the
/// socket is listed for the supervisor's own rules.
#[test]
fn a_chat_binds_the_one_socket_it_serves_on() {
    let socket = "/data/serve/chat-1/5173.sock";
    let profile = read(&format!(
        "{FULL}(allow network-bind (local unix-socket (path-literal \"{socket}\")))\n\
         (allow network-inbound (local unix-socket (path-literal \"{socket}\")))\n\
         (allow file-write-create file-write-unlink (literal \"{socket}\"))\n"
    ));
    assert!(profile.allows(&Op::BindUnix(Path::new(socket))));
    assert!(!profile.allows(&Op::BindUnix(Path::new("/data/serve/chat-1/5174.sock"))));
    assert!(!profile.allows(&Op::BindUnix(Path::new("/tmp/other.sock"))));
    assert_eq!(
        profile.reach().serves,
        vec![Path::new(socket).to_path_buf()]
    );
    // Its folder is written by the supervisor's own rules, whether or not the socket is there.
    assert!(
        profile
            .reach()
            .written
            .contains(&Path::new("/data/serve/chat-1").to_path_buf())
    );
    assert!(!read(FULL).allows(&Op::BindUnix(Path::new(socket))));
    for text in [
        "(version 1)\n(allow network-bind (local unix-socket (subpath \"/data\")))\n",
        "(version 1)\n(allow network-bind (local unix-socket (path-literal \"relative.sock\")))\n",
        "(version 1)\n(allow network-bind (local tcp \"localhost:5173\"))\n",
    ] {
        assert!(Profile::parse(text).is_err(), "read: {text}");
    }
}

#[test]
fn a_program_starts_from_where_the_rules_allow_it() {
    let roots = |text: &str| read(text).starts_from();
    assert_eq!(roots(FULL), [PathBuf::from("/")]);
    assert_eq!(
        roots("(version 1)\n(allow default)\n"),
        [PathBuf::from("/")]
    );
    assert_eq!(
        roots("(version 1)\n(allow default)\n(deny process-exec (literal \"/bin/at\"))\n"),
        [PathBuf::from("/")]
    );
    assert!(roots("(version 1)\n(deny default)\n(allow file-read*)\n").is_empty());
    assert_eq!(
        roots(
            "(version 1)\n(deny default)\n\
             (allow process-exec (subpath \"/usr/bin\") (literal \"/opt/one\"))\n\
             (allow file-read* process-exec (subpath \"/opt/ext\"))\n\
             (allow process-exec (subpath \"/usr/bin\"))\n"
        ),
        [
            PathBuf::from("/usr/bin"),
            PathBuf::from("/opt/one"),
            PathBuf::from("/opt/ext")
        ]
    );
    assert!(
        roots("(version 1)\n(allow process-exec)\n(deny process-exec)\n").is_empty(),
        "an unfiltered deny takes back what came before it"
    );
}

#[test]
fn a_start_the_kernel_cannot_name_refuses_the_profile() {
    for filter in [
        "(regex \"^/opt/.*\")",
        "(require-not (subpath \"/opt\"))",
        "(vnode-type REGULAR-FILE)",
    ] {
        let text = format!("(version 1)\n(deny default)\n(allow process-exec {filter})\n");
        assert!(Profile::parse(&text).is_err(), "{filter} was read");
    }
}

/// #2019: the supervisor binds a chat's socket only at a path its profile names to serve on,
/// whatever else the profile allows: a floor chat, which `(allow default)` lets do nearly
/// anything, serves on no other socket of this user's, and never replaces one.
#[test]
fn a_chat_serves_only_where_its_profile_names_a_socket_to_serve_on() {
    let own = "/run/user/1000/purlis-serve/0123456789abcdef/5173.sock";
    let floor = read("(version 1)\n(allow default)\n");
    for other in [
        "/run/user/1000/bus",
        "/data/.purlis/app/hooks.sock",
        "/run/user/1000/purlis-serve/fedcba9876543210/5173.sock",
        own,
    ] {
        assert!(!floor.serves_at(Path::new(other)), "{other}");
    }
    let served = read(&format!(
        "(version 1)\n(allow default)\n\
         (allow network-bind (local unix-socket (path-literal \"{own}\")))\n"
    ));
    assert!(served.serves_at(Path::new(own)));
    assert!(!served.serves_at(Path::new("/run/user/1000/bus")));
    assert!(!served.serves_at(Path::new("5173.sock")));
    // A socket the chat may not make or take away there is not served on either.
    let held = read(&format!(
        "(version 1)\n(allow default)\n\
         (allow network-bind (local unix-socket (path-literal \"{own}\")))\n\
         (deny file-write-unlink (literal \"{own}\"))\n"
    ));
    assert!(!held.serves_at(Path::new(own)));
}

/// **`ports = "off"`, as purlis writes it** (#7105): every local socket and loopback port
/// allowed, then purlis's own sockets denied by a `path-regex`, after them so they win.
const PORTS_OFF: &str = r#"(version 1)
(allow default)
(deny network-outbound (remote unix-socket))
(deny network-outbound (remote ip "localhost:*"))
(allow network-outbound (remote unix-socket))
(allow network-outbound (remote ip "localhost:*"))
(deny network-outbound (remote unix-socket (path-regex #"/\.([pP][uU][rR][lL][iI][sS]|[cC][hH][aA][rR][tT][eE][rR])/")))
(deny network-outbound (remote unix-socket (path-regex #"/([hH][oO][oO][kK][sS]|purlisd[^/]*)\.[sS][oO][cC][kK]$")))
(deny network-outbound (remote ip "localhost:4100"))
"#;

#[test]
fn with_ports_off_a_chat_reads_the_profile_and_reaches_other_sockets_but_not_purlis_own() {
    let profile = read(PORTS_OFF);
    let unix = |path: Option<&'static str>| Op::Connect(Remote::Unix(path.map(Path::new)));
    // Another program's socket, an abstract one and a loopback port are reached. The abstract
    // one is reached only at the profile level: the supervisor refuses an abstract or unnamed
    // connect before the profile is asked, so a chat never gets one through.
    assert!(profile.allows(&unix(Some("/var/run/docker.sock"))));
    assert!(profile.allows(&unix(None)));
    assert!(profile.allows(&tcp("127.0.0.1", 5432)));
    // Purlis's own stay denied, by folder and by name, in any case.
    for held in [
        "/work/p/.purlis/hooks.sock",
        "/work/p/.CHARTER/x/y.sock",
        "/run/user/1000/hooks.sock",
        "/run/user/1000/Hooks.SOCK",
        "/run/user/1000/purlisd-7.sock",
    ] {
        assert!(!profile.allows(&unix(Some(held))), "{held}");
    }
    assert!(!profile.allows(&tcp("127.0.0.1", 4100)));
    assert!(!profile.allows(&tcp("192.168.1.7", 4100)));
    // A name that only looks like one is not held.
    assert!(profile.allows(&unix(Some("/run/user/1000/purlisd-7.sock.bak"))));
}

/// **The forge-root deny** (#7302): ports off also holds the folder every run's forge route is made
/// in, `(path-regex #"^<escaped root>/")`, then gives this chat's own `proxy.sock` back by name.
/// The root is escaped as purlis writes it, so one with regex metacharacters must still match only
/// itself.
#[test]
fn with_ports_off_the_forge_root_is_denied_and_only_this_chats_own_socket_is_given_back() {
    let profile = read(
        r#"(version 1)
(allow default)
(allow network-outbound (remote unix-socket))
(deny network-outbound (remote unix-socket (path-regex #"^/run/user/1000/purlis\+\(x\)\.y\[1\]/")))
(allow network-outbound (remote unix-socket (path-literal "/run/user/1000/purlis+(x).y[1]/4242/proxy.sock")))
"#,
    );
    let unix = |path: &'static str| Op::Connect(Remote::Unix(Some(Path::new(path))));
    // Another run's socket under the root is denied, and so is anything else beneath it.
    assert!(!profile.allows(&unix("/run/user/1000/purlis+(x).y[1]/9999/proxy.sock")));
    assert!(!profile.allows(&unix("/run/user/1000/purlis+(x).y[1]/other.sock")));
    // This chat's own is given back.
    assert!(profile.allows(&unix("/run/user/1000/purlis+(x).y[1]/4242/proxy.sock")));
    // The metacharacters are literal: a look-alike root, or the root as a mere prefix, is not held.
    assert!(profile.allows(&unix("/run/user/1000/purlisxxxyy1/9999/proxy.sock")));
    assert!(profile.allows(&unix("/run/user/1000/purlis+(x).y[1]x/9999/proxy.sock")));
    assert!(profile.allows(&unix(
        "/other/run/user/1000/purlis+(x).y[1]/9999/proxy.sock"
    )));
}

#[test]
fn a_socket_pattern_that_does_not_compile_is_refused_never_allowed() {
    let why = Profile::parse(
        r#"(version 1)
(allow default)
(deny network-outbound (remote unix-socket (path-regex #"/(unclosed")))
"#,
    )
    .expect_err("a pattern that does not compile is not read");
    assert!(why.to_string().contains("the socket pattern"), "{why}");
}

/// #10320: a folder is moved whole, so a move across the edge of where a held name may be written
/// would carry the name past its rule.
#[test]
fn a_move_stays_between_places_that_hold_the_same_names() {
    let profile = read(
        "(version 1)\n(deny default)\n(allow file-write* (subpath \"/w\") (subpath \"/c\"))\n\
         (deny file-write* (regex \"^/w/(.*/)?\\\\.vscode(/.*)?$\"))\n\
         (deny file-write* file-link (require-all (regex \"^/c/(.*/)?\\\\.vscode(/.*)?$\") (require-not (subpath \"/c/src\"))))\n\
         (deny file-write* (require-all (subpath \"/h\") (require-not (subpath \"/h/packages\"))))\n",
    );
    assert!(profile.allows(&write("/c/src/a/.vscode/tasks.json")));
    assert!(!profile.allows(&write("/c/a/.vscode/tasks.json")));
    let moves = |from: &str, to: &str| profile.may_move(Path::new(from), Path::new(to));
    for (from, to) in [
        ("/c/src/a", "/w/a"),
        ("/w/a", "/c/src/a"),
        ("/c/src/a", "/c/a"),
        ("/c/src", "/c/aside"),
    ] {
        assert!(!moves(from, to), "{from} to {to}");
    }
    for (from, to) in [
        ("/c/src/a", "/c/src/b"),
        ("/w/a", "/w/b"),
        ("/c/a", "/c/src-beside"),
        // A rule on a whole folder, and not on a name at any depth, is no such edge.
        ("/h/packages/a", "/w/a"),
    ] {
        assert!(moves(from, to), "{from} to {to}");
    }
}

/// #10344: the same edge round folders named by a pattern, as `node_modules` at any depth is. The
/// folder itself is on the inside, as it would bring its packages with it; a folder that only
/// holds one is not, since what is in it stays below that name.
#[test]
fn a_move_stays_on_its_side_of_every_folder_a_pattern_frees() {
    let profile = read(
        "(version 1)\n(deny default)\n(allow file-write* (subpath \"/w\"))\n\
         (deny file-write* file-link (require-all (regex \"^/w/(.*/)?\\\\.vscode(/.*)?$\") \
         (require-not (subpath \"/w/src\")) \
         (require-not (regex \"^/w/(.*/)?node_modules(/.*)?$\"))))\n",
    );
    assert!(profile.allows(&write("/w/app/node_modules/p/.vscode/tasks.json")));
    assert!(!profile.allows(&write("/w/app/.vscode/tasks.json")));
    let moves = |from: &str, to: &str| profile.may_move(Path::new(from), Path::new(to));
    for (from, to) in [
        ("/w/app/node_modules/p", "/w/app/p"),
        ("/w/app/p", "/w/app/node_modules/p"),
        ("/w/app/node_modules", "/w/app/aside"),
        ("/w/app/aside", "/w/app/node_modules"),
        ("/w/app/node_modules/p", "/w/app/node_modules_old/p"),
        ("/w/src/a", "/w/app/node_modules/a"),
    ] {
        assert!(!moves(from, to), "{from} to {to}");
    }
    for (from, to) in [
        ("/w/app/node_modules/p", "/w/app/node_modules/.p-a1B2c3"),
        ("/w/app/node_modules/p", "/w/lib/node_modules/p"),
        ("/w/app/node_modules", "/w/lib/node_modules"),
        ("/w/app", "/w/app-renamed"),
        ("/w/src/a", "/w/src/b"),
    ] {
        assert!(moves(from, to), "{from} to {to}");
    }
}

/// #7352: Codex's profile allows `file-lock` on its state stores for SQLite under Seatbelt. A
/// Linux lock needs nothing beyond opening the file, so the rule reads and grants no path.
#[test]
fn a_file_lock_rule_reads_and_grants_no_path() {
    let profile = read(
        "(version 1)\n(deny default)\n(allow file-lock (regex \"^/d/[a-z_]+_[0-9]+\\\\.sqlite(-wal|-shm|-journal)?$\"))\n",
    );
    assert!(!profile.allows(&reads("/d/state_5.sqlite")));
    assert!(!profile.allows(&write("/d/state_5.sqlite")));
    assert!(profile.reach().written.is_empty());
}
