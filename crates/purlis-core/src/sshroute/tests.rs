// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::path::Path;

use super::*;

const KEY: &str =
    "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAINiGzfjDDJsgYLYCmdkf8Fel9sE6Ma14Y2+c33Y/qZ2n";

fn key() -> HostKey {
    HostKey::parse(KEY).unwrap()
}

/// The value given to `-o name=…` in `args`, where there is one.
fn option<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.windows(2).find_map(|two| {
        (two[0] == "-o")
            .then(|| two[1].strip_prefix(&format!("{name}=")))
            .flatten()
    })
}

#[test]
fn a_route_is_read_and_spelled_back_as_docker_spells_it() {
    for text in [
        "ssh://build-box",
        "ssh://me@build-box",
        "ssh://me@build-box:2222",
        "ssh://me@build-box:2222/var/run/docker.sock",
        "ssh://me@[fd00::1]:2222/run/user/1000/docker.sock",
        "ssh://box/run/podman/podman.sock",
    ] {
        assert_eq!(Route::parse(text).unwrap().spelled(), text);
    }
    let route = Route::parse("ssh://me@build-box:2222/var/run/docker.sock").unwrap();
    assert_eq!(route.user(), Some("me"));
    assert_eq!(route.host(), "build-box");
    assert_eq!(route.port(), Some(2222));
    assert_eq!(route.socket(), Some("/var/run/docker.sock"));
}

#[test]
fn plain_tcp_is_refused_with_the_reason_and_the_ways_forward() {
    let why = Route::parse("tcp://build-box:2375").unwrap_err();
    assert_eq!(why, PLAIN_TCP);
    assert!(why.contains("anyone who can reach that port"), "{why}");
    assert!(why.contains("ssh://") && why.contains("TLS"), "{why}");
}

#[test]
fn a_host_or_user_ssh_could_take_for_an_option_is_refused() {
    for text in [
        "ssh://-oProxyCommand=evil",
        "ssh://-oProxyCommand=evil@box",
        "ssh://me@-box",
        "ssh://me@box lan",
        "ssh://me@box;rm",
        "ssh://",
        "ssh://me@box:0",
        "ssh://me@box:99999",
        "ssh://me@box/relative sock",
        "ssh://me@box/var/run/a:b.sock",
        "ssh://me@box/var/../etc/shadow",
        "ssh://me@box/var/run/$(id).sock",
    ] {
        assert!(Route::parse(text).is_err(), "{text} was read");
    }
}

#[test]
fn a_socket_found_at_connect_is_written_into_the_route() {
    let route = Route::parse("ssh://me@box").unwrap();
    let found = route.with_socket("/run/user/1000/docker.sock").unwrap();
    assert_eq!(found.spelled(), "ssh://me@box/run/user/1000/docker.sock");
    assert!(
        Route::parse("ssh://me@box")
            .unwrap()
            .with_socket("not/absolute")
            .is_err()
    );
}

#[test]
fn a_host_key_is_read_with_its_fingerprint_as_ssh_keygen_prints_it() {
    let key = HostKey::parse(&format!("{KEY} someone@somewhere")).unwrap();
    assert_eq!(key.spelled(), KEY);
    assert_eq!(key.algorithm(), "ssh-ed25519");
    // `ssh-keygen -lf` of the same key.
    assert_eq!(
        key.fingerprint(),
        "SHA256:dmeCC9oOb+c7VYVBSUAdgQchZHZQyXKWgKnGQxfh2rA"
    );
}

#[test]
fn a_key_whose_blob_names_another_algorithm_is_no_key() {
    let (_, blob) = KEY.split_once(' ').unwrap();
    assert!(HostKey::parse(&format!("ssh-rsa {blob}")).is_err());
    assert!(HostKey::parse("ssh-ed25519 not-base64!").is_err());
    assert!(HostKey::parse("ssh-ed25519").is_err());
}

#[test]
fn the_forward_trusts_the_pinned_key_alone_under_the_pools_alias() {
    let route = Route::parse("ssh://me@box:2222/var/run/docker.sock").unwrap();
    let args = forward_args(
        &route,
        "build",
        Path::new("/data/docker-settings/run-x/known_hosts"),
        Path::new("/data/engine-links/build/docker.sock"),
    )
    .unwrap();
    // Held by a pipe from purlis, never left behind (`-N` would outlive it): see HELD_BY.
    assert_eq!(args[0], "-T");
    assert!(!args.contains(&"-N".to_owned()));
    assert_eq!(option(&args, "StrictHostKeyChecking"), Some("yes"));
    assert_eq!(
        option(&args, "UserKnownHostsFile"),
        Some("\"/data/docker-settings/run-x/known_hosts\"")
    );
    assert_eq!(option(&args, "GlobalKnownHostsFile"), Some("/dev/null"));
    assert_eq!(option(&args, "KnownHostsCommand"), Some("none"));
    assert_eq!(option(&args, "VerifyHostKeyDNS"), Some("no"));
    assert_eq!(option(&args, "UpdateHostKeys"), Some("no"));
    assert_eq!(option(&args, "HostKeyAlias"), Some("purlis-pool-build"));
    assert_eq!(
        known_hosts("build", &key()),
        format!("purlis-pool-build {KEY}\n")
    );
}

#[test]
fn the_forward_shares_no_connection_asks_nothing_and_hands_nothing_on() {
    let route = Route::parse("ssh://me@box/var/run/docker.sock").unwrap();
    let args = forward_args(&route, "build", Path::new("/k"), Path::new("/s")).unwrap();
    for (name, value) in [
        ("ControlMaster", "no"),
        ("ControlPath", "none"),
        ("BatchMode", "yes"),
        ("PasswordAuthentication", "no"),
        ("KbdInteractiveAuthentication", "no"),
        ("ForwardAgent", "no"),
        ("ForwardX11", "no"),
        ("PermitLocalCommand", "no"),
        ("ExitOnForwardFailure", "yes"),
        ("StreamLocalBindUnlink", "yes"),
        ("StreamLocalBindMask", "0177"),
    ] {
        assert_eq!(option(&args, name), Some(value), "{name}");
    }
}

#[test]
fn a_lost_connection_is_noticed_within_a_minute() {
    let route = Route::parse("ssh://me@box/var/run/docker.sock").unwrap();
    let args = forward_args(&route, "build", Path::new("/k"), Path::new("/s")).unwrap();
    let every: u32 = option(&args, "ServerAliveInterval")
        .unwrap()
        .parse()
        .unwrap();
    let count: u32 = option(&args, "ServerAliveCountMax")
        .unwrap()
        .parse()
        .unwrap();
    assert!(every * count <= 60, "{every} × {count}");
}

#[test]
fn the_forward_ends_with_the_socket_pair_and_the_destination_after_its_options() {
    let route = Route::parse("ssh://me@box:2222/run/user/1000/docker.sock").unwrap();
    let args = forward_args(
        &route,
        "build",
        Path::new("/k"),
        Path::new("/data/engine-links/build/docker.sock"),
    )
    .unwrap();
    let tail = &args[args.len() - 7..];
    assert_eq!(
        tail,
        [
            "-p",
            "2222",
            "-L",
            "/data/engine-links/build/docker.sock:/run/user/1000/docker.sock",
            "--",
            "me@box",
            HELD_BY,
        ]
    );
}

#[test]
fn a_route_with_no_socket_yet_opens_no_forward() {
    let route = Route::parse("ssh://me@box").unwrap();
    assert!(forward_args(&route, "build", Path::new("/k"), Path::new("/s")).is_err());
}

