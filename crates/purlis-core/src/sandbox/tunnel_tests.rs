// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Tunnels (#1667): where a vault's value points, what it is pointed at instead, and the
//! forwarder that carries one host and port.

use super::tunnel::{Client, pointed, pointed_for};

fn target(value: &str) -> Option<(String, u16)> {
    pointed(value).map(|p| (p.host().to_owned(), p.port()))
}

#[test]
fn a_database_url_points_at_its_host_and_port() {
    assert_eq!(
        target("postgres://app:pw@db.example.com:16752/orders?sslmode=require"),
        Some(("db.example.com".to_owned(), 16752))
    );
    assert_eq!(
        target("postgresql://db.example.com/orders"),
        Some(("db.example.com".to_owned(), 5432))
    );
    assert_eq!(
        target("mysql://u:p@maria.example.com/app"),
        Some(("maria.example.com".to_owned(), 3306))
    );
    assert_eq!(
        target("redis://cache.example.com"),
        Some(("cache.example.com".to_owned(), 6379))
    );
    assert_eq!(
        target("jdbc:postgresql://db.example.com:6000/x"),
        Some(("db.example.com".to_owned(), 6000))
    );
    assert_eq!(
        target("postgres://u@[2001:db8::5]:6000/x"),
        Some(("2001:db8::5".to_owned(), 6000))
    );
}

#[test]
fn a_url_pointed_at_the_tunnel_keeps_everything_but_where_it_goes() {
    let value = "postgres://app:p%40ss@db.example.com:16752/orders?sslmode=require";
    assert_eq!(
        pointed(value).expect("a target").at(41234),
        "postgres://app:p%40ss@127.0.0.1:41234/orders?sslmode=require"
    );
    assert_eq!(
        pointed("redis://cache.example.com")
            .expect("a target")
            .at(7),
        "redis://127.0.0.1:7"
    );
}

#[test]
fn a_value_that_could_be_read_two_ways_points_nowhere() {
    for value in [
        // Several hosts, a socket path, a host in the query as well.
        "postgres://u@db1.example.com,db2.example.com/x",
        "postgres:///orders?host=/tmp",
        "postgres://u@db.example.com/x?host=other.example.com",
        "postgres://u@db.example.com/x?port=1",
        // A password with a `/` in it: the authority ends early, and clients disagree.
        "postgres://u:pa/ss@db.example.com/x",
        // A scheme whose client goes through the proxy, or one purlis does not know.
        "https://db.example.com:8443/",
        "foo://db.example.com:1234",
        "mongodb+srv://cluster.example.com/x",
        // Not one place at all.
        "a plain sentence",
        "",
    ] {
        assert_eq!(target(value), None, "{value}");
    }
}

#[test]
fn a_libpq_string_points_at_its_host_and_port() {
    let value = "host=db.example.com port=16752 dbname=orders user=app password='p w'";
    let p = pointed(value).expect("a target");
    assert_eq!((p.host(), p.port()), ("db.example.com", 16752));
    assert_eq!(
        p.at(41234),
        "host=127.0.0.1 port=41234 dbname=orders user=app password='p w'"
    );
    let p = pointed("dbname=orders host=db.example.com").expect("a target");
    assert_eq!((p.host(), p.port()), ("db.example.com", 5432));
    assert_eq!(p.at(9), "dbname=orders host=127.0.0.1 port=9");
    for value in [
        "host=db1.example.com,db2.example.com dbname=x",
        "host=/tmp dbname=x",
        "host=db.example.com hostaddr=10.0.0.5",
        "dbname=orders user=app",
        "host=db.example.com this is not a pair",
    ] {
        assert_eq!(target(value), None, "{value}");
    }
}