#[test]
fn a_first_contact_learns_the_key_and_signs_in_with_nothing() {
    let route = Route::parse("ssh://me@box").unwrap();
    let args = contact_args(&route, Path::new("/run/known_hosts")).unwrap();
    assert_eq!(option(&args, "StrictHostKeyChecking"), Some("accept-new"));
    assert_eq!(
        option(&args, "UserKnownHostsFile"),
        Some("\"/run/known_hosts\"")
    );
    assert_eq!(option(&args, "PubkeyAuthentication"), Some("no"));
    // A system's ssh_config may hash names (Debian's and Ubuntu's do): the key is found by its
    // alias only when it is written plainly.
    assert_eq!(option(&args, "HashKnownHosts"), Some("no"));
    assert_eq!(option(&args, "PasswordAuthentication"), Some("no"));
    assert_eq!(option(&args, "KbdInteractiveAuthentication"), Some("no"));
    assert_eq!(option(&args, "ForwardAgent"), Some("no"));
    assert_eq!(&args[args.len() - 3..], ["--", "me@box", "true"]);
}

#[test]
fn the_key_a_first_contact_met_is_read_from_what_ssh_wrote() {
    let written = format!("purlis-first-contact {KEY}\n");
    assert_eq!(key_met(&written), Some(key()));
    assert_eq!(key_met(""), None);
    assert_eq!(key_met(&format!("another-host {KEY}\n")), None);
}

#[test]
fn the_probe_runs_pinned_and_checks_only_the_socket_a_route_names() {
    let found = Route::parse("ssh://me@box").unwrap();
    let args = probe_args(&found, "build", Path::new("/k")).unwrap();
    assert_eq!(option(&args, "StrictHostKeyChecking"), Some("yes"));
    assert!(args.last().unwrap().contains(PROBE));
    let named = Route::parse("ssh://me@box/run/podman/podman.sock").unwrap();
    let args = probe_args(&named, "build", Path::new("/k")).unwrap();
    assert!(
        args.last()
            .unwrap()
            .starts_with("exec sh -c 's=/run/podman/podman.sock;")
    );
}

#[test]
fn the_probe_looks_where_docker_and_podman_keep_their_sockets_in_order() {
    let at = |needle: &str| PROBE.find(needle).unwrap();
    assert!(at("/var/run/docker.sock") < at("$r/docker.sock"));
    assert!(at("$r/docker.sock") < at("/run/podman/podman.sock"));
    assert!(at("/run/podman/podman.sock") < at("$r/podman/podman.sock"));
    assert!(at("$r/podman/podman.sock") < at("$HOME/.docker/run/docker.sock"));
}

/// **Docker a person runs as themselves is found on the other machine** (D7): Docker Desktop on a
/// Mac need not make the system's socket, and Colima never does, so each is found in the home
/// folder. The system's own places are pointed elsewhere, as this machine may run Docker.
#[test]
fn the_probe_finds_docker_a_person_runs_in_their_home_folder() {
    use std::os::unix::net::UnixListener;
    for kept in [
        ".docker/run/docker.sock",
        ".orbstack/run/docker.sock",
        ".rd/docker.sock",
        ".colima/default/docker.sock",
        ".colima/work/docker.sock",
        ".lima/docker/sock/docker.sock",
    ] {
        let home = tempfile::tempdir().unwrap();
        let socket = home.path().join(kept);
        std::fs::create_dir_all(socket.parent().unwrap()).unwrap();
        let _listening = UnixListener::bind(&socket).unwrap();
        let script = PROBE
            .replace("/var/run/docker.sock", "/nowhere/docker.sock")
            .replace("/run/podman/podman.sock", "/nowhere/podman.sock");
        let ran = crate::forklock::output(
            std::process::Command::new("sh")
                .args(["-c", &script])
                .env("HOME", home.path())
                .env("XDG_RUNTIME_DIR", home.path().join("run")),
        )
        .unwrap();
        assert_eq!(ran.status.code(), Some(0), "{kept}");
        assert_eq!(
            answered(&String::from_utf8(ran.stdout).unwrap()),
            socket.to_str(),
            "{kept}"
        );
    }
}

#[test]
fn a_socket_path_too_long_for_this_system_is_refused_with_a_shorter_name_to_choose() {
    let long = Path::new("/a").join("b".repeat(80));
    let why = socket_of(&long, "a-pool-with-a-rather-long-name").unwrap_err();
    assert!(why.contains("too long"), "{why}");
    assert!(socket_of(Path::new("/data/engine-links"), "build").is_ok());
}

#[test]
fn ssh_settings_are_read_from_what_ssh_g_prints() {
    let printed = "user me\nhostname 10.0.0.5\nport 2222\nproxyjump none\n\
                   userknownhostsfile ~/.ssh/known_hosts ~/.ssh/known_hosts2\n";
    let resolved = connect::resolved_from(printed).unwrap();
    assert_eq!(resolved.hostname, "10.0.0.5");
    assert_eq!(resolved.port, 2222);
    assert_eq!(resolved.user, "me");
    assert!(!resolved.proxied);
    assert_eq!(resolved.known_hosts.len(), 2);
    let jumped = connect::resolved_from("hostname box\nproxyjump bastion\n").unwrap();
    assert!(jumped.proxied);
}

#[test]
fn the_machines_ssh_settings_name_are_offered_once_each_and_patterns_never() {
    let config = "Host build-box gpu\n  User me\nHost *.internal !bad\nhost=nas\n\
                  Host build-box\nHost -oProxyCommand=x\nMatch host foo\n";
    assert_eq!(hosts_in(config), ["build-box", "gpu", "nas"]);
}

#[test]
fn the_forward_takes_no_command_tunnel_or_forward_clearing_from_the_persons_settings() {
    let route = Route::parse("ssh://me@box/var/run/docker.sock").unwrap();
    let args = forward_args(&route, "build", Path::new("/k"), Path::new("/s")).unwrap();
    // On ssh's command line the first value wins over every ssh_config's.
    for (name, value) in [
        ("RemoteCommand", "none"),
        ("Tunnel", "no"),
        ("RequestTTY", "no"),
        ("PermitLocalCommand", "no"),
        // `yes` would clear the forward purlis asks for too.
        ("ClearAllForwardings", "no"),
    ] {
        assert_eq!(option(&args, name), Some(value), "{name}");
    }
    assert_eq!(args.iter().filter(|arg| *arg == "-L").count(), 1);
    assert!(
        !args
            .iter()
            .any(|arg| arg == "-R" || arg == "-D" || arg == "-w")
    );
}

#[test]
fn a_sign_in_a_probe_and_a_first_contact_forward_nothing_and_run_only_their_command() {
    let route = Route::parse("ssh://me@box").unwrap();
    for args in [
        sign_in_args(&route, "build", Path::new("/k")).unwrap(),
        probe_args(&route, "build", Path::new("/k")).unwrap(),
        contact_args(&route, Path::new("/scratch")).unwrap(),
    ] {
        assert_eq!(option(&args, "ClearAllForwardings"), Some("yes"));
        assert_eq!(option(&args, "RemoteCommand"), Some("none"));
        assert_eq!(option(&args, "Tunnel"), Some("no"));
    }
}

#[test]
fn settings_that_would_ride_on_the_forward_are_named_from_what_ssh_g_prints() {
    let clean = "user me\nhostname box\ntunnel false\nsessiontype default\nstdinnull no\n\
                 forkafterauthentication no\nclearallforwardings no\n";
    assert!(connect::not_carried(clean).is_empty());
    let carrying = "user me\nlocalforward [localhost]:8080 [localhost]:80\n\
                    remoteforward [localhost]:9000 [localhost]:22\ndynamicforward [localhost]:1080\n\
                    tunnel point-to-point\nsessiontype none\nstdinnull yes\n\
                    forkafterauthentication yes\n";
    assert_eq!(
        connect::not_carried(carrying),
        [
            "LocalForward",
            "RemoteForward",
            "DynamicForward",
            "Tunnel",
            "SessionType",
            "StdinNull",
            "ForkAfterAuthentication",
        ]
    );
    // Named once, however many lines.
    assert_eq!(
        connect::not_carried("localforward 1 2\nlocalforward 3 4\n"),
        ["LocalForward"]
    );
}