/// #1708: a libpq value that checks the server's certificate by name (`sslmode=verify-full`)
/// keeps its `host`, so the name still matches, and connects to the tunnel through `hostaddr`,
/// which libpq connects to instead of looking the name up. Any other value is pointed as before.
#[test]
fn a_libpq_value_that_checks_the_certificate_by_name_keeps_the_name() {
    let p = pointed("host=db.example.com port=16752 dbname=orders sslmode=verify-full")
        .expect("a target");
    assert_eq!((p.host(), p.port()), ("db.example.com", 16752));
    assert_eq!(
        p.at(41234),
        "host=db.example.com port=41234 dbname=orders sslmode=verify-full hostaddr=127.0.0.1"
    );
    let p = pointed("sslmode='verify-full' host=db.example.com").expect("a target");
    assert_eq!(
        p.at(9),
        "sslmode='verify-full' host=db.example.com port=9 hostaddr=127.0.0.1"
    );
    let p = pointed("postgres://app:pw@db.example.com:16752/orders?sslmode=verify-full")
        .expect("a target");
    assert_eq!(
        p.at(41234),
        "postgres://app:pw@db.example.com:41234/orders?sslmode=verify-full&hostaddr=127.0.0.1"
    );
    // A check that does not compare the name is pointed as before.
    assert_eq!(
        pointed("host=db.example.com sslmode=verify-ca")
            .expect("a target")
            .at(9),
        "host=127.0.0.1 sslmode=verify-ca port=9"
    );
    // A fragment after the query would swallow what is added: the name cannot be kept.
    assert!(
        pointed("postgres://db.example.com/x?sslmode=verify-full#frag")
            .expect("a target")
            .checks_a_name_it_cannot_keep()
    );
}

/// #1708: `PGSSLMODE=verify-full` beside a libpq value that names no `sslmode` of its own checks
/// the name as well, so the name is kept. A value's own `sslmode` outranks it, as in libpq.
#[test]
fn pgsslmode_beside_a_libpq_value_checks_the_name_as_well() {
    let beside = Client {
        pgsslmode: Some("verify-full".to_owned()),
        ..Client::default()
    };
    assert_eq!(
        pointed_for("postgres://app:pw@db.example.com:16752/orders", &beside)
            .expect("a target")
            .at(41234),
        "postgres://app:pw@db.example.com:41234/orders?hostaddr=127.0.0.1"
    );
    assert_eq!(
        pointed_for(
            "postgres://db.example.com/orders?connect_timeout=5",
            &beside
        )
        .expect("a target")
        .at(9),
        "postgres://db.example.com:9/orders?connect_timeout=5&hostaddr=127.0.0.1"
    );
    assert_eq!(
        pointed_for("host=db.example.com dbname=orders", &beside)
            .expect("a target")
            .at(9),
        "host=db.example.com dbname=orders port=9 hostaddr=127.0.0.1"
    );
    // The value's own mode outranks the variable.
    assert_eq!(
        pointed_for("postgres://db.example.com/x?sslmode=require", &beside)
            .expect("a target")
            .at(9),
        "postgres://127.0.0.1:9/x?sslmode=require"
    );
    assert_eq!(
        pointed_for("host=db.example.com sslmode=disable", &beside)
            .expect("a target")
            .at(9),
        "host=127.0.0.1 sslmode=disable port=9"
    );
}

/// #1708: a value whose client checks the server's certificate by name and has no way to keep
/// the name through a tunnel is marked so, and handed as it is: a client that is not libpq
/// (usql's Go drivers) given a libpq value, a JDBC URL, MySQL's `VERIFY_IDENTITY`, MongoDB over
/// TLS, and `rediss`. A value that does not check the name is pointed as before.
#[test]
fn a_value_whose_client_cannot_keep_the_name_says_so() {
    let go = Client {
        reads_hostaddr: false,
        ..Client::default()
    };
    let lost = |value: &str, client: &Client| {
        pointed_for(value, client)
            .expect("a target")
            .checks_a_name_it_cannot_keep()
    };
    let libpq = Client::default();
    for value in [
        "postgres://db.example.com/x?sslmode=verify-full",
        "host=db.example.com sslmode=verify-full",
    ] {
        assert!(lost(value, &go), "{value}");
        assert!(!lost(value, &libpq), "{value}");
    }
    for value in [
        "jdbc:postgresql://db.example.com/x?sslmode=verify-full",
        "pg://db.example.com/x?sslmode=verify-full",
        "mysql://u:p@maria.example.com/app?ssl-mode=VERIFY_IDENTITY",
        "jdbc:mysql://maria.example.com/app?sslMode=VERIFY_IDENTITY",
        "mysql://u:p@maria.example.com/app?tls=true",
        "mongodb://u:p@mongo.example.com/app?tls=true",
        "mongodb://mongo.example.com/app?ssl=true",
        "rediss://cache.example.com",
        "rediss://:pw@cache.example.com:6380/0",
    ] {
        assert!(lost(value, &libpq), "{value}");
    }
    for value in [
        "postgres://db.example.com/x?sslmode=require",
        "pg://db.example.com/x",
        "mysql://u:p@maria.example.com/app?ssl-mode=REQUIRED",
        "mysql://u:p@maria.example.com/app?tls=skip-verify",
        "mongodb://mongo.example.com/app",
        "mongodb://mongo.example.com/app?tls=true&tlsAllowInvalidHostnames=true",
        "redis://cache.example.com",
    ] {
        assert!(!lost(value, &libpq), "{value}");
    }
    // PGSSLMODE reaches libpq and lib/pq, never JDBC.
    let beside_go = Client {
        pgsslmode: Some("verify-full".to_owned()),
        reads_hostaddr: false,
    };
    assert!(lost("pg://db.example.com/x", &beside_go));
    assert!(!lost(
        "jdbc:postgresql://db.example.com/x",
        &Client {
            pgsslmode: Some("verify-full".to_owned()),
            ..Client::default()
        }
    ));
}

/// #1708 (train 53's follow-up): `amqps` checks the certificate by name as its clients do by
/// default, and so does a CockroachDB URL with `sslmode=verify-full`; a PostgreSQL URL for a
/// driver that is not libpq (`postgresql+asyncpg`, `+pg8000`) gets no `hostaddr` it would not
/// read, while one for libpq's own Python drivers (`+psycopg2`, `+psycopg`) keeps the name.
#[test]
fn more_values_whose_name_cannot_be_kept_are_handed_as_they_are() {
    let libpq = Client::default();
    let lost = |value: &str| {
        pointed_for(value, &libpq)
            .expect("a target")
            .checks_a_name_it_cannot_keep()
    };
    for value in [
        "amqps://u:p@mq.example.com/vhost",
        "amqps://mq.example.com:5671",
        "cockroachdb://u@crdb.example.com:26257/app?sslmode=verify-full",
        "cockroach://crdb.example.com/app?sslmode=verify-full",
        "postgresql+asyncpg://u:p@db.example.com/app?sslmode=verify-full",
        "postgresql+pg8000://db.example.com/app?sslmode=verify-full",
    ] {
        assert!(lost(value), "{value}");
    }
    for value in [
        "amqp://mq.example.com/vhost",
        "cockroachdb://u@crdb.example.com:26257/app?sslmode=require",
        "postgresql+asyncpg://u:p@db.example.com/app",
    ] {
        assert!(!lost(value), "{value}");
    }
    assert_eq!(
        pointed("postgresql+psycopg2://app@db.example.com/orders?sslmode=verify-full")
            .expect("a target")
            .at(9),
        "postgresql+psycopg2://app@db.example.com:9/orders?sslmode=verify-full&hostaddr=127.0.0.1"
    );
}

/// #1708: a SQL Server URL keeps the server's name for its certificate in
/// `hostNameInCertificate`, which its driver checks the certificate against instead of the
/// host it connects to. One that names it already is pointed as before.
#[test]
fn a_sql_server_url_keeps_the_name_for_its_certificate() {
    assert_eq!(
        pointed("sqlserver://u:p@sql.example.com:14330?database=app&encrypt=true")
            .expect("a target")
            .at(9),
        "sqlserver://u:p@127.0.0.1:9?database=app&encrypt=true&hostNameInCertificate=sql.example.com"
    );
    assert_eq!(
        pointed("ms://sql.example.com/inst")
            .expect("a target")
            .at(9),
        "ms://127.0.0.1:9/inst?hostNameInCertificate=sql.example.com"
    );
    assert_eq!(
        pointed("mssql://sql.example.com?encrypt=true#x")
            .expect("a target")
            .at(9),
        "mssql://127.0.0.1:9?encrypt=true&hostNameInCertificate=sql.example.com#x"
    );
    assert_eq!(
        pointed("sqlserver://sql.example.com?HostNameInCertificate=other.example.com")
            .expect("a target")
            .at(9),
        "sqlserver://127.0.0.1:9?HostNameInCertificate=other.example.com"
    );
}