/// **A setting purlis won't connect with is refused with a way out that works wherever it stands**,
/// under `Host *` too, and with no claim of what purlis can't turn off: it can, for some.
#[test]
fn a_setting_purlis_wont_connect_with_is_refused_with_a_way_out_under_every_host_entry() {
    for settings in [&["Tunnel"][..], &["LocalForward", "Tunnel"]] {
        let why = connect::carried_refused("box", settings);
        assert!(why.contains(&settings.join(", ")), "{why}");
        assert!(why.contains("another Host entry"), "{why}");
        assert!(why.contains("Host * !NAME"), "{why}");
        assert!(!why.contains("can't turn"), "{why}");
    }
}

/// An `ssh` whose `-G` prints `settings`.
#[cfg(unix)]
fn an_ssh_set_to(folder: &Path, settings: &str) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt as _;
    let ssh = folder.join("ssh");
    std::fs::write(&ssh, format!("#!/bin/sh\ncat <<'END'\n{settings}\nEND\n")).unwrap();
    std::fs::set_permissions(&ssh, std::fs::Permissions::from_mode(0o755)).unwrap();
    ssh
}

/// **A `Host` entry's forwards refuse a machine only where purlis opens a forward there**: for
/// Docker, in words that say what to do, and never for a machine reached without it. What would
/// end a session of purlis's refuses either.
#[cfg(unix)]
#[test]
fn a_hosts_own_forwards_are_no_reason_to_refuse_a_machine_without_docker() {
    let route = Route::parse("ssh://me@box").unwrap();
    let dir = tempfile::tempdir().unwrap();
    let forwards = "user me\nhostname box\nlocalforward 8080 [localhost]:80\n\
                    remoteforward 9000 [localhost]:22\ndynamicforward 1080\ntunnel false";
    let ssh = an_ssh_set_to(dir.path(), forwards);
    assert_eq!(
        connect::resolve_native(&ssh, &route).unwrap().hostname,
        "box"
    );
    let Err(connect::Finding::Here(why)) = connect::resolve(&ssh, &route) else {
        panic!("Docker's route takes a forward of the person's");
    };
    assert!(
        why.contains("LocalForward, RemoteForward, DynamicForward"),
        "{why}"
    );
    assert!(why.contains("another Host entry"), "{why}");

    let ssh = an_ssh_set_to(dir.path(), "user me\nhostname box\nstdinnull yes");
    let Err(connect::Finding::Here(why)) = connect::resolve_native(&ssh, &route) else {
        panic!("a session with no input is taken");
    };
    assert!(why.contains("StdinNull"), "{why}");
}

#[test]
fn the_unspecified_address_is_no_machine_to_reach() {
    for route in [
        "ssh://me@[::]",
        "ssh://me@[::]:22",
        "ssh://me@::",
        "ssh://me@[0:0:0:0:0:0:0:0]",
    ] {
        assert!(Route::parse(route).is_err(), "{route}");
    }
    // Nor is a string of colons that is no address.
    assert!(Route::parse("ssh://me@[:::]").is_err());
    assert!(Route::parse("ssh://me@[1::2::3]").is_err());
    let loopback = Route::parse("ssh://me@[::1]:2222").unwrap();
    assert_eq!(loopback.host(), "::1");
    assert!(Route::parse("ssh://me@[fe80::1]").is_ok());
}

#[test]
fn ssh_keygen_is_the_one_path_names() {
    let dir = tempfile::tempdir().unwrap();
    let keygen = dir.path().join("ssh-keygen");
    std::fs::write(&keygen, "#!/bin/sh\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&keygen, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let path = dir.path().display().to_string();
    assert_eq!(connect::keygen_on(Some(&path)), Some(keygen));
    let empty = tempfile::tempdir().unwrap();
    assert_eq!(
        connect::keygen_on(Some(&empty.path().display().to_string())),
        None
    );
}

#[test]
fn the_forwards_session_ends_the_whole_connection_once_purlis_lets_go() {
    // It waits on purlis's pipe, then ends the session's own sshd process, which takes every
    // channel the connection holds with it (a `docker exec` too), so ssh here ends.
    assert!(HELD_BY.contains("read line"), "{HELD_BY}");
    assert!(HELD_BY.contains("kill -HUP \"$PPID\""), "{HELD_BY}");
    assert!(HELD_BY.starts_with("exec sh -c '"), "{HELD_BY}");
}

// --- Podman over SSH (#6269) ------------------------------------------------------------------

/// What `podman system connection list --format json` prints, as Podman 4 and 5 write it.
const CONNECTIONS: &str = r#"[
  {"Name": "build-box", "URI": "ssh://me@build-box:22/run/user/1000/podman/podman.sock",
   "Identity": "/home/me/.ssh/id_ed25519", "IsMachine": false, "Default": true, "ReadWrite": true},
  {"Name": "podman-machine-default", "URI": "ssh://core@127.0.0.1:50123/run/user/501/podman/podman.sock",
   "Identity": "/home/me/.local/share/containers/podman/machine/machine", "IsMachine": true,
   "Default": false, "ReadWrite": true},
  {"Name": "rootful", "URI": "ssh://root@build-box/run/podman/podman.sock", "Identity": "",
   "IsMachine": false, "Default": false, "ReadWrite": true},
  {"Name": "here", "URI": "unix:///run/podman/podman.sock", "Identity": "", "IsMachine": false},
  {"Name": "odd-key", "URI": "ssh://me@build-box/run/podman/podman.sock",
   "Identity": "keys/%h", "IsMachine": false}
]"#;

#[test]
fn a_podman_connection_is_read_into_the_ssh_route_to_its_socket_with_its_key_file() {
    let read = podman_connections_in(CONNECTIONS);
    let names: Vec<&str> = read.iter().map(|one| one.name.as_str()).collect();
    // A Podman machine of this machine's own is this machine; a socket here is no route; a key
    // file ssh would read tokens in is no key file.
    assert_eq!(names, ["build-box", "rootful"]);
    let first = &read[0].route;
    assert_eq!(
        first.spelled(),
        "ssh://me@build-box:22/run/user/1000/podman/podman.sock"
    );
    assert_eq!(first.socket(), Some("/run/user/1000/podman/podman.sock"));
    assert_eq!(
        first.identity(),
        Some(Path::new("/home/me/.ssh/id_ed25519"))
    );
    assert_eq!(read[1].route.identity(), None);
    assert!(podman_connections_in("not json").is_empty());
}

#[test]
fn the_forward_check_asks_sshd_for_one_channel_to_the_engines_socket_pinned_and_runs_nothing() {
    let route = Route::parse("ssh://me@box/var/run/docker.sock").unwrap();
    let args = forward_check_args(&route, "build", Path::new("/k")).unwrap();
    assert_eq!(option(&args, "StrictHostKeyChecking"), Some("yes"));
    assert_eq!(option(&args, "UserKnownHostsFile"), Some("\"/k\""));
    assert_eq!(option(&args, "ExitOnForwardFailure"), Some("yes"));
    assert_eq!(option(&args, "ClearAllForwardings"), Some("yes"));
    let w = args.iter().position(|arg| arg == "-W").unwrap();
    assert_eq!(args[w + 1], "/var/run/docker.sock");
    // The destination is the last word: `-W` runs no command there.
    assert_eq!(&args[args.len() - 2..], ["--", "me@box"]);
    assert!(
        forward_check_args(
            &Route::parse("ssh://me@box").unwrap(),
            "build",
            Path::new("/k")
        )
        .is_err(),
        "no socket, nothing to ask for"
    );
}

#[test]
fn a_routes_key_file_is_handed_to_every_ssh_it_runs() {
    let route = Route::parse("ssh://me@build-box:2222/run/user/1000/podman/podman.sock")
        .unwrap()
        .with_identity(Path::new("/home/me/.ssh/id_ed25519"))
        .unwrap();
    let identity = |args: &[String]| {
        args.windows(2)
            .find(|two| two[0] == "-i")
            .map(|two| two[1].clone())
    };
    let known = Path::new("/k/known_hosts");
    for args in [
        forward_args(&route, "p", known, Path::new("/l/docker.sock")).unwrap(),
        sign_in_args(&route, "p", known).unwrap(),
        probe_args(&route, "p", known).unwrap(),
        forward_check_args(&route, "p", known).unwrap(),
        contact_args(&route, Path::new("/k/scratch")).unwrap(),
        connect::settings_args(&route),
    ] {
        assert_eq!(
            identity(&args).as_deref(),
            Some("/home/me/.ssh/id_ed25519"),
            "{args:?}"
        );
        // Before the destination, where ssh reads it as an option.
        let at = args.iter().position(|arg| arg == "--").unwrap();
        assert!(args.iter().position(|arg| arg == "-i").unwrap() < at);
    }
    // Not part of Docker's spelling, which has no place for it.
    assert!(!route.spelled().contains("id_ed25519"));
}