#[test]
fn a_bare_host_and_port_points_there() {
    let p = pointed("db.example.com:16752").expect("a target");
    assert_eq!((p.host(), p.port()), ("db.example.com", 16752));
    assert_eq!(p.at(41234), "127.0.0.1:41234");
    assert_eq!(target("db.example.com"), None, "no port, nothing to point");
    assert_eq!(target("user:secret"), None, "a port is digits");
}

#[test]
fn a_pointed_value_never_shows_more_than_where_it_points() {
    let p = pointed("postgres://app:hunter2@db.example.com:5432/x").expect("a target");
    let shown = format!("{p:?}");
    assert!(
        shown.contains("db.example.com") && !shown.contains("hunter2"),
        "{shown}"
    );
}

mod routes {
    use std::net::{IpAddr, Ipv4Addr};

    use super::super::reach::{By, Decision, Reach};
    use super::super::tunnel::{Client, Route, route};

    fn reach() -> Reach {
        Reach::of(vec![
            ("api.example.com".to_owned(), By::Open),
            ("db.example.com:16752".to_owned(), By::Chat),
            ("10.0.0.5:5432".to_owned(), By::You),
        ])
    }

    const OWN: Option<&[IpAddr]> = Some(&[IpAddr::V4(Ipv4Addr::new(192, 168, 1, 20))]);

    #[test]
    fn only_a_host_listed_with_that_exact_port_is_tunnelled_to() {
        let through = |value: &str| match route(value, &Client::default(), &reach(), OWN) {
            Route::Through(p, decision) => Some((p.target(), decision)),
            _ => None,
        };
        assert_eq!(
            through("postgres://u:p@db.example.com:16752/x"),
            Some((
                "db.example.com:16752".to_owned(),
                Decision::Allowed(By::Chat)
            ))
        );
        assert_eq!(
            through("host=10.0.0.5 dbname=x"),
            Some(("10.0.0.5:5432".to_owned(), Decision::Allowed(By::You)))
        );
        // Listed without a port: the proxy carries it on HTTPS's port, never a raw tunnel.
        assert!(matches!(
            route("postgres://api.example.com/x", &Client::default(), &reach(), OWN),
            Route::Refused(p) if p.target() == "api.example.com:5432"
        ));
        // Another port of a listed host is another host and port.
        assert!(matches!(
            route("db.example.com:5432", &Client::default(), &reach(), OWN),
            Route::Refused(_)
        ));
    }

    #[test]
    fn this_machine_and_metadata_are_never_tunnelled_to() {
        for value in [
            "postgres://127.0.0.1:5432/x",
            "postgres://[::1]:5432/x",
            "redis://169.254.169.254:6379",
            "postgres://192.168.1.20:5432/x",
        ] {
            assert!(
                matches!(
                    route(value, &Client::default(), &reach(), OWN),
                    Route::Local(_)
                ),
                "{value}"
            );
        }
    }

    /// #1708: a value whose client checks the name it cannot keep is never tunnelled or
    /// refused: allowing its host would open a tunnel the certificate check fails on. This
    /// machine is still said as this machine.
    #[test]
    fn a_name_that_cannot_be_kept_is_handed_as_it_is() {
        for value in [
            "rediss://db.example.com:16752",
            "rediss://other.example.com:6379",
        ] {
            assert!(
                matches!(
                    route(value, &Client::default(), &reach(), OWN),
                    Route::ByName(_)
                ),
                "{value}"
            );
        }
        assert!(matches!(
            route("rediss://127.0.0.1:6379", &Client::default(), &reach(), OWN),
            Route::Local(_)
        ));
    }

    #[test]
    fn where_this_machine_s_addresses_cannot_be_read_only_its_loopback_is_decided() {
        let reach = reach().and([("127.0.0.1:5432".to_owned(), By::Chat)]);
        let to = |value: &str| route(value, &Client::default(), &reach, None);
        assert!(matches!(
            to("postgres://db.example.com:16752/x"),
            Route::Unread(_)
        ));
        assert!(matches!(to("postgres://10.0.0.5:5432/x"), Route::Unread(_)));
        assert!(matches!(
            to("postgres://127.0.0.1:5432/x"),
            Route::Through(..)
        ));
        assert!(matches!(to("postgres://127.0.0.1:5433/x"), Route::Local(_)));
    }

    #[test]
    fn a_value_that_points_nowhere_is_left_as_it_is() {
        assert_eq!(
            route("hunter2", &Client::default(), &reach(), OWN),
            Route::Untouched
        );
        assert_eq!(
            route(
                "https://api.example.com/",
                &Client::default(),
                &reach(),
                OWN
            ),
            Route::Untouched
        );
    }
}

mod ssh {
    use super::super::tunnel::{GIT_SSH_ENV, SshRoute};

    #[test]
    fn a_chats_ssh_leaves_through_its_socks_port_and_still_reads_the_persons_config() {
        let tmp = tempfile::tempdir().expect("a temp dir");
        let route = SshRoute::write(
            tmp.path(),
            41999,
            Some(std::path::Path::new("/opt/purlis/bin/purlis")),
        )
        .expect("written");
        let config = std::fs::read_to_string(route.config()).expect("its config");
        let lines: Vec<&str> = config.lines().map(str::trim).collect();
        let proxy = lines
            .iter()
            .position(|l| *l == "ProxyCommand '/opt/purlis/bin/purlis' _ssh-proxy 41999 %h %p")
            .expect("the SOCKS port, for every host");
        let include = lines
            .iter()
            .position(|l| *l == "Include ~/.ssh/config")
            .expect("the person's own config");
        assert!(
            proxy < include,
            "purlis's ProxyCommand is read first, so it wins:\n{config}"
        );
        // No connection rides a master another ssh opened outside the sandbox: first, so it wins.
        for line in ["ControlMaster no", "ControlPath none"] {
            let at = lines.iter().position(|l| *l == line).expect(line);
            assert!(at < include, "{line} first:\n{config}");
        }
        assert!(
            !config.contains("IdentityFile") && !config.contains("IdentityAgent"),
            "signing is not the route's:\n{config}"
        );
        let ssh = std::fs::read_to_string(route.bin().join("ssh")).expect("its ssh");
        assert!(ssh.starts_with("#!/bin/sh\n"), "{ssh}");
        assert!(
            ssh.contains(&format!(
                "exec /usr/bin/ssh -F '{}' \"$@\"",
                route.config().display()
            )),
            "{ssh}"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(route.bin().join("ssh"))
                .expect("its ssh")
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o700, "run by the chat's user alone");
        }
        assert_eq!(
            route.env(),
            vec![(
                GIT_SSH_ENV.to_owned(),
                format!("'{}'", route.bin().join("ssh").display())
            )],
            "git over ssh takes the route whatever the chat's PATH"
        );
    }

    #[test]
    fn a_path_that_starts_with_the_route_finds_its_ssh_first() {
        let tmp = tempfile::tempdir().expect("a temp dir");
        let route = SshRoute::write(tmp.path(), 1, None).expect("written");
        assert_eq!(
            route.on_path("/opt/homebrew/bin:/usr/bin"),
            format!("{}:/opt/homebrew/bin:/usr/bin", route.bin().display())
        );
        assert_eq!(route.on_path(""), route.bin().display().to_string());
        assert_eq!(
            route.first_on_path(vec![("HOME".into(), "/h".into())]),
            vec![("HOME".into(), "/h".into())],
            "no PATH, none made"
        );
        assert_eq!(
            route.first_on_path(vec![
                ("HOME".into(), "/h".into()),
                ("PATH".into(), "/usr/bin".into())
            ]),
            vec![
                ("HOME".into(), "/h".into()),
                ("PATH".into(), format!("{}:/usr/bin", route.bin().display()))
            ]
        );
    }
}

/// A Claude Code chat's ssh route (#1667, line 3): its harness runs outside its sandbox, so the
/// route is written where no chat writes, and handed to the commands its sandbox runs alone,
/// through the file Claude Code reads before each one.
mod claude_route {
    use std::path::Path;

    use super::super::tunnel::{CLAUDE_ENV_NAME, SshRoute, routed_in, routes_folder, sweep_routes};