#[test]
fn a_key_file_ssh_could_misread_is_refused() {
    let route = Route::parse("ssh://me@build-box").unwrap();
    for bad in [
        "relative/key",
        "/home/me/%d/key",
        // OpenSSH 8.4 and later expand an environment variable in a key file's path.
        "/home/${USER}/key",
        "${HOME}/.ssh/id_ed25519",
        "/home/me/key\nHost *",
        "",
    ] {
        assert!(
            route.clone().with_identity(Path::new(bad)).is_err(),
            "{bad:?}"
        );
    }
}

/// What rootless Podman's `podman info --format '{{json .}}'` says of itself, in part.
fn podman_info(socket: &str, graph_root: &str) -> serde_json::Value {
    serde_json::json!({
        "host": {"remoteSocket": {"exists": true, "path": socket}, "security": {"rootless": true}},
        "store": {"graphRoot": graph_root, "runRoot": "/run/user/1000/containers"},
        "version": {"Version": "4.9.3"}
    })
}

#[test]
fn a_podmans_pin_is_its_socket_and_graph_root_as_podman_info_says_them() {
    let pin = EnginePin::podman_in(&podman_info(
        "/run/user/1000/podman/podman.sock",
        "/home/me/.local/share/containers/storage",
    ))
    .expect("a Podman's")
    .expect("read");
    assert_eq!(
        pin,
        EnginePin::Podman {
            socket: "/run/user/1000/podman/podman.sock".into(),
            graph_root: "/home/me/.local/share/containers/storage".into(),
        }
    );
    // A remote client may name the socket by its URL.
    assert_eq!(
        EnginePin::podman_in(&podman_info("unix:///run/podman/podman.sock", "/var/lib/c"))
            .unwrap()
            .unwrap(),
        EnginePin::Podman {
            socket: "/run/podman/podman.sock".into(),
            graph_root: "/var/lib/c".into(),
        }
    );
    // Docker's info names no store: not a Podman's.
    assert!(EnginePin::podman_in(&serde_json::json!({"ID": "ABCD"})).is_none());
    // A Podman that doesn't say where, or says what no path is, is refused.
    assert!(
        EnginePin::podman_in(&podman_info("", "/var/lib/c"))
            .unwrap()
            .is_err()
    );
    assert!(
        EnginePin::podman_in(&podman_info("/run/podman/podman.sock", "relative"))
            .unwrap()
            .is_err()
    );
}

#[test]
fn a_different_graph_root_under_the_same_socket_is_another_engine() {
    let at = |graph_root: &str| EnginePin::Podman {
        socket: "/run/user/1000/podman/podman.sock".into(),
        graph_root: graph_root.into(),
    };
    assert_ne!(
        at("/home/me/.local/share/containers/storage"),
        at("/srv/other")
    );
    assert!(at("/srv/other").shown().contains("/srv/other"));
}

#[test]
fn a_pin_is_kept_as_its_engine_says_and_read_back_whole_or_not_at_all() {
    for engine in [
        EnginePin::Docker("ABCD:EFGH".into()),
        EnginePin::Podman {
            socket: "/run/user/1000/podman/podman.sock".into(),
            graph_root: "/home/me/.local/share/containers/storage".into(),
        },
    ] {
        let pin = Pin {
            host_key: key(),
            engine,
        };
        let kept = pin.to_json();
        assert_eq!(
            Pin::from_json(kept.as_object().unwrap()).as_ref(),
            Some(&pin)
        );
    }
    let read = |value: serde_json::Value| Pin::from_json(value.as_object().unwrap());
    // Both kinds at once, neither, a third key, or a Podman missing a half: not as purlis writes.
    assert!(read(serde_json::json!({"hostKey": KEY, "engine": "A", "podman": {}})).is_none());
    assert!(read(serde_json::json!({"hostKey": KEY})).is_none());
    assert!(read(serde_json::json!({"hostKey": KEY, "podman": {"socket": "/s"}})).is_none());
    assert!(
        read(serde_json::json!({"hostKey": KEY, "podman": {"socket": "/s", "graphRoot": "g"}}))
            .is_none()
    );
}

/// A file is kept there in a folder of its own beside the engine's socket, from standard input,
/// and only that folder is ever removed.
#[test]
fn a_file_is_kept_there_in_a_folder_of_its_own_and_only_that_folder_let_go() {
    let route = Route::parse("ssh://me@build-box/run/user/1000/podman/podman.sock").unwrap();
    let args = keep_args(
        &route,
        "p",
        Path::new("/k/known_hosts"),
        "/run/user/1000/podman",
        "runner-seccomp-engine.json",
    )
    .unwrap();
    assert_eq!(
        args.last().unwrap(),
        "exec sh -c 'umask 077 && d=$(mktemp -d -p /run/user/1000/podman purlis-kept.XXXXXXXX) \
         && cat > \"$d/runner-seccomp-engine.json\" && echo \
         \"purlis-answers:$d/runner-seccomp-engine.json\"'"
    );
    assert_eq!(option(&args, "StrictHostKeyChecking"), Some("yes"));
    for (beside, name) in [
        ("/a b", "f.json"),
        ("relative", "f.json"),
        ("/a/../b", "f.json"),
        ("/run", "a/b"),
        ("/run", "$(x)"),
        ("/run", ".hidden"),
        ("/run", ""),
    ] {
        assert!(
            keep_args(&route, "p", Path::new("/k"), beside, name).is_err(),
            "{beside:?} {name:?}"
        );
    }
    let args = let_go_args(
        &route,
        "p",
        Path::new("/k"),
        "/run/user/1000/podman/purlis-kept.Ab12Cd34",
    )
    .unwrap();
    assert_eq!(
        args.last().unwrap(),
        "rm -rf -- /run/user/1000/podman/purlis-kept.Ab12Cd34"
    );
    for bad in [
        "/run/user/1000/podman",
        "/home/me",
        "/run/purlis-kept.",
        "/run/purlis-kept.a b",
        "purlis-kept.x",
    ] {
        assert!(
            let_go_args(&route, "p", Path::new("/k"), bad).is_err(),
            "{bad:?}"
        );
    }
}

/// Podman's init is looked for there with `test -f` alone, pinned, and only at a plain path.
#[test]
fn a_file_is_looked_for_there_only_at_a_plain_path() {
    let route = Route::parse("ssh://me@build-box/run/podman/podman.sock").unwrap();
    let args = is_file_args(
        &route,
        "p",
        Path::new("/k/known_hosts"),
        "/usr/libexec/podman/catatonit",
    )
    .unwrap();
    assert_eq!(
        args.last().unwrap(),
        "test -f /usr/libexec/podman/catatonit"
    );
    assert_eq!(option(&args, "StrictHostKeyChecking"), Some("yes"));
    for bad in ["/a b", "/a;rm", "relative", "/a/../b", "/a$(x)"] {
        assert!(
            is_file_args(&route, "p", Path::new("/k"), bad).is_err(),
            "{bad:?}"
        );
    }
}