    #[test]
    fn the_routes_folder_is_under_the_apps_state_which_no_chat_writes() {
        let root = tempfile::tempdir().expect("a project");
        assert_eq!(
            routes_folder(root.path()),
            crate::names::state(root.path()).join("app").join("ssh")
        );
    }

    #[test]
    fn a_chats_route_is_its_own_folder_in_the_routes_folder_and_goes_with_it() {
        let root = tempfile::tempdir().expect("a project");
        let within = routes_folder(root.path());
        let purlis = std::path::Path::new("/opt/purlis/bin/purlis");
        let (one, route) = routed_in(&within, 41999, Some(purlis)).expect("written");
        let (two, _) = routed_in(&within, 42000, None).expect("written");
        assert_ne!(one.path(), two.path(), "each chat its own");
        assert!(route.config().starts_with(one.path()), "{route:?}");
        let config = std::fs::read_to_string(route.config()).expect("its config");
        assert!(config.contains("_ssh-proxy 41999 %h %p"), "{config}");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&within)
                .expect("made")
                .permissions()
                .mode();
            assert_eq!(mode & 0o077, 0, "the person's alone");
        }
        let gone = one.path().to_path_buf();
        drop(one);
        assert!(!gone.exists(), "removed as the chat ends");
        assert!(two.path().exists(), "another chat's stays");
    }

    #[cfg(unix)]
    #[test]
    fn a_routes_folder_that_is_a_link_is_refused() {
        let root = tempfile::tempdir().expect("a project");
        let elsewhere = tempfile::tempdir().expect("elsewhere");
        let within = routes_folder(root.path());
        std::fs::create_dir_all(within.parent().unwrap()).expect("the app's state");
        std::os::unix::fs::symlink(elsewhere.path(), &within).expect("a link");
        assert!(routed_in(&within, 1, None).is_err());
        assert_eq!(
            std::fs::read_dir(elsewhere.path()).unwrap().count(),
            0,
            "nothing written behind the link"
        );
    }

    /// A pid that names no live process: a child that ran and was waited for.
    fn a_gone_pid() -> u32 {
        let mut child =
            crate::forklock::spawn(&mut std::process::Command::new("true")).expect("true runs");
        let pid = child.id();
        child.wait().expect("waited for");
        assert!(
            !crate::process::alive(pid),
            "the test needs a pid that is gone"
        );
        pid
    }

    #[test]
    fn a_chats_route_folder_names_the_process_that_holds_it() {
        let root = tempfile::tempdir().expect("a project");
        let (dir, _) = routed_in(&routes_folder(root.path()), 1, None).expect("written");
        let name = dir
            .path()
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        assert!(
            name.starts_with(&format!("chat-{}-", std::process::id())),
            "{name}"
        );
    }

    /// #1708: a route whose app was killed is never dropped, so its folder stays; the next
    /// open of the project sweeps it. Only a folder of purlis's own shape, made by a process
    /// that is gone, goes: a live chat's route, this process's, a name purlis did not make, a
    /// file and a link (and what it names) all stay.
    #[cfg(unix)]
    #[test]
    fn a_route_folder_whose_process_is_gone_is_swept_and_nothing_else_is() {
        let root = tempfile::tempdir().expect("a project");
        let within = routes_folder(root.path());
        let (live, _) = routed_in(&within, 1, None).expect("written");
        let gone = a_gone_pid();
        let left = within.join(format!("chat-{gone}-a1b2c3"));
        SshRoute::write(&left, 1, None).expect("a crashed chat's route");
        let never = within.join(format!("chat-{}-zzzzzz", u32::MAX));
        std::fs::create_dir(&never).expect("made");
        let foreign = within.join("notes");
        std::fs::create_dir(&foreign).expect("made");
        let old_shape = within.join("chat-a1b2c3");
        std::fs::create_dir(&old_shape).expect("made");
        let file = within.join(format!("chat-{gone}-file"));
        std::fs::write(&file, "").expect("written");
        let elsewhere = tempfile::tempdir().expect("elsewhere");
        std::fs::write(elsewhere.path().join("kept"), "").expect("written");
        let link = within.join(format!("chat-{gone}-link"));
        std::os::unix::fs::symlink(elsewhere.path(), &link).expect("a link");

        assert_eq!(sweep_routes(root.path()), 2);
        assert!(!left.exists(), "a gone process's route is swept");
        assert!(!never.exists(), "a pid no process can have is gone too");
        assert!(live.path().exists(), "this process's route stays");
        assert!(foreign.exists() && old_shape.exists() && file.exists());
        assert!(link.symlink_metadata().is_ok(), "a link is not removed");
        assert!(elsewhere.path().join("kept").exists(), "nor swept through");
        assert_eq!(sweep_routes(root.path()), 0, "once");
    }

    #[cfg(unix)]
    #[test]
    fn a_routes_folder_that_is_a_link_is_not_swept_through() {
        let root = tempfile::tempdir().expect("a project");
        let elsewhere = tempfile::tempdir().expect("elsewhere");
        let within = routes_folder(root.path());
        std::fs::create_dir_all(within.parent().unwrap()).expect("the app's state");
        std::os::unix::fs::symlink(elsewhere.path(), &within).expect("a link");
        let behind = elsewhere
            .path()
            .join(format!("chat-{}-a1b2c3", a_gone_pid()));
        std::fs::create_dir(&behind).expect("made");
        assert_eq!(sweep_routes(root.path()), 0);
        assert!(behind.exists());
    }

    #[test]
    fn a_project_with_no_routes_folder_sweeps_nothing() {
        let root = tempfile::tempdir().expect("a project");
        assert_eq!(sweep_routes(root.path()), 0);
    }

    fn path_line(text: &str) -> &str {
        text.lines()
            .find(|line| line.starts_with("PATH="))
            .expect("a PATH line")
    }

    #[test]
    fn its_env_file_puts_the_route_first_on_each_commands_path() {
        let root = tempfile::tempdir().expect("a project");
        let (_dir, route) = routed_in(&routes_folder(root.path()), 1, None).expect("written");
        let file = route.write_claude_env(None, None).expect("written");
        assert_eq!(file.file_name().unwrap(), CLAUDE_ENV_NAME);
        assert!(file.starts_with(route.config().parent().unwrap()));
        let text = std::fs::read_to_string(&file).expect("its text");
        assert_eq!(
            path_line(&text),
            format!("PATH='{}':\"$PATH\"", route.bin().display())
        );
        assert!(text.contains("\nexport PATH\n"), "{text}");
        // Only PATH: no key, no agent, no variable of a vault's.
        let set: Vec<&str> = text
            .lines()
            .filter(|line| !line.starts_with('#') && !line.is_empty())
            .collect();
        assert_eq!(set.len(), 2, "{text}");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&file).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
    }

    #[test]
    fn the_persona_tools_folder_goes_before_the_route_in_one_env_file() {
        let root = tempfile::tempdir().expect("a project");
        let (_dir, route) = routed_in(&routes_folder(root.path()), 1, None).expect("written");
        let tools = Path::new("/p/.purlis/app/tools/devops/it's bin");
        let file = route.write_claude_env(Some(tools), None).expect("written");
        let text = std::fs::read_to_string(file).expect("its text");
        assert_eq!(
            path_line(&text),
            format!(
                "PATH='/p/.purlis/app/tools/devops/it'\\''s bin':'{}':\"$PATH\"",
                route.bin().display()
            )
        );
        // Written again, as a chat reopens: the same file, its text replaced.
        let again = route.write_claude_env(None, None).expect("written");
        assert_eq!(
            path_line(&std::fs::read_to_string(again).unwrap()),
            format!("PATH='{}':\"$PATH\"", route.bin().display())
        );
    }

    #[test]
    fn a_route_written_in_a_chats_temp_directory_is_not_one_a_claude_code_chat_takes() {
        let root = tempfile::tempdir().expect("a project");
        let tmp = tempfile::tempdir().expect("a chat's temp directory");
        let route = SshRoute::write(tmp.path(), 1, None).expect("written");
        assert!(!route.is_within(&routes_folder(root.path())));
        let (_dir, kept) = routed_in(&routes_folder(root.path()), 1, None).expect("written");
        assert!(kept.is_within(&routes_folder(root.path())));
    }
}

/// The forwarder, through real sockets: first run on CI.
mod forwarding {
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use super::super::reach::{By, Decision, Reach};
    use super::super::tunnel::{Tunnel, pointed};

    type Told = Arc<Mutex<Vec<(Option<String>, &'static str, u64)>>>;

    fn opened(target: &str, listed: &[&str]) -> (Tunnel, Told) {
        let told: Told = Arc::default();
        let reach = Reach::of(
            listed
                .iter()
                .map(|host| ((*host).to_owned(), By::Chat))
                .collect(),
        );
        let tunnel = Tunnel::open(
            &pointed(target).expect("a target"),
            &Decision::Allowed(By::Chat),
            reach,
            Some({
                let told = Arc::clone(&told);
                Arc::new(move |target: Option<&str>, by: &'static str, times: u64| {
                    told.lock()
                        .unwrap()
                        .push((target.map(str::to_owned), by, times));
                })
            }),
        )
        .expect("a tunnel");
        (tunnel, told)
    }

    #[test]
    fn a_tunnel_carries_each_connection_to_exactly_its_host_and_port_and_tells_it() {
        let host = TcpListener::bind("127.0.0.1:0").expect("a host");
        let at = format!("127.0.0.1:{}", host.local_addr().unwrap().port());
        let (tunnel, told) = opened(&at, &[at.as_str()]);
        let serving = std::thread::spawn(move || {
            for _ in 0..2 {
                let (mut conn, _) = host.accept().expect("a connection");
                let mut asked = [0u8; 4];
                conn.read_exact(&mut asked).unwrap();
                conn.write_all(&asked).unwrap();
            }
        });
        for _ in 0..2 {
            let mut client = TcpStream::connect(("127.0.0.1", tunnel.port())).expect("in");
            // Whatever the client says, it reaches the one host: nothing it sends is a target.
            client.write_all(b"CONN").unwrap();
            let mut back = [0u8; 4];
            client.read_exact(&mut back).unwrap();
            assert_eq!(&back, b"CONN");
        }
        serving.join().unwrap();
        drop(tunnel);
        let told = told.lock().unwrap().clone();
        let total: u64 = told
            .iter()
            .filter(|(target, by, _)| target.as_deref() == Some(at.as_str()) && *by == "chat")
            .map(|(_, _, n)| n)
            .sum();
        assert_eq!(total, 2, "every connection in the record: {told:?}");
    }