#[test]
fn a_file_is_read_there_only_where_it_is_a_plain_file_at_a_plain_path() {
    let route = Route::parse("ssh://me@build-box/run/podman/podman.sock").unwrap();
    let args = read_args(
        &route,
        "p",
        Path::new("/k/known_hosts"),
        "/var/lib/c/overlay-containers/abc/userdata/config.json",
    )
    .unwrap();
    assert_eq!(
        args.last().unwrap(),
        "test -f /var/lib/c/overlay-containers/abc/userdata/config.json && exec cat -- \
         /var/lib/c/overlay-containers/abc/userdata/config.json"
    );
    // Pinned, as a sign-in is.
    assert_eq!(option(&args, "StrictHostKeyChecking"), Some("yes"));
    for bad in ["/a b", "/a;rm", "relative", "/a/../b"] {
        assert!(
            read_args(&route, "p", Path::new("/k"), bad).is_err(),
            "{bad:?}"
        );
    }
}

/// An `ssh` that ends with `w` when asked for a channel with `-W`, lets a sign-in (`true` there)
/// in, and ends a probe with `probed`.
#[cfg(unix)]
fn an_ssh_ending(folder: &Path, w: i32, probed: i32) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt as _;
    let ssh = folder.join("ssh");
    std::fs::write(
        &ssh,
        format!(
            "#!/bin/sh\nfor a in \"$@\"; do [ \"$a\" = -W ] && exit {w}; last=$a; done\n\
             [ \"$last\" = true ] && exit 0\nexit {probed}\n"
        ),
    )
    .unwrap();
    std::fs::set_permissions(&ssh, std::fs::Permissions::from_mode(0o755)).unwrap();
    ssh
}

#[cfg(unix)]
#[test]
fn a_forward_is_taken_as_refused_only_where_the_channel_fails_and_the_probe_holds() {
    let route = Route::parse("ssh://me@box/var/run/docker.sock").unwrap();
    for (w, probed, refused) in [
        // The server signs the person in, the socket is there, and the channel isn't opened.
        (255, 0, true),
        // ssh's 255 for a sign-in refused or a connection lost: not a refusal to forward.
        (255, 255, false),
        // A channel opened to a socket that isn't there any more: the engine's.
        (255, PROBE_NONE, false),
        (255, PROBE_NOT_ALLOWED, false),
        // The channel opened: whatever is wrong is the engine's.
        (0, 0, false),
        (1, 0, false),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let ssh = an_ssh_ending(dir.path(), w, probed);
        let (links, settings) = (dir.path().join("l"), dir.path().join("s"));
        let key = key();
        let opening = forward::Opening {
            ssh: &ssh,
            route: &route,
            pool: "build",
            key: &key,
            engine_links: &links,
            settings_in: &settings,
        };
        assert_eq!(
            connect::forwarding_refused(&opening),
            refused,
            "-W ended {w}, the probe {probed}"
        );
        assert_eq!(
            matches!(
                connect::silent_or_refused(&opening, "EOF".to_owned()),
                connect::Finding::ForwardingRefused { .. }
            ),
            refused
        );
    }
}

/// What this machine's own ssh makes of `args` (`ssh -G`, with no settings file of the person's
/// read): `<key> <value>` lines, the key in lower case. Nothing is contacted.
fn read_by_ssh(args: &[String]) -> String {
    let ssh = ssh_here().expect("the system's ssh");
    let out = crate::forklock::output(
        std::process::Command::new(ssh)
            .args(["-G", "-F", "/dev/null"])
            .args(args),
    )
    .expect("ssh runs");
    assert!(out.status.success(), "ssh -G refused {args:?}: {out:?}");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// The value of `key` in what ssh read, where it read one.
fn read_as<'a>(read: &'a str, key: &str) -> Option<&'a str> {
    read.lines()
        .find_map(|line| line.strip_prefix(key)?.strip_prefix(' '))
}

/// A run folder under `~/Library/Application Support` (macOS), with a `%` token ssh expands in
/// its name too. `ssh -G` prints a list of files joined by one space, so the two spaces in
/// `run  100` show whether ssh read one file or split the path into several.
const SPACED: &str = "/Users/me/Library/Application Support/purlis/run  100%h/known_hosts";

#[test]
fn a_first_contacts_known_hosts_whose_path_has_a_space_is_one_file_to_ssh() {
    let route = Route::parse("ssh://me@box").unwrap();
    let args = contact_args(&route, Path::new(SPACED)).unwrap();
    assert_eq!(
        read_as(&read_by_ssh(&args), "userknownhostsfile"),
        Some(SPACED)
    );
}

#[test]
fn a_pinned_known_hosts_whose_path_has_a_space_is_one_file_to_ssh() {
    let route = Route::parse("ssh://me@box/var/run/docker.sock").unwrap();
    let known = Path::new(SPACED);
    for args in [
        sign_in_args(&route, "build", known).unwrap(),
        probe_args(&route, "build", known).unwrap(),
        forward_check_args(&route, "build", known).unwrap(),
        forward_args(&route, "build", known, Path::new("/s")).unwrap(),
    ] {
        let read = read_by_ssh(&args);
        assert_eq!(
            read_as(&read, "userknownhostsfile"),
            Some(SPACED),
            "{args:?}"
        );
        assert_eq!(read_as(&read, "hostkeyalias"), Some("purlis-pool-build"));
    }
}

#[test]
fn a_forwards_socket_whose_path_has_a_space_or_a_percent_is_bound_where_it_is_named() {
    let route = Route::parse("ssh://me@box/var/run/docker.sock").unwrap();
    let local = "/Users/me/Library/Application Support/purlis/links  100%h/docker.sock";
    let args = forward_args(&route, "build", Path::new("/k"), Path::new(local)).unwrap();
    assert_eq!(
        read_as(&read_by_ssh(&args), "localforward"),
        Some(format!("{local} /var/run/docker.sock").as_str())
    );
}

#[test]
fn a_known_hosts_path_ssh_cannot_be_handed_as_one_file_is_refused() {
    let route = Route::parse("ssh://me@box/var/run/docker.sock").unwrap();
    for path in [
        "/data/a\"b/known_hosts",
        "/data/a\\b/known_hosts",
        "/data/a\nb/known_hosts",
        "/data/${HOME}/known_hosts",
    ] {
        let why = contact_args(&route, Path::new(path)).unwrap_err();
        assert!(why.contains("ssh"), "{why}");
        assert!(
            sign_in_args(&route, "build", Path::new(path)).is_err(),
            "{path:?}"
        );
        assert!(
            forward_args(&route, "build", Path::new("/k"), Path::new(path)).is_err(),
            "{path:?}"
        );
    }
}

/// **A machine on this one's loopback that answers each connection with `greeting`** and closes:
/// its port.
fn answering_with(greeting: &'static [u8]) -> u16 {
    use std::io::Write as _;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let _ = stream.write_all(greeting);
        }
    });
    port
}

fn resolved_at(port: u16, proxied: bool) -> connect::Resolved {
    connect::Resolved {
        hostname: "127.0.0.1".into(),
        port,
        user: "me".into(),
        proxied,
        through: Vec::new(),
        known_hosts: Vec::new(),
    }
}

#[test]
fn a_server_whose_first_line_starts_ssh_greets_as_ssh_even_after_other_lines() {
    let port = answering_with(b"Welcome to box\r\nSSH-2.0-OpenSSH_9.6\r\n");
    assert!(connect::greets_as_ssh(&resolved_at(port, false)));
}

#[test]
fn a_port_that_closes_or_answers_otherwise_doesnt_greet_as_ssh() {
    for greeting in [&b""[..], b"HTTP/1.1 400 Bad Request\r\n\r\n"] {
        let port = answering_with(greeting);
        assert!(
            !connect::greets_as_ssh(&resolved_at(port, false)),
            "{}",
            String::from_utf8_lossy(greeting)
        );
    }
}

#[test]
fn a_first_contact_that_saved_no_key_is_not_met_only_where_ssh_answered() {
    let route = Route::parse("ssh://me@127.0.0.1").unwrap();
    let ssh_port = answering_with(b"SSH-2.0-OpenSSH_9.6\r\n");
    assert!(matches!(
        connect::unmet(&route, &resolved_at(ssh_port, false), String::new()),
        connect::Finding::NotMet { .. }
    ));
    let closing = answering_with(b"");
    assert!(matches!(
        connect::unmet(&route, &resolved_at(closing, false), String::new()),
        connect::Finding::NotSsh { port, .. } if port == closing
    ));
    // Past a jump host this machine can't ask, whatever answers at the address it names, so no
    // cause is claimed.
    assert!(matches!(
        connect::unmet(&route, &resolved_at(ssh_port, true), String::new()),
        connect::Finding::NotMetThrough { .. }
    ));
}