    #[test]
    fn a_name_that_resolves_to_this_machine_is_never_reached_through_a_tunnel() {
        let host = TcpListener::bind("127.0.0.1:0").expect("a host");
        host.set_nonblocking(true).unwrap();
        let port = host.local_addr().unwrap().port();
        // Listed by name, never as the exact address: the local-address check refuses it.
        let target = format!("localhost:{port}");
        let (tunnel, told) = opened(&target, &[target.as_str()]);
        let mut client = TcpStream::connect(("127.0.0.1", tunnel.port())).expect("in");
        client
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut buf = [0u8; 1];
        assert_eq!(
            client.read(&mut buf).unwrap_or(0),
            0,
            "closed, nothing carried"
        );
        assert!(host.accept().is_err(), "the host was never connected to");
        drop(tunnel);
        assert!(
            told.lock()
                .unwrap()
                .iter()
                .any(|(t, by, _)| t.as_deref() == Some(target.as_str()) && *by == "refused"),
            "{:?}",
            told.lock().unwrap()
        );
    }

    #[test]
    fn a_tunnel_that_ends_closes_what_it_carries_and_takes_no_more() {
        let host = TcpListener::bind("127.0.0.1:0").expect("a host");
        let at = format!("127.0.0.1:{}", host.local_addr().unwrap().port());
        let (tunnel, _) = opened(&at, &[at.as_str()]);
        let port = tunnel.port();
        let mut client = TcpStream::connect(("127.0.0.1", port)).expect("in");
        let (_held, _) = host.accept().expect("carried");
        drop(tunnel);
        client
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut buf = [0u8; 1];
        assert_eq!(
            client.read(&mut buf).unwrap_or(0),
            0,
            "closed with the tunnel"
        );
        // Nothing listens there any more, or what does closes at once.
        if let Ok(mut late) = TcpStream::connect(("127.0.0.1", port)) {
            late.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
            assert_eq!(late.read(&mut buf).unwrap_or(0), 0);
        }
    }
}