/// **A real first contact, by this machine's ssh**, against a port that closes as it is reached
/// and one that greets as SSH and then closes: neither leaves a key, and only the second was SSH.
#[test]
fn a_first_contact_where_nothing_answers_as_ssh_is_not_ssh_and_one_ssh_answered_is_not_met() {
    let Ok(ssh) = ssh_here() else { return };
    let settings = tempfile::tempdir().unwrap();
    let closing = answering_with(b"");
    let route = Route::parse(&format!("ssh://me@127.0.0.1:{closing}")).unwrap();
    let found =
        connect::meet(&ssh, &route, &resolved_at(closing, false), settings.path()).unwrap_err();
    assert!(
        matches!(found, connect::Finding::NotSsh { .. }),
        "{found:?}"
    );
    let greeting = answering_with(b"SSH-2.0-OpenSSH_9.6\r\n");
    let route = Route::parse(&format!("ssh://me@127.0.0.1:{greeting}")).unwrap();
    let found =
        connect::meet(&ssh, &route, &resolved_at(greeting, false), settings.path()).unwrap_err();
    assert!(
        matches!(found, connect::Finding::NotMet { .. }),
        "{found:?}"
    );
}

/// **A jump host that is down** (#6823 review): ssh meets nothing through it, and the address it
/// names past the jump is never asked, so the finding claims no cause (#6942 review).
#[test]
fn a_first_contact_through_a_jump_host_that_is_down_is_not_met_through_it() {
    let Ok(ssh) = ssh_here() else { return };
    let scratch = tempfile::tempdir().unwrap();
    let known = scratch.path().join("known_hosts");
    std::fs::write(&known, "").unwrap();
    // The machine past the jump greets as SSH: only the jump is down.
    let past = answering_with(b"SSH-2.0-OpenSSH_9.6\r\n");
    let route = Route::parse(&format!("ssh://me@127.0.0.1:{past}")).unwrap();
    let mut args = contact_args(&route, &known).unwrap();
    let at = args.iter().position(|arg| arg == "--").unwrap();
    args.splice(
        at..at,
        [
            "-F".to_owned(),
            "/dev/null".to_owned(),
            "-J".to_owned(),
            "me@127.0.0.1:1".to_owned(),
        ],
    );
    let ran = run(&ssh, &args).unwrap();
    assert_eq!(key_met(&std::fs::read_to_string(&known).unwrap()), None);
    let printed = crate::forklock::output(
        std::process::Command::new(&ssh)
            .args(["-G", "-F", "/dev/null", "-J", "me@127.0.0.1:1", "-p"])
            .arg(past.to_string())
            .arg("me@127.0.0.1"),
    )
    .unwrap();
    let resolved = connect::resolved_from(&String::from_utf8_lossy(&printed.stdout)).unwrap();
    assert!(resolved.proxied);
    assert!(matches!(
        connect::unmet(&route, &resolved, ran.said),
        connect::Finding::NotMetThrough { .. }
    ));
}

/// **A machine on this one's loopback that answers each connection one byte at a time**, `every`
/// apart, and never ends a line: its port.
fn trickling(every: std::time::Duration) -> u16 {
    use std::io::Write as _;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            std::thread::spawn(move || {
                while stream.write_all(b"x").is_ok() {
                    std::thread::sleep(every);
                }
            });
        }
    });
    port
}

/// **A server that trickles its answer is given one deadline in all** (#6942 review): each byte
/// comes well within a read's wait, and the greeting is still given up once the whole wait is
/// spent, not after every byte the most it may send.
#[test]
fn a_server_that_trickles_its_answer_is_given_up_on_within_one_deadline() {
    use std::time::{Duration, Instant};
    let port = trickling(Duration::from_millis(100));
    let started = Instant::now();
    assert!(!connect::greets_as_ssh_within(
        &resolved_at(port, false),
        Duration::from_secs(1)
    ));
    let took = started.elapsed();
    assert!(took < Duration::from_secs(3), "took {took:?}");
}

/// An `ssh` for the check of a pinned key: a sign-in under `StrictHostKeyChecking=yes` ends with
/// `signed_in`, and a first contact (which accepts what it meets) saves `met` under its alias, or
/// nothing where `met` is `None`.
#[cfg(unix)]
fn an_ssh_that_meets(folder: &Path, signed_in: i32, met: Option<&HostKey>) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt as _;
    let ssh = folder.join("ssh");
    let saves = match met {
        Some(key) => format!(
            "printf '%s %s\\n' purlis-first-contact '{}' >> \"$f\"",
            key.spelled()
        ),
        None => String::new(),
    };
    std::fs::write(
        &ssh,
        format!(
            "#!/bin/sh\nf=\nfor a in \"$@\"; do case $a in\n\
             StrictHostKeyChecking=yes) echo 'not let in' >&2; exit {signed_in} ;;\n\
             UserKnownHostsFile=*) f=$(printf %s \"$a\" | sed 's/^UserKnownHostsFile=\"//; s/\"$//') ;;\n\
             esac; done\n{saves}\necho 'not met' >&2\nexit 0\n"
        ),
    )
    .unwrap();
    std::fs::set_permissions(&ssh, std::fs::Permissions::from_mode(0o755)).unwrap();
    ssh
}

/// **A changed host key is told as one, not left for the link to misread** (#7240): a machine
/// whose ssh refuses the pinned key ends the stream before the link's first word, which the link
/// can only read as a peer that is not a purlis host, and retries. What tells it apart is the
/// check before each dial, from ssh's exit and the key a first contact meets, never ssh's words.
#[cfg(unix)]
#[test]
fn a_machine_whose_key_is_not_the_pinned_one_is_a_changed_key_and_nothing_else_is() {
    let other = HostKey::parse(
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIExxHsYI9UnIswq1HBUE9zECyyjh0ixyp2O+1SfSzZmy",
    )
    .unwrap();
    let route = Route::parse("ssh://me@box").unwrap();
    for (signed_in, met, changed, said) in [
        // ssh refuses the pinned key, and the machine shows another: the key changed.
        (255, Some(other.clone()), true, "another key"),
        // ssh ends the same way, and the machine shows the pinned key: not a key's matter.
        (255, Some(key()), false, "the same key"),
        // ssh ends and nothing was met: the machine does not answer, and waiting mends it.
        (255, None, false, "no key met"),
        // The sign-in holds.
        (0, None, false, "signed in"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let ssh = an_ssh_that_meets(dir.path(), signed_in, met.as_ref());
        let settings = dir.path().join("s");
        let found = connect::key_held(&ssh, &route, "build", &key(), &settings);
        match (changed, found) {
            (true, Err(connect::Finding::KeyChanged { pinned, now, .. })) => {
                assert_eq!((pinned, Some(now)), (key(), met), "{said}");
            }
            (false, Ok(())) => {}
            (_, found) => panic!("{said}: {found:?}"),
        }
    }
}

/// **A sign-in is said to be refused only where the machine showed its trusted key right after**
/// (the machine is there and says no). Where the second contact met nothing, a jump host or a VPN
/// is down or the machine went away between two steps: it is Unreachable, so purlis tries again.
#[cfg(unix)]
#[test]
fn a_sign_in_is_refused_only_where_the_machine_then_shows_the_trusted_key() {
    let route = Route::parse("ssh://me@127.0.0.1").unwrap();
    let silent = {
        // A port nothing listens on any more.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.local_addr().unwrap().port()
    };
    let found = |met: Option<&HostKey>, resolved: &connect::Resolved| {
        let dir = tempfile::tempdir().unwrap();
        let ssh = an_ssh_that_meets(dir.path(), 255, met);
        connect::probe(
            &ssh,
            &route,
            "build",
            &key(),
            &dir.path().join("s"),
            resolved,
        )
        .unwrap_err()
    };
    let refused = found(Some(&key()), &resolved_at(silent, true));
    assert!(
        matches!(refused, connect::Finding::SignInRefused { .. }),
        "{refused:?}"
    );
    assert!(!refused.remote_state().retries());

    let past_a_jump = found(None, &resolved_at(silent, true));
    // What ssh said of the sign-in is told, never what it said of the second contact.
    assert!(
        matches!(&past_a_jump, connect::Finding::KeyNotChecked { said, .. }
            if said.contains("not let in") && !said.contains("not met")),
        "{past_a_jump:?}"
    );
    assert!(past_a_jump.remote_state().retries());

    let gone = found(None, &resolved_at(silent, false));
    assert!(
        matches!(gone, connect::Finding::NoAnswer { port, .. } if port == silent),
        "{gone:?}"
    );
    assert!(gone.remote_state().retries());
}

const ECDSA: &str = "ecdsa-sha2-nistp256 \
    AAAAE2VjZHNhLXNoYTItbmlzdHAyNTYAAAAIbmlzdHAyNTYAAABBBEmKSENjQEezOmxkZMy7opKgwFB9nkt5YRrYMjNuG5N87uRgg6CLrbo5wAdT/y6v0mKV0U2w0WZ2YB/++Tpockg=";

/// **The key met is compared with the known one of its own type first**: `known_hosts` may list a
/// machine's other keys before it. Where it holds only those, one of them is told.
#[test]
fn a_key_met_is_held_against_a_known_key_of_its_own_type_before_any_other() {
    let other = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIExxHsYI9UnIswq1HBUE9zECyyjh0ixyp2O+1SfSzZmy";
    let found = "# Host box found: line 3";
    let known = |lines: &str| connect::known_in(lines, &key());
    assert_eq!(
        known(&format!("{found}\nbox {ECDSA}\n{found}\nbox {KEY}\n")),
        Some(key())
    );
    // One of the same type that differs is still the one shown beside it.
    assert_eq!(
        known(&format!("box {ECDSA}\nbox {other}\n")),
        Some(HostKey::parse(other).unwrap())
    );
    // Of two of the same type, the one met is known.
    assert_eq!(known(&format!("box {other}\nbox {KEY}\n")), Some(key()));
    // Only one of another type is known: told as that, never as no key known.
    assert_eq!(
        known(&format!("box {ECDSA}\n")),
        Some(HostKey::parse(ECDSA).unwrap())
    );
    assert_eq!(known(found), None);
}

/// The check a person runs on the machine names the file of the key it showed, not always ed25519's.
#[test]
fn a_key_is_checked_in_the_file_of_its_own_type() {
    assert_eq!(key().file_there(), "/etc/ssh/ssh_host_ed25519_key.pub");
    assert_eq!(
        HostKey::parse(ECDSA).unwrap().file_there(),
        "/etc/ssh/ssh_host_ecdsa_key.pub"
    );
}

/// **A key marked `@revoked` is told from one that is known**: it is no known key, and the key met
/// is revoked only where it is that one, whatever else is listed.
#[test]
fn a_key_met_is_revoked_where_its_own_line_is_marked_so() {
    let found = "# Host box found: line 3 REVOKED";
    let revoked = |lines: &str| connect::revoked_in(lines, &key());
    let marked = format!("{found}\n@revoked box {KEY}\n");
    assert!(revoked(&marked));
    assert_eq!(connect::known_in(&marked, &key()), None);
    assert!(revoked(&format!("box {ECDSA}\n@revoked * {KEY}\n")));
    assert!(revoked(&format!(
        "box {KEY}\n@revoked box {KEY} a comment\n"
    )));
    // However the line is spaced.
    for spaced in [
        format!("@revoked\tbox {KEY}\n"),
        format!("@revoked\tbox\t{}\n", KEY.replace(' ', "\t")),
        format!("  @revoked   box   {KEY}\n"),
    ] {
        assert!(revoked(&spaced), "{spaced:?}");
        assert_eq!(connect::known_in(&spaced, &key()), None, "{spaced:?}");
    }
    assert_eq!(
        connect::known_in(&format!("box\t{KEY}\n"), &key()),
        Some(key())
    );
    // Another key revoked, or this one only known or named as an authority's, is no warning.
    assert!(!revoked(&format!("@revoked box {ECDSA}\nbox {KEY}\n")));
    assert!(!revoked(&format!("@cert-authority box {KEY}\n")));
    assert!(!revoked(found));
}

/// **An authority the person's ssh trusts for a machine is told, and is never its key**, even
/// where the authority's own key is the one met.
#[test]
fn an_authority_trusted_for_a_machine_is_told_and_never_a_match() {
    let marked =
        format!("# Host box found: line 2 CA\n@cert-authority *.lan,box {KEY} a comment\n");
    assert!(connect::authority_in(&marked));
    assert_eq!(connect::known_in(&marked, &key()), None);
    // However the line is spaced.
    let spaced = format!("@cert-authority\tbox {KEY}\n");
    assert!(connect::authority_in(&spaced));
    assert_eq!(connect::known_in(&spaced, &key()), None);
    assert!(connect::authority_in(&format!(
        "box {ECDSA}\n@cert-authority box {KEY}\n"
    )));
    assert!(!connect::authority_in(&format!(
        "box {KEY}\n@revoked box {KEY}\n"
    )));
    assert!(!connect::authority_in("# @cert-authority box\n"));
}

/// **A sign-in nobody approved in time says so**: ssh waits on an agent or a key without a word.
#[cfg(unix)]
#[test]
fn a_sign_in_that_took_too_long_says_it_may_have_waited_for_an_approval() {
    let args = ["-c".to_owned(), "sleep 20".to_owned()];
    let within = std::time::Duration::from_millis(200);
    let why = run_giving_bytes(Path::new("/bin/sh"), &args, None, 1024, within).unwrap_err();
    assert!(why.contains("did not finish"), "{why}");
    assert!(why.contains("approve the sign-in"), "{why}");
}

/// **A sign-in nobody approved in time is a finding of its own**, never one of this machine's, so
/// what the person confirmed is still held to when they check again.
#[cfg(unix)]
#[test]
fn a_sign_in_that_took_too_long_is_told_from_a_failure_here() {
    let route = Route::parse("ssh://me@box").unwrap();
    let args = ["-c".to_owned(), "sleep 20".to_owned()];
    let within = std::time::Duration::from_millis(200);
    let late = connect::signing_in_within(Path::new("/bin/sh"), &route, &args, within);
    assert_eq!(
        late,
        Err(connect::Finding::SignInLate { host: "box".into() })
    );
    let none = Path::new("/no/ssh/here");
    let not_run = connect::signing_in_within(none, &route, &args, within);
    assert!(
        matches!(not_run, Err(connect::Finding::Here(_))),
        "{not_run:?}"
    );
}

/// **Each run that signs in has the time a person needs to approve it, and no other has**: a run is
/// a sign-in where it is held to the pinned key.
#[cfg(unix)]
#[test]
fn each_run_that_signs_in_has_the_time_to_approve_it() {
    let (dir, set_to) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let route = Route::parse("ssh://me@box").unwrap();
    let ssh = an_ssh_that_meets(dir.path(), 255, Some(&key()));
    let settings = dir.path().join("s");
    RAN.take();
    connect::resolve(&an_ssh_set_to(set_to.path(), "hostname box"), &route).unwrap();
    connect::key_held(&ssh, &route, "build", &key(), &settings).unwrap();
    connect::probe(
        &ssh,
        &route,
        "build",
        &key(),
        &settings,
        &resolved_at(22, true),
    )
    .unwrap_err();
    let ran = RAN.take();
    let signs_in = |args: &[String]| args.iter().any(|arg| arg == "StrictHostKeyChecking=yes");
    assert!(ran.iter().any(|(args, _)| signs_in(args)), "{ran:?}");
    assert!(ran.iter().any(|(args, _)| !signs_in(args)), "{ran:?}");
    for (args, within) in ran {
        let expected = if signs_in(&args) {
            SIGN_IN_WITHIN
        } else {
            RUN_WITHIN
        };
        assert_eq!(within, expected, "{args:?}");
    }
}

/// **An address's password is taken out before ssh's words are cut**, wherever the cut falls.
#[cfg(unix)]
#[test]
fn no_part_of_a_password_is_left_where_sshs_words_are_cut() {
    for before in [0, 120, 135, 140, 145, 150, 155, 159] {
        let said = format!(
            "printf '%s' '{} https://me:secret-word@proxy/ refused' >&2",
            "x".repeat(before)
        );
        let ran = run(Path::new("/bin/sh"), &["-c".to_owned(), said]).unwrap();
        assert!(ran.said.starts_with(&"x".repeat(before)), "{}", ran.said);
        assert!(!ran.said.contains("me:"), "{}", ran.said);
    }
}

/// **What purlis runs there is read by POSIX `sh`, whatever the account's login shell is**
/// (`fish` and `csh` read neither the probe nor the keep), so each is one quoted word.
#[test]
fn the_probe_and_the_keep_run_under_posix_sh_whatever_the_login_shell_is() {
    let found = Route::parse("ssh://me@box").unwrap();
    let named = Route::parse("ssh://me@box/run/podman/podman.sock").unwrap();
    let known = Path::new("/k");
    for args in [
        probe_args(&found, "build", known).unwrap(),
        probe_args(&named, "build", known).unwrap(),
        keep_args(&named, "build", known, "/run/podman", "f.json").unwrap(),
    ] {
        let command = args.last().unwrap();
        let script = command
            .strip_prefix("exec sh -c '")
            .and_then(|rest| rest.strip_suffix('\''))
            .unwrap_or_else(|| panic!("read by the login shell: {command}"));
        assert!(!script.contains(['\'', '\\', '!']), "{script}");
    }
}

/// An `ssh` that lets a sign-in in, and runs anything else here as the login shell there would,
/// after a start file that prints a line.
#[cfg(unix)]
fn an_ssh_with_a_banner(folder: &Path) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt as _;
    let ssh = folder.join("ssh");
    std::fs::write(
        &ssh,
        "#!/bin/sh\nfor a in \"$@\"; do last=$a; done\necho 'Welcome to box'\n\
         exec sh -c \"$last\"\n",
    )
    .unwrap();
    std::fs::set_permissions(&ssh, std::fs::Permissions::from_mode(0o755)).unwrap();
    ssh
}

/// **A login shell whose start file prints a line hides no socket**: the probe's own answer is
/// found behind its marker.
#[cfg(unix)]
#[test]
fn a_banner_printed_first_is_not_taken_for_the_socket() {
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().canonicalize().unwrap().join("d.sock");
    let _listening = std::os::unix::net::UnixListener::bind(&socket).unwrap();
    let ssh = an_ssh_with_a_banner(dir.path());
    let route = Route::parse(&format!("ssh://me@box{}", socket.display())).unwrap();
    let found = connect::probe(
        &ssh,
        &route,
        "build",
        &key(),
        &dir.path().join("s"),
        &resolved_at(22, true),
    );
    assert_eq!(found, Ok(route));
}

#[test]
fn the_detailed_remote_log_never_makes_ssh_verbose() {
    // #7864: Settings › Diagnostics' detailed remote log raises purlis's own steps alone; ssh's
    // verbose output never joins the log.
    let route = Route::parse("ssh://me@box/var/run/docker.sock").unwrap();
    let before = forward_args(&route, "build", Path::new("/k"), Path::new("/s")).unwrap();
    let now = jiff::Timestamp::now();
    crate::detailedlog::this_process().turn_on(now);
    let args = forward_args(&route, "build", Path::new("/k"), Path::new("/s")).unwrap();
    crate::detailedlog::this_process().turn_off();
    assert_eq!(args, before);
    assert_eq!(option(&args, "LogLevel"), Some("ERROR"));
    assert!(
        !args
            .iter()
            .any(|arg| arg.starts_with("-v") || arg == "-d" || arg.contains("DEBUG")),
        "{args:?}"
    );
}

/// **An engine that is not the pinned one hands nothing on to the container's check** (#7922):
/// the pin check keeps what its `docker info` said only once that engine is found to be the
/// pinned one, so the daemon's check that follows on the same `docker` reads the daemon itself.
/// Seen red: the other engine's info kept before the match, and the check taking its options
/// without a `docker info` of its own.
#[test]
fn an_engine_that_is_not_the_pinned_one_hands_nothing_on_to_the_container_check() {
    use crate::dockerpool::tests::{FakeDocker, info_of, inspected, made, runs_of};
    let fake = FakeDocker::new(&inspected());
    fake.set(
        "info",
        &info_of(
            "ANOTHER",
            &serde_json::json!(["name=seccomp,profile=builtin"]),
        ),
    );
    let docker = fake
        .docker()
        .with_pin_clock_stopped_at(std::time::Instant::now())
        .keeping_what_its_pin_said();
    let route = Route::parse("ssh://me@box").unwrap();
    let pin = Pin {
        host_key: key(),
        engine: EnginePin::Docker("PINNED".into()),
    };
    assert!(matches!(
        connect::engine_holds(&docker, &route, &pin),
        Err(connect::Finding::EngineChanged { .. })
    ));
    assert_eq!(runs_of(&fake, "info "), 1, "{}", fake.file("log"));
    // The check reads the daemon itself, here as the whole info it can't pass.
    assert!(docker.check(&made()).is_err(), "{}", fake.file("log"));
    assert!(runs_of(&fake, "info ") > 1, "{}", fake.file("log"));
}

/// **The pinned engine's `docker info` is handed on to the container's check** (#7862, #7922):
/// kept once the pin is found to hold, so a cold link reads the daemon's options once. A guard
/// that the keep after the match is still made.
/// Seen red: with `keep_for_the_daemon_check` left out of `engine_holds`, the check read the daemon
/// again (2 `docker info` runs, not 1).
#[test]
fn the_pinned_engines_docker_info_is_handed_on_to_the_container_check() {
    use crate::dockerpool::tests::{FakeDocker, info_of, inspected, made, runs_of};
    let fake = FakeDocker::new(&inspected());
    fake.set(
        "info",
        &info_of(
            "PINNED",
            &serde_json::json!(["name=seccomp,profile=builtin", "name=cgroupns"]),
        ),
    );
    let docker = fake
        .docker()
        .with_pin_clock_stopped_at(std::time::Instant::now())
        .keeping_what_its_pin_said();
    let route = Route::parse("ssh://me@box").unwrap();
    let pin = Pin {
        host_key: key(),
        engine: EnginePin::Docker("PINNED".into()),
    };
    assert_eq!(connect::engine_holds(&docker, &route, &pin), Ok(()));
    assert!(docker.check(&made()).is_ok(), "{}", fake.file("log"));
    assert_eq!(runs_of(&fake, "info "), 1, "{}", fake.file("log"));
}

#[test]
fn a_password_in_an_address_is_told_and_never_said_back() {
    for typed in [
        "ssh://sam:hunter2@box",
        "ssh://sam:hun/ter2@box",
        "ssh://sam:hun@ter2@box:22",
        "ssh://:hunter2@box",
    ] {
        assert!(carries_a_password(typed), "{typed}");
        let why = Route::parse(typed).expect_err(typed);
        assert!(!why.contains("hun") && !why.contains("sam"), "{why}");
    }
    let why = crate::tlsroute::Route::parse("tcp://sam:hunter2@box:2376").unwrap_err();
    assert!(!why.contains("hunter2"), "{why}");
    for fine in [
        "ssh://sam@box",
        "ssh://sam@box:22",
        "ssh://sam@[::1]:22/run/docker.sock",
        "ssh://box:22/run/a@b",
        "tcp://box:2376",
        "box",
    ] {
        assert!(!carries_a_password(fine), "{fine}");
    }
}
