// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Charter's egress proxy, driven over real sockets: a listed host is reached, and anything
//! else is refused before a connection to it is made.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::time::{Duration, Instant};

use super::{
    Limits, MORE_COUNTED_AT_MOST, Proxy, REFUSALS_KEPT, Refusals, allows, allows_on, reachable,
};
use crate::sandbox::reach::{By, Reach};

/// A reach that lists nothing exactly: no local address is let through.
fn none() -> Reach {
    Reach::default()
}

/// The listed host every carried test request goes to: the address itself, so a name that
/// also resolves to `::1`, where another program on the machine may listen, is never asked.
const LOOPBACK: &str = "127.0.0.1";

/// The test server's own address and port, listed exactly: the one way the local-address
/// check lets this machine be reached (#1664), so the proxy can be driven against a server here.
fn exactly(port: u16) -> String {
    format!("{LOOPBACK}:{port}")
}

/// A server on this machine that answers each connection by echoing what it is sent, and the
/// port it listens on.
fn an_echo_server() -> (TcpListener, u16) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a listener");
    let port = listener.local_addr().expect("an address").port();
    (listener, port)
}

/// The connection on `listener` whose first bytes are `first`: the proxy's. A port another
/// test of this binary let go of and asks again (one looking for a port nobody listens on)
/// may land here first, so any other connection is let go.
fn proxys(listener: &TcpListener, first: &[u8]) -> TcpStream {
    loop {
        let (stream, _) = listener.accept().expect("a connection");
        stream
            .set_read_timeout(Some(Duration::from_secs(15)))
            .expect("a timeout");
        let mut seen = vec![0u8; first.len()];
        let mut have = 0;
        while have < first.len() {
            match stream.peek(&mut seen) {
                Ok(0) | Err(_) => break,
                Ok(n) => have = n,
            }
            if have < first.len() {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        if have >= first.len() && seen == first {
            return stream;
        }
    }
}

fn echo_once(listener: TcpListener) -> std::thread::JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut stream = proxys(&listener, b"ping");
        let mut buf = [0u8; 4];
        stream.read_exact(&mut buf).expect("four bytes");
        stream.write_all(&buf).expect("echoed");
        buf.to_vec()
    })
}

fn to(proxy: &Proxy) -> TcpStream {
    let stream = TcpStream::connect(("127.0.0.1", proxy.port())).expect("the proxy");
    stream
        .set_read_timeout(Some(Duration::from_secs(15)))
        .expect("a timeout");
    stream
}

/// The status line the proxy answers `request` with.
fn status(stream: &mut TcpStream, request: &str) -> String {
    stream.write_all(request.as_bytes()).expect("sent");
    let mut reader = BufReader::new(stream.try_clone().expect("a clone"));
    let mut line = String::new();
    reader.read_line(&mut line).expect("a status line");
    // The rest of the head, so what follows is the tunnel's.
    loop {
        let mut header = String::new();
        reader.read_line(&mut header).expect("a header");
        if header == "\r\n" || header.is_empty() {
            break;
        }
    }
    line.trim_end().to_owned()
}

#[test]
fn a_listed_host_is_tunnelled_to() {
    let (listener, port) = an_echo_server();
    let echoed = echo_once(listener);
    let proxy = Proxy::allowing(vec![exactly(port)], vec![port]).expect("a proxy");
    let mut client = to(&proxy);
    let said = status(
        &mut client,
        &format!("CONNECT 127.0.0.1:{port} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"),
    );
    assert_eq!(said, "HTTP/1.1 200 Connection established");
    client.write_all(b"ping").expect("through the tunnel");
    let mut back = [0u8; 4];
    client.read_exact(&mut back).expect("echoed back");
    assert_eq!(&back, b"ping");
    assert_eq!(echoed.join().expect("the server"), b"ping");
}

#[test]
fn an_unlisted_host_is_refused_and_never_connected_to() {
    let (listener, port) = an_echo_server();
    listener.set_nonblocking(true).expect("nonblocking");
    let proxy = Proxy::allowing(vec!["example.com".to_owned()], vec![port]).expect("a proxy");
    let mut client = to(&proxy);
    let said = status(
        &mut client,
        &format!("CONNECT 127.0.0.1:{port} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"),
    );
    assert_eq!(said, "HTTP/1.1 403 Forbidden");
    std::thread::sleep(Duration::from_millis(200));
    assert!(
        listener.accept().is_err(),
        "the proxy connected to a host it refused"
    );
}

#[test]
fn a_listed_host_on_a_port_charter_does_not_carry_is_refused() {
    let (listener, port) = an_echo_server();
    listener.set_nonblocking(true).expect("nonblocking");
    let proxy = Proxy::allowing(vec![LOOPBACK.to_owned()], vec![443]).expect("a proxy");
    let mut client = to(&proxy);
    let said = status(
        &mut client,
        &format!("CONNECT 127.0.0.1:{port} HTTP/1.1\r\n\r\n"),
    );
    assert_eq!(said, "HTTP/1.1 403 Forbidden");
    std::thread::sleep(Duration::from_millis(200));
    assert!(listener.accept().is_err());
}

#[test]
fn a_plain_request_to_a_listed_host_is_carried_in_origin_form() {
    let (listener, port) = an_echo_server();
    let upstream = std::thread::spawn(move || {
        let stream = proxys(&listener, b"GET /simple/x");
        let mut reader = BufReader::new(stream.try_clone().expect("a clone"));
        let mut first = String::new();
        reader.read_line(&mut first).expect("a request line");
        // The whole head, so the close that follows is not a reset that loses the answer.
        loop {
            let mut header = String::new();
            reader.read_line(&mut header).expect("a header");
            if header == "\r\n" || header.is_empty() {
                break;
            }
        }
        let mut stream = stream;
        stream
            .write_all(b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n")
            .expect("answered");
        first
    });
    let proxy = Proxy::allowing(vec![exactly(port)], vec![port]).expect("a proxy");
    let mut client = to(&proxy);
    let said = status(
        &mut client,
        &format!("GET http://127.0.0.1:{port}/simple/x HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"),
    );
    assert_eq!(said, "HTTP/1.1 204 No Content");
    assert_eq!(
        upstream.join().expect("the server"),
        "GET /simple/x HTTP/1.1\r\n"
    );
}

#[test]
fn a_plain_request_to_an_unlisted_host_is_refused() {
    let proxy = Proxy::allowing(vec![LOOPBACK.to_owned()], vec![80]).expect("a proxy");
    let mut client = to(&proxy);
    let said = status(
        &mut client,
        "GET http://example.com/ HTTP/1.1\r\nHost: example.com\r\n\r\n",
    );
    assert_eq!(said, "HTTP/1.1 403 Forbidden");
}

#[test]
fn a_request_that_is_not_http_is_refused() {
    let proxy = Proxy::allowing(vec![LOOPBACK.to_owned()], vec![80]).expect("a proxy");
    let mut client = to(&proxy);
    let said = status(&mut client, "\x16\x03\x01 not a proxy request\r\n\r\n");
    assert_eq!(said, "HTTP/1.1 400 Bad Request");
}

#[test]
fn the_production_proxy_tunnels_only_to_https_and_carries_plain_requests_only_to_http() {
    let proxy = Proxy::start(vec![LOOPBACK.to_owned()]).expect("a proxy");
    // Refused before any connection is tried, so nothing need listen on either port.
    let mut tunnel = to(&proxy);
    assert_eq!(
        status(
            &mut tunnel,
            "CONNECT 127.0.0.1:80 HTTP/1.1\r\nHost: 127.0.0.1:80\r\n\r\n"
        ),
        "HTTP/1.1 403 Forbidden"
    );
    let mut plain = to(&proxy);
    assert_eq!(
        status(
            &mut plain,
            "GET http://127.0.0.1:443/ HTTP/1.1\r\nHost: 127.0.0.1:443\r\n\r\n"
        ),
        "HTTP/1.1 403 Forbidden"
    );
}

#[test]
fn a_head_that_two_parsers_could_read_two_ways_is_refused() {
    // Each of these is read one way here and may be read another by the host it would reach:
    // a folded header, two Hosts, no Host, two lengths, a length that is not a number, a space
    // before a colon, a bare LF.
    let proxy = Proxy::allowing(vec![LOOPBACK.to_owned()], vec![80]).expect("a proxy");
    for head in [
        "GET http://127.0.0.1/ HTTP/1.1\r\nHost: 127.0.0.1\r\nX-A: 1\r\n folded\r\n\r\n",
        "GET http://127.0.0.1/ HTTP/1.1\r\nHost: 127.0.0.1\r\nHost: other.test\r\n\r\n",
        "GET http://127.0.0.1/ HTTP/1.1\r\nX-A: 1\r\n\r\n",
        "POST http://127.0.0.1/ HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 1\r\nContent-Length: 2\r\n\r\n",
        "POST http://127.0.0.1/ HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: +1\r\n\r\n",
        "GET http://127.0.0.1/ HTTP/1.1\r\nHost : 127.0.0.1\r\n\r\n",
        "GET http://127.0.0.1/ HTTP/1.1\nHost: 127.0.0.1\r\n\r\n",
        "GET  http://127.0.0.1/ HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n",
        "GET http://127.0.0.1/ HTTP/2.0\r\nHost: 127.0.0.1\r\n\r\n",
    ] {
        let mut client = to(&proxy);
        assert_eq!(
            status(&mut client, head),
            "HTTP/1.1 400 Bad Request",
            "{head:?}"
        );
    }
}

#[test]
fn a_head_that_comes_too_slowly_is_given_up_on() {
    let proxy = Proxy::limited(
        vec![LOOPBACK.to_owned()],
        vec![443],
        Limits {
            connections: 8,
            idle: Duration::from_secs(60),
            head: Duration::from_millis(400),
            patience: crate::sandbox::timings::Timings::production().patience(),
        },
    )
    .expect("a proxy");
    let mut client = to(&proxy);
    let began = std::time::Instant::now();
    // A byte at a time, each well inside a read's own patience.
    for byte in b"CONNECT 127.0.0.1:443 HTTP/1.1\r\n" {
        if client.write_all(&[*byte]).is_err() {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
        if began.elapsed() > Duration::from_secs(3) {
            break;
        }
    }
    let mut said = String::new();
    let _ = BufReader::new(&mut client).read_line(&mut said);
    assert!(!said.starts_with("HTTP/1.1 200"), "{said}");
    assert!(
        began.elapsed() < Duration::from_secs(3),
        "{:?}",
        began.elapsed()
    );
}

/// What is left on a port a proxy listened on.
#[derive(Debug, PartialEq, Eq)]
enum Left {
    /// Nothing listens there: this test could take the port itself.
    Free,
    /// The proxy: it answered a request with a refusal it keeps.
    TheProxy,
    /// Another listener, which took the port once the proxy let it go (#2609).
    Another,
}

/// Whether `port` is free, by binding it: never while any socket still listens there. A moment
/// is allowed for the proxy's accept to see the stop and close its listener.
fn free(port: u16) -> bool {
    let until = std::time::Instant::now() + Duration::from_secs(1);
    loop {
        if TcpListener::bind(("127.0.0.1", port)).is_ok() {
            return true;
        }
        if std::time::Instant::now() >= until {
            return false;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// What is left on `port`, the HTTP port of a proxy keeping `refusals`. Where something still
/// listens, it is asked to tunnel to a host nothing lists: the proxy would keep that refusal in
/// `refusals` before it answered, and any other listener never could.
fn left_on(port: u16, refusals: &Refusals) -> Left {
    if free(port) {
        return Left::Free;
    }
    if let Ok(mut stream) = TcpStream::connect(("127.0.0.1", port)) {
        let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
        let _ = stream.write_all(b"CONNECT left-behind.example:443 HTTP/1.1\r\n\r\n");
        let _ = stream.read(&mut [0u8; 64]);
    }
    if refusals.refused().is_empty() {
        Left::Another
    } else {
        Left::TheProxy
    }
}

/// A proxy is dropped, `after_drop` is given its HTTP port, and both its ports must be left
/// free. A port another listener took first proves nothing either way, so a new proxy is tried,
/// a few times at most; a port the dropped proxy still answers on fails at once.
fn a_dropped_proxy_leaves_its_ports_free(mut after_drop: impl FnMut(u16)) {
    for _ in 0..5 {
        let refusals = Refusals::default();
        let proxy = Proxy::start_keeping(vec![], refusals.clone()).expect("a proxy");
        let (http, socks) = (proxy.port(), proxy.socks_port());
        drop(proxy);
        after_drop(http);
        match left_on(http, &refusals) {
            Left::TheProxy => panic!("a dropped proxy still answers on {http}"),
            Left::Another => continue,
            Left::Free if free(socks) => return,
            Left::Free => continue,
        }
    }
    panic!("no dropped proxy left both its ports free, in five tries");
}

#[test]
fn a_proxy_stops_listening_when_it_is_dropped() {
    a_dropped_proxy_leaves_its_ports_free(|_| {});
}

/// Another listener taking a dropped proxy's port the moment it is free is never the proxy
/// still listening (#2609): the check is not fooled by it, and still passes.
#[test]
fn a_port_another_listener_takes_after_the_drop_is_not_taken_for_the_proxy() {
    let mut taken: Option<TcpListener> = None;
    let mut tries = 0;
    a_dropped_proxy_leaves_its_ports_free(|port| {
        tries += 1;
        if taken.is_some() {
            return;
        }
        let until = std::time::Instant::now() + Duration::from_secs(1);
        while taken.is_none() && std::time::Instant::now() < until {
            taken = TcpListener::bind(("127.0.0.1", port)).ok();
            std::thread::sleep(Duration::from_millis(5));
        }
    });
    assert!(taken.is_some(), "the freed port was never taken");
    assert!(tries >= 2, "the taken port passed as free");
}

/// The check tells a proxy still listening from another listener: what it proves is not empty.
#[test]
fn a_proxy_still_listening_is_told_from_another_listener() {
    let refusals = Refusals::default();
    let proxy = Proxy::start_keeping(vec![], refusals.clone()).expect("a proxy");
    assert_eq!(left_on(proxy.port(), &refusals), Left::TheProxy);
}

#[test]
fn a_host_is_allowed_only_as_listed_or_under_a_listed_wildcard() {
    let listed = [
        "api.openai.com".to_owned(),
        "*.githubusercontent.com".to_owned(),
    ];
    for (host, want) in [
        ("api.openai.com", true),
        ("API.OpenAI.com", true),
        ("api.openai.com.", true),
        ("openai.com", false),
        ("evil-api.openai.com", false),
        ("api.openai.com.evil.test", false),
        ("raw.githubusercontent.com", true),
        ("a.b.githubusercontent.com", true),
        ("githubusercontent.com", false),
        ("evilgithubusercontent.com", false),
        ("raw.githubusercontent.com.evil.test", false),
        ("", false),
        ("127.0.0.1", false),
    ] {
        assert_eq!(allows(&listed, host), want, "{host}");
    }
}

#[test]
fn a_plain_request_whose_host_header_names_another_host_is_refused() {
    // The address is a listed host's, and the `Host` another's: a shared front end would
    // answer for the other one.
    let (listener, port) = an_echo_server();
    listener.set_nonblocking(true).expect("nonblocking");
    let proxy = Proxy::allowing(vec![LOOPBACK.to_owned()], vec![port]).expect("a proxy");
    let mut client = to(&proxy);
    let said = status(
        &mut client,
        &format!("GET http://127.0.0.1:{port}/ HTTP/1.1\r\nHost: unlisted.example\r\n\r\n"),
    );
    assert_eq!(said, "HTTP/1.1 403 Forbidden");
    std::thread::sleep(Duration::from_millis(200));
    assert!(listener.accept().is_err());
}

#[test]
fn a_host_header_naming_an_ipv6_address_in_brackets_is_its_targets_host() {
    // `http://[::1]/` is sent with `Host: [::1]`: its last colon is inside the brackets.
    for (named, host, port, same) in [
        ("[::1]", "::1", 80, true),
        ("[::1]:8080", "::1", 8080, true),
        ("[::1]:8080", "::1", 80, false),
        ("[::1]", "::2", 80, false),
        ("[::1]x", "::1", 80, false),
        ("[::1", "::1", 80, false),
        ("::1", "::1", 80, false),
        ("Example.com.:8080", "example.com", 8080, true),
        ("example.com", "example.com", 80, true),
        ("example.com", "example.com", 8080, false),
    ] {
        assert_eq!(super::same_host(named, host, port), same, "{named:?}");
    }
}

#[test]
fn a_plain_request_carries_its_body_and_nothing_after_it() {
    let (listener, port) = an_echo_server();
    let upstream = std::thread::spawn(move || {
        let mut stream = proxys(&listener, b"POST /one");
        let mut got = Vec::new();
        let _ = stream.read_to_end(&mut got);
        let _ = stream.write_all(b"HTTP/1.1 204 No Content\r\n\r\n");
        String::from_utf8(got).expect("text")
    });
    let proxy = Proxy::allowing(vec![exactly(port)], vec![port]).expect("a proxy");
    let mut client = to(&proxy);
    client
        .write_all(
            format!(
                "POST http://127.0.0.1:{port}/one HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\
                 Content-Length: 4\r\n\r\nbodyGET http://127.0.0.1:{port}/two HTTP/1.1\r\n\r\n"
            )
            .as_bytes(),
        )
        .expect("sent");
    let got = upstream.join().expect("the server");
    assert!(got.starts_with("POST /one HTTP/1.1\r\n"), "{got}");
    assert!(got.ends_with("\r\n\r\nbody"), "{got}");
    assert!(!got.contains("/two"), "a second request was carried: {got}");
}

#[test]
fn a_plain_request_with_a_body_of_no_stated_length_is_refused() {
    let proxy = Proxy::allowing(vec![LOOPBACK.to_owned()], vec![80]).expect("a proxy");
    let mut client = to(&proxy);
    let said = status(
        &mut client,
        "POST http://127.0.0.1/ HTTP/1.1\r\nHost: 127.0.0.1\r\nTransfer-Encoding: chunked\r\n\r\n",
    );
    assert_eq!(said, "HTTP/1.1 400 Bad Request");
}

#[test]
fn connections_past_the_limit_are_refused_rather_than_given_a_thread() {
    let proxy = Proxy::limited(
        vec![LOOPBACK.to_owned()],
        vec![443],
        Limits {
            connections: 2,
            idle: Duration::from_secs(60),
            head: Duration::from_secs(30),
            patience: crate::sandbox::timings::Timings::production().patience(),
        },
    )
    .expect("a proxy");
    // Two that hold their connection open, saying nothing.
    let _held = [to(&proxy), to(&proxy)];
    std::thread::sleep(Duration::from_millis(100));
    let mut third = to(&proxy);
    let mut said = String::new();
    BufReader::new(&mut third)
        .read_line(&mut said)
        .expect("an answer");
    assert_eq!(said.trim_end(), "HTTP/1.1 503 Service Unavailable");
}

#[test]
fn a_tunnel_idle_both_ways_is_closed() {
    let (listener, port) = an_echo_server();
    let _server = std::thread::spawn(move || {
        let (stream, _) = listener.accept().expect("a connection");
        std::thread::sleep(Duration::from_secs(5));
        drop(stream);
    });
    let proxy = Proxy::limited(
        vec![exactly(port)],
        vec![port],
        Limits {
            connections: 8,
            idle: Duration::from_millis(300),
            head: Duration::from_secs(30),
            patience: crate::sandbox::timings::Timings::production().patience(),
        },
    )
    .expect("a proxy");
    let mut client = to(&proxy);
    let said = status(
        &mut client,
        &format!("CONNECT 127.0.0.1:{port} HTTP/1.1\r\n\r\n"),
    );
    assert_eq!(said, "HTTP/1.1 200 Connection established");
    let began = std::time::Instant::now();
    let mut buf = [0u8; 1];
    let n = client.read(&mut buf).unwrap_or(0);
    assert_eq!(n, 0, "the tunnel stayed open");
    assert!(
        began.elapsed() < Duration::from_secs(4),
        "{:?}",
        began.elapsed()
    );
}

/// #1341: a host listed with a port is reached on that port, and only there, through the proxy
/// every wrapped chat reaches the network through: a private cluster's API on 6443, say.
#[test]
fn a_host_listed_with_its_port_is_tunnelled_to_on_that_port_alone() {
    let (listener, port) = an_echo_server();
    let echoed = echo_once(listener);
    // The proxy a chat is given, which carries only HTTPS's and HTTP's ports for a host
    // without one.
    let proxy = Proxy::start(vec![format!("{LOOPBACK}:{port}")]).expect("a proxy");
    let mut client = to(&proxy);
    let said = status(
        &mut client,
        &format!("CONNECT 127.0.0.1:{port} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"),
    );
    assert_eq!(said, "HTTP/1.1 200 Connection established");
    client.write_all(b"ping").expect("through the tunnel");
    let mut back = [0u8; 4];
    client.read_exact(&mut back).expect("echoed back");
    assert_eq!(&back, b"ping");
    assert_eq!(echoed.join().expect("the server"), b"ping");
}

#[test]
fn a_host_listed_without_a_port_is_not_reached_on_another_one() {
    let (listener, port) = an_echo_server();
    listener.set_nonblocking(true).expect("nonblocking");
    let proxy = Proxy::start(vec![LOOPBACK.to_owned()]).expect("a proxy");
    let mut client = to(&proxy);
    let said = status(
        &mut client,
        &format!("CONNECT 127.0.0.1:{port} HTTP/1.1\r\n\r\n"),
    );
    assert_eq!(said, "HTTP/1.1 403 Forbidden");
    std::thread::sleep(Duration::from_millis(200));
    assert!(listener.accept().is_err());
}

#[test]
fn a_listed_port_holds_its_host_to_it_and_an_address_matches_as_written() {
    let listed = [
        "10.100.39.145:6443".to_owned(),
        "*.internal.example:8443".to_owned(),
        "[fd00::7]:443".to_owned(),
        "api.example.com".to_owned(),
    ];
    let defaults = [443];
    for (host, port, want) in [
        ("10.100.39.145", 6443, true),
        ("10.100.39.145", 443, false),
        ("10.100.39.14", 6443, false),
        ("a.internal.example", 8443, true),
        ("a.internal.example", 443, false),
        ("internal.example", 8443, false),
        ("fd00::7", 443, true),
        ("fd00:0::7", 443, true),
        ("fd00::7", 8443, false),
        ("api.example.com", 443, true),
        ("api.example.com", 6443, false),
    ] {
        assert_eq!(
            allows_on(&listed, host, port, &defaults),
            want,
            "{host}:{port}"
        );
    }
}

/// Review of #1341, 1: a wildcard never matches an address literal, through the proxy.
#[test]
fn a_wildcard_never_matches_an_address() {
    let listed = ["*.0.0.1".to_owned(), "*.254.169.254".to_owned()];
    assert!(!allows_on(&listed, "127.0.0.1", 443, &[443]));
    assert!(!allows_on(&listed, "169.254.169.254", 80, &[80]));
    assert!(!allows(&["*.0.0.1:8080".to_owned()], "127.0.0.1"));
}

/// Review of #1341, 3: a name is reached only at the addresses a chat may reach, as the
/// resolver answers at this connect, so a name rebound to this machine or a metadata service
/// reaches nothing. A listed address literal is reached as itself.
#[test]
fn a_name_is_reached_only_at_addresses_a_chat_may_reach() {
    let at = |ip: &str| std::net::SocketAddr::new(ip.parse().unwrap(), 443);
    let own: Vec<std::net::IpAddr> = vec!["192.168.1.7".parse().unwrap()];
    let resolver = |answer: Vec<std::net::SocketAddr>| move |_: &str, _: u16| answer.clone();
    let rebound = resolver(vec![
        at("127.0.0.1"),
        at("169.254.169.254"),
        at("192.168.1.7"),
        at("100.100.100.200"),
        at("10.100.39.145"),
    ]);
    assert_eq!(
        reachable("api.internal.example", 443, &rebound, &none(), &own),
        [at("10.100.39.145")]
    );
    let only_loopback = resolver(vec![at("127.0.0.1")]);
    assert_eq!(
        reachable("127.0.0.1.nip.io", 443, &only_loopback, &none(), &own),
        Vec::<std::net::SocketAddr>::new()
    );
    // An address literal the project listed is reached as itself.
    let literal = resolver(vec![at("10.100.39.145")]);
    assert_eq!(
        reachable("10.100.39.145", 443, &literal, &none(), &own),
        [at("10.100.39.145")]
    );
}

/// Review of #1341, round 3: an AAAA answer that carries a refused IPv4 address is dropped.
#[test]
fn an_aaaa_answer_carrying_this_machine_or_metadata_is_dropped() {
    let at = |ip: &str| std::net::SocketAddr::new(ip.parse().unwrap(), 443);
    let answer = vec![
        at("64:ff9b::a9fe:a9fe"),
        at("::7f00:1"),
        at("2002:7f00:1::1"),
        at("fd00::7"),
    ];
    let resolve = move |_: &str, _: u16| answer.clone();
    assert_eq!(
        reachable("api.internal.example", 443, &resolve, &none(), &[]),
        [at("fd00::7")]
    );
}

/// #1683: a refusal heard before anyone can be told (the chat has no number yet, or the
/// project's hooks do not listen) is kept untold, not dropped, and told once someone can be;
/// a refusal told already is never told again.
#[test]
fn a_refusal_nobody_could_be_told_yet_is_told_once_someone_can_be() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let listening = std::sync::Arc::new(AtomicBool::new(false));
    let told: std::sync::Arc<std::sync::Mutex<Vec<String>>> = std::sync::Arc::default();
    let refusals = Refusals::telling_once_heard({
        let (told, listening) = (
            std::sync::Arc::clone(&told),
            std::sync::Arc::clone(&listening),
        );
        std::sync::Arc::new(move |host: &str, port: u16| {
            if !listening.load(Ordering::SeqCst) {
                return false;
            }
            told.lock().unwrap().push(format!("{host}:{port}"));
            true
        })
    });
    refusals.heard("early.example.com", 443);
    refusals.heard("early.example.com", 443);
    assert!(told.lock().unwrap().is_empty());
    refusals.tell_untold();
    assert!(told.lock().unwrap().is_empty(), "still nobody to tell");
    listening.store(true, Ordering::SeqCst);
    refusals.clone().tell_untold();
    refusals.heard("later.example.com", 443);
    refusals.tell_untold();
    assert_eq!(
        *told.lock().unwrap(),
        ["early.example.com:443", "later.example.com:443"],
        "each once, the early one as soon as someone could be told"
    );
    assert_eq!(
        refusals.refused(),
        ["early.example.com:443", "later.example.com:443"]
    );
}

/// What it refused because nothing lists it is its own record, each host and port once, told
/// as it happens; a request it could not read, or whose `Host` names another host, is not.
#[test]
fn a_host_nothing_lists_is_kept_once_and_told_as_the_proxy_refused_it() {
    let told: std::sync::Arc<std::sync::Mutex<Vec<String>>> = std::sync::Arc::default();
    let refusals = Refusals::telling({
        let told = std::sync::Arc::clone(&told);
        std::sync::Arc::new(move |host: &str, port: u16| {
            told.lock().unwrap().push(format!("{host}:{port}"));
        })
    });
    let proxy = Proxy::start_keeping(vec!["example.com".to_owned()], refusals).expect("a proxy");
    for _ in 0..3 {
        let said = status(
            &mut to(&proxy),
            "CONNECT api.cluster.example-k8s.com:6443 HTTP/1.1\r\n\r\n",
        );
        assert_eq!(said, "HTTP/1.1 403 Forbidden");
    }
    // A listed host on a port it is not listed on is refused, and kept, on that port.
    let said = status(&mut to(&proxy), "CONNECT example.com:6443 HTTP/1.1\r\n\r\n");
    assert_eq!(said, "HTTP/1.1 403 Forbidden");
    // Neither of these is a host a grant would let through.
    let said = status(
        &mut to(&proxy),
        "GET http://example.com/ HTTP/1.1\r\nHost: other.example\r\n\r\n",
    );
    assert_eq!(said, "HTTP/1.1 403 Forbidden");
    let said = status(&mut to(&proxy), "NONSENSE\r\n\r\n");
    assert_eq!(said, "HTTP/1.1 400 Bad Request");
    assert_eq!(
        proxy.refusals().refused(),
        vec![
            "api.cluster.example-k8s.com:6443".to_owned(),
            "example.com:6443".to_owned()
        ]
    );
    proxy.settled();
    assert_eq!(*told.lock().unwrap(), proxy.refusals().refused());
}

/// #1353: a refusal is kept and answered at once, whoever is told it: a listener still busy
/// with it (the app's file write and window emit) holds up neither the client's 403 nor the
/// record, and is told it once it is free.
#[test]
fn a_refusal_is_answered_while_whoever_is_told_it_is_still_busy() {
    let (free, busy) = std::sync::mpsc::channel::<()>();
    let busy = std::sync::Mutex::new(busy);
    let told: std::sync::Arc<std::sync::Mutex<Vec<String>>> = std::sync::Arc::default();
    let refusals = Refusals::telling({
        let told = std::sync::Arc::clone(&told);
        std::sync::Arc::new(move |host: &str, port: u16| {
            let _ = busy.lock().unwrap().recv_timeout(Duration::from_secs(15));
            told.lock().unwrap().push(format!("{host}:{port}"));
        })
    });
    let proxy = Proxy::start_keeping(vec!["example.com".to_owned()], refusals).expect("a proxy");
    let started = std::time::Instant::now();
    let said = status(
        &mut to(&proxy),
        "CONNECT slow.example.org:443 HTTP/1.1\r\n\r\n",
    );
    assert_eq!(said, "HTTP/1.1 403 Forbidden");
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "the answer waited on the listener: {:?}",
        started.elapsed()
    );
    assert_eq!(proxy.refusals().refused(), ["slow.example.org:443"]);
    assert!(told.lock().unwrap().is_empty(), "told before it was free");
    free.send(()).expect("the listener");
    proxy.settled();
    assert_eq!(*told.lock().unwrap(), ["slow.example.org:443"]);
}

#[test]
fn a_proxys_record_keeps_a_few_hosts_and_names_an_ipv6_one_in_brackets() {
    let refusals = Refusals::default();
    refusals.heard("::1", 6443);
    refusals.heard("API.example.com", 443);
    refusals.heard("api.example.com", 443);
    for n in 0..100 {
        refusals.heard(&format!("h{n}.example"), 443);
    }
    let refused = refusals.refused();
    assert_eq!(refused.len(), REFUSALS_KEPT);
    assert_eq!(refused[..2], ["[::1]:6443", "API.example.com:443"]);
}

/// #1353: a host refused past the few kept is not kept, but it is counted, once each, so what
/// lists the kept ones can say how many more there were. Its clones count with it.
#[test]
fn a_proxys_record_counts_each_host_past_the_few_it_keeps() {
    let refusals = Refusals::default();
    let clone = refusals.clone();
    for n in 0..REFUSALS_KEPT {
        refusals.heard(&format!("kept{n}.example"), 443);
    }
    assert_eq!(refusals.more(), 0, "none past the kept ones yet");
    for n in 0..5 {
        clone.heard(&format!("more{n}.example"), 443);
    }
    // The same host again, in another case, and a kept one again: neither is one more.
    refusals.heard("MORE0.example", 443);
    refusals.heard("kept0.example", 443);
    // The same name on another port is another host and port.
    refusals.heard("more0.example", 80);
    assert_eq!(refusals.refused().len(), REFUSALS_KEPT);
    assert_eq!(refusals.more(), 6);
    assert_eq!(clone.more(), 6);
}

/// #1353: each host counted past the kept ones is told as the count it brings the record to,
/// so a Notice already up can say "and N more": a host counted already, or a kept one again,
/// tells nothing, and nothing is told before the record is full.
#[test]
fn a_proxys_record_tells_each_new_count_past_the_few_it_keeps() {
    use std::sync::{Arc, Mutex};
    let heard: Arc<Mutex<Vec<usize>>> = Arc::default();
    let refusals = Refusals::default().telling_more({
        let heard = Arc::clone(&heard);
        Arc::new(move |more| heard.lock().unwrap().push(more))
    });
    for n in 0..REFUSALS_KEPT {
        refusals.heard(&format!("kept{n}.example"), 443);
    }
    assert!(
        heard.lock().unwrap().is_empty(),
        "none past the kept ones yet"
    );
    refusals.heard("more0.example", 443);
    refusals.heard("MORE0.example", 443);
    refusals.heard("kept0.example", 443);
    refusals.clone().heard("more1.example", 443);
    assert_eq!(*heard.lock().unwrap(), [1, 2]);
}

/// #1353: what is counted past the kept ones is bounded too: a command that tries a million
/// hosts costs the record no more than a few thousand did.
#[test]
fn a_proxys_count_past_the_kept_hosts_stops_at_its_bound() {
    let refusals = Refusals::default();
    for n in 0..REFUSALS_KEPT + MORE_COUNTED_AT_MOST + 50 {
        refusals.heard(&format!("h{n}.example"), 443);
    }
    assert_eq!(refusals.more(), MORE_COUNTED_AT_MOST);
}

// ---- #1664: a pair of ports per chat, SOCKS5, the local-address check, every connection told -

/// What a test hears from a proxy: each refusal, each local-address refusal, each carried line.
#[derive(Default, Clone)]
struct Heard {
    refused: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    local: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    reached: std::sync::Arc<std::sync::Mutex<Vec<super::Line>>>,
}

impl Heard {
    fn serving(&self, reach: Reach) -> super::Serving {
        let push = |into: &std::sync::Arc<std::sync::Mutex<Vec<String>>>| {
            let into = std::sync::Arc::clone(into);
            std::sync::Arc::new(move |host: &str, port: u16| {
                into.lock().unwrap().push(format!("{host}:{port}"));
            }) as super::Told
        };
        let reached = std::sync::Arc::clone(&self.reached);
        super::Serving {
            refusals: Refusals::telling(push(&self.refused)).telling_local(push(&self.local)),
            reached: Some(std::sync::Arc::new(move |target, by, times| {
                reached
                    .lock()
                    .unwrap()
                    .push((target.map(str::to_owned), by, times));
            })),
            ..super::Serving::of(reach, &crate::sandbox::timings::Timings::production())
        }
    }

    fn refused(&self) -> Vec<String> {
        self.refused.lock().unwrap().clone()
    }

    fn local(&self) -> Vec<String> {
        self.local.lock().unwrap().clone()
    }

    fn reached(&self) -> Vec<super::Line> {
        self.reached.lock().unwrap().clone()
    }
}

fn to_socks(proxy: &Proxy) -> TcpStream {
    let stream = TcpStream::connect(("127.0.0.1", proxy.socks_port())).expect("the SOCKS port");
    stream
        .set_read_timeout(Some(Duration::from_secs(15)))
        .expect("a timeout");
    stream
}

/// A SOCKS5 `CONNECT` to `host` on `port` with no authentication: the reply code.
fn socks_connect(stream: &mut TcpStream, host: &str, port: u16) -> u8 {
    stream.write_all(&[5, 1, 0]).expect("a greeting");
    let mut chosen = [0u8; 2];
    stream.read_exact(&mut chosen).expect("a method");
    assert_eq!(chosen, [5, 0], "no authentication is the method served");
    let mut request = vec![5, 1, 0];
    match host.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V4(ip)) => {
            request.push(1);
            request.extend(ip.octets());
        }
        Ok(std::net::IpAddr::V6(ip)) => {
            request.push(4);
            request.extend(ip.octets());
        }
        Err(_) => {
            request.push(3);
            request.push(u8::try_from(host.len()).expect("a short name"));
            request.extend(host.as_bytes());
        }
    }
    request.extend(port.to_be_bytes());
    stream.write_all(&request).expect("a request");
    let mut reply = [0u8; 10];
    stream.read_exact(&mut reply).expect("a reply");
    assert_eq!(reply[0], 5);
    reply[1]
}

#[test]
fn a_chats_proxy_listens_on_a_pair_of_ports_of_its_own() {
    let proxy = Proxy::start(vec!["example.com".to_owned()]).expect("a proxy");
    assert_ne!(proxy.port(), proxy.socks_port());
    let other = Proxy::start(vec!["example.com".to_owned()]).expect("a proxy");
    let mut ports = [
        proxy.port(),
        proxy.socks_port(),
        other.port(),
        other.socks_port(),
    ];
    ports.sort_unstable();
    ports
        .windows(2)
        .for_each(|pair| assert_ne!(pair[0], pair[1]));
}

#[test]
fn a_socks_connect_to_a_listed_host_is_tunnelled_to() {
    let (listener, port) = an_echo_server();
    let echoed = echo_once(listener);
    let heard = Heard::default();
    let proxy = Proxy::serving(super::Serving {
        tunnel_ports: vec![port],
        ..heard.serving(Reach::of(vec![(exactly(port), By::You)]))
    })
    .expect("a proxy");
    let mut client = to_socks(&proxy);
    assert_eq!(socks_connect(&mut client, LOOPBACK, port), 0);
    client.write_all(b"ping").expect("through the tunnel");
    let mut back = [0u8; 4];
    client.read_exact(&mut back).expect("echoed back");
    assert_eq!(&back, b"ping");
    assert_eq!(echoed.join().expect("the server"), b"ping");
    assert_eq!(heard.reached(), [(Some(exactly(port)), "you", 1)]);
}

#[test]
fn a_socks_connect_to_a_host_nothing_lists_is_refused_with_socks_own_reply() {
    let (listener, port) = an_echo_server();
    listener.set_nonblocking(true).expect("nonblocking");
    let heard = Heard::default();
    let proxy = Proxy::serving(heard.serving(Reach::open(vec!["example.com".to_owned()])))
        .expect("a proxy");
    // Not allowed by the ruleset: SOCKS's own word for it.
    assert_eq!(
        socks_connect(&mut to_socks(&proxy), "unlisted.example.org", 443),
        2
    );
    proxy.settled();
    assert_eq!(heard.refused(), ["unlisted.example.org:443"]);
    assert_eq!(socks_connect(&mut to_socks(&proxy), LOOPBACK, port), 2);
    std::thread::sleep(Duration::from_millis(200));
    assert!(
        listener.accept().is_err(),
        "the proxy connected to a host it refused"
    );
    proxy.settled();
    // Each refused connection is counted for the record too.
    assert_eq!(
        heard.reached(),
        [
            (Some("unlisted.example.org:443".to_owned()), "ask", 1),
            (Some(exactly(port)), "refused", 1),
        ]
    );
}

#[test]
fn a_socks_client_that_asks_anything_but_an_unauthenticated_connect_is_refused() {
    let proxy = Proxy::start(vec!["example.com".to_owned()]).expect("a proxy");
    // Only a username and password offered: no acceptable method.
    let mut client = to_socks(&proxy);
    client.write_all(&[5, 1, 2]).expect("a greeting");
    let mut chosen = [0u8; 2];
    client.read_exact(&mut chosen).expect("a method");
    assert_eq!(chosen, [5, 0xff]);
    // BIND: command not supported.
    let mut client = to_socks(&proxy);
    client.write_all(&[5, 1, 0]).expect("a greeting");
    client.read_exact(&mut chosen).expect("a method");
    client
        .write_all(&[
            5, 2, 0, 3, 11, b'e', b'x', b'a', b'm', b'p', b'l', b'e', b'.', b'c', b'o', b'm', 1,
            187,
        ])
        .expect("a request");
    let mut reply = [0u8; 10];
    client.read_exact(&mut reply).expect("a reply");
    assert_eq!(reply[1], 7);
    // SOCKS4 is not spoken: closed with no reply.
    let mut client = to_socks(&proxy);
    client
        .write_all(&[4, 1, 0, 80, 1, 2, 3, 4, 0])
        .expect("a request");
    let mut buf = [0u8; 1];
    assert_eq!(client.read(&mut buf).unwrap_or(0), 0);
}

/// **Which chat a connection is from is the port it came in on** (#1664): a chat that reaches
/// another chat's proxy is that chat's, decided by that chat's layers, never by anything the
/// connection says, and the first chat hears nothing of it. The sandbox lets no chat reach
/// another chat's ports (`a_chats_profile_reaches_only_its_own_two_ports`); this is what the
/// proxy holds besides.
#[test]
fn a_connection_is_the_chat_whose_port_it_came_in_on_whatever_it_says() {
    let (listener, port) = an_echo_server();
    let echoed = echo_once(listener);
    let (mine, theirs) = (Heard::default(), Heard::default());
    let my_proxy = Proxy::serving(heard_on(
        &mine,
        Reach::open(vec!["example.com".to_owned()]),
        port,
    ))
    .expect("my proxy");
    let their_proxy = Proxy::serving(heard_on(
        &theirs,
        Reach::of(vec![(exactly(port), By::Chat)]),
        port,
    ))
    .expect("their proxy");
    // On my port, naming the other chat's credentials as best a client can: still mine.
    let said = status(
        &mut to(&my_proxy),
        &format!(
            "CONNECT 127.0.0.1:{port} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\
             Proxy-Authorization: Basic dGhlaXJzOg==\r\nX-Purlis-Chat: 2\r\n\r\n"
        ),
    );
    assert_eq!(said, "HTTP/1.1 403 Forbidden");
    my_proxy.settled();
    their_proxy.settled();
    assert_eq!(mine.local(), [exactly(port)]);
    assert!(theirs.local().is_empty() && theirs.refused().is_empty());
    // On theirs, it is theirs, by their layers.
    let mut client = to(&their_proxy);
    let said = status(
        &mut client,
        &format!("CONNECT 127.0.0.1:{port} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"),
    );
    assert_eq!(said, "HTTP/1.1 200 Connection established");
    client.write_all(b"ping").expect("through the tunnel");
    assert_eq!(echoed.join().expect("the server"), b"ping");
    assert_eq!(theirs.reached(), [(Some(exactly(port)), "chat", 1)]);
    assert_eq!(mine.reached(), [(Some(exactly(port)), "refused", 1)]);
}

fn heard_on(heard: &Heard, reach: Reach, port: u16) -> super::Serving {
    super::Serving {
        tunnel_ports: vec![port],
        plain_ports: vec![port],
        ..heard.serving(reach)
    }
}

/// The local-address check (#1664): this machine, link-local and cloud metadata addresses are
/// refused as a Block, listed or not, unless that exact address and port is listed, and never
/// connected to.
#[test]
fn this_machine_and_metadata_are_refused_unless_listed_exactly() {
    let (listener, port) = an_echo_server();
    listener.set_nonblocking(true).expect("nonblocking");
    let heard = Heard::default();
    let proxy = Proxy::serving(heard_on(
        &heard,
        Reach::open(vec![LOOPBACK.to_owned(), "169.254.169.254".to_owned()]),
        port,
    ))
    .expect("a proxy");
    for target in [
        format!("127.0.0.1:{port}"),
        format!("169.254.169.254:{port}"),
    ] {
        let said = status(
            &mut to(&proxy),
            &format!("CONNECT {target} HTTP/1.1\r\n\r\n"),
        );
        assert_eq!(said, "HTTP/1.1 403 Forbidden", "{target}");
    }
    assert_eq!(
        socks_connect(&mut to_socks(&proxy), "169.254.169.254", 80),
        2
    );
    std::thread::sleep(Duration::from_millis(200));
    assert!(listener.accept().is_err(), "the proxy reached this machine");
    proxy.settled();
    assert_eq!(
        heard.local(),
        [
            format!("127.0.0.1:{port}"),
            format!("169.254.169.254:{port}"),
            "169.254.169.254:80".to_owned()
        ]
    );
    assert!(
        heard.refused().is_empty(),
        "never offered as a host to allow"
    );
}

/// A name that resolves only to this machine is refused as a local address, listed or not.
#[test]
fn a_name_resolving_to_this_machine_is_refused() {
    let (listener, port) = an_echo_server();
    listener.set_nonblocking(true).expect("nonblocking");
    let heard = Heard::default();
    let proxy = Proxy::serving(heard_on(
        &heard,
        Reach::open(vec!["localhost".to_owned()]),
        port,
    ))
    .expect("a proxy");
    let said = status(
        &mut to(&proxy),
        &format!("CONNECT localhost:{port} HTTP/1.1\r\n\r\n"),
    );
    assert_eq!(said, "HTTP/1.1 403 Forbidden");
    assert_eq!(socks_connect(&mut to_socks(&proxy), "localhost", port), 2);
    std::thread::sleep(Duration::from_millis(200));
    assert!(listener.accept().is_err(), "the proxy reached this machine");
    proxy.settled();
    assert_eq!(heard.local(), [format!("localhost:{port}")]);
}

/// The local-address check on what a name resolves to, without a resolver: the exact address
/// and port listed is let through, nothing else of this machine is.
#[test]
fn a_resolved_local_address_is_reached_only_where_listed_exactly() {
    let at = |ip: &str, port: u16| std::net::SocketAddr::new(ip.parse().unwrap(), port);
    let own: Vec<std::net::IpAddr> = vec!["192.168.1.7".parse().unwrap()];
    let answer = vec![at("127.0.0.1", 5432), at("192.168.1.7", 5432)];
    let resolve = move |_: &str, _: u16| answer.clone();
    let listed = Reach::of(vec![("127.0.0.1:5432".to_owned(), By::You)]);
    assert_eq!(
        reachable("db.internal.example", 5432, &resolve, &listed, &own),
        [at("127.0.0.1", 5432)]
    );
    assert!(reachable("db.internal.example", 5432, &resolve, &none(), &own).is_empty());
}

/// A listed name pointed at this machine, a link-local address or a metadata service, in any
/// spelling an IPv6 answer can carry one, reaches nothing; a public address beside it is kept.
#[test]
fn a_listed_name_resolving_to_any_spelling_of_a_local_address_reaches_nothing() {
    let at = |ip: &str, port: u16| std::net::SocketAddr::new(ip.parse().unwrap(), port);
    let own: Vec<std::net::IpAddr> = vec!["2001:db8::7".parse().unwrap()];
    let listed = Reach::open(vec!["rebound.example.com".to_owned()]);
    for local in [
        "127.0.0.1",
        "0.0.0.0",
        "169.254.169.254",
        "::1",
        "::",
        "fe80::1",
        "fd00:ec2::254",
        "::ffff:127.0.0.1",
        "::ffff:169.254.169.254",
        "64:ff9b::a9fe:a9fe",
        "2002:7f00:1::1",
        "2001:db8::7",
    ] {
        let answer = vec![at(local, 443)];
        let resolve = move |_: &str, _: u16| answer.clone();
        assert!(
            reachable("rebound.example.com", 443, &resolve, &listed, &own).is_empty(),
            "{local}"
        );
    }
    let answer = vec![at("::1", 443), at("2001:db8::8", 443)];
    let resolve = move |_: &str, _: u16| answer.clone();
    assert_eq!(
        reachable("rebound.example.com", 443, &resolve, &listed, &own),
        [at("2001:db8::8", 443)]
    );
}

#[test]
fn both_ports_stop_listening_when_the_chat_ends() {
    let proxy = Proxy::start(vec!["example.com".to_owned()]).expect("a proxy");
    let (http, socks) = (proxy.port(), proxy.socks_port());
    drop(proxy);
    // Each listener closes on its own thread once it has seen the stop, not before `drop`
    // returns, and it carries nothing in between (it breaks on its first accept after the stop).
    // So "stops listening" is a connection refused soon, waited for until it is rather than a
    // fixed sleep a loaded runner outlasts; a listener that never closes fails at the deadline.
    for (name, port) in [("http", http), ("socks", socks)] {
        let until = std::time::Instant::now() + Duration::from_secs(10);
        let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
        while TcpStream::connect_timeout(&addr, Duration::from_secs(1)).is_ok() {
            assert!(
                std::time::Instant::now() < until,
                "the {name} port still listens 10 s after the chat ended"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

/// The connection limit is the chat's, over both its ports together.
#[test]
fn the_connection_limit_counts_both_ports_together() {
    let proxy = Proxy::limited(
        vec!["example.com".to_owned()],
        vec![443],
        Limits {
            connections: 2,
            idle: Duration::from_secs(60),
            head: Duration::from_secs(30),
            patience: crate::sandbox::timings::Timings::production().patience(),
        },
    )
    .expect("a proxy");
    let _held = [to(&proxy), to_socks(&proxy)];
    std::thread::sleep(Duration::from_millis(100));
    let mut third = to_socks(&proxy);
    third.write_all(&[5, 1, 0]).ok();
    let mut chosen = [0u8; 2];
    third.read_exact(&mut chosen).expect("an answer");
    assert_eq!(chosen, [5, 0xff]);
}

#[test]
fn every_connection_carried_is_told_once_a_window_with_how_many() {
    use super::{TALLY_HOSTS, Tally};
    let start = std::time::Instant::now();
    let mut tally = Tally::new(&crate::sandbox::timings::Timings::production());
    let a = "registry.npmjs.org:443";
    assert_eq!(
        tally.heard(a, "open", start),
        [(Some(a.to_owned()), "open", 1)]
    );
    for n in 1..=4 {
        assert!(
            tally
                .heard(a, "open", start + Duration::from_secs(n))
                .is_empty()
        );
    }
    // A window on: the four held back are told, with the one now.
    let later = start
        + crate::sandbox::timings::Timings::production().tally_window()
        + Duration::from_secs(1);
    assert_eq!(
        tally.heard(a, "open", later),
        [
            (Some(a.to_owned()), "open", 4),
            (Some(a.to_owned()), "open", 1)
        ]
    );
    assert!(tally.heard(a, "open", later).is_empty());
    // Past what one tally tells apart, connections are counted together, per layer.
    let mut many = Tally::new(&crate::sandbox::timings::Timings::production());
    for n in 0..TALLY_HOSTS {
        assert_eq!(
            many.heard(&format!("h{n}.example:443"), "you", start).len(),
            1
        );
    }
    assert!(many.heard("past.example:443", "you", start).is_empty());
    assert!(many.heard("past2.example:443", "you", start).is_empty());
    let ended = many.ended();
    assert_eq!(ended, [(None, "you", 2)]);
    assert_eq!(tally.ended(), [(Some(a.to_owned()), "open", 1)]);
}

/// #1699: what a burst left untold is told once its window has passed, with nothing heard
/// since, so the record's line is timed at the window's end, not at the next connection.
#[test]
fn a_bursts_count_is_told_once_its_window_passes_with_no_connection_since() {
    use super::Tally;
    let start = std::time::Instant::now();
    let mut tally = Tally::new(&crate::sandbox::timings::Timings::production());
    let a = "registry.npmjs.org:443";
    tally.heard(a, "open", start);
    tally.heard(a, "open", start);
    tally.heard(a, "open", start);
    assert!(
        tally
            .due(start + crate::sandbox::timings::Timings::production().tally_window() / 2)
            .is_empty(),
        "its window runs"
    );
    assert_eq!(
        tally.due(start + crate::sandbox::timings::Timings::production().tally_window()),
        [(Some(a.to_owned()), "open", 2)]
    );
    assert!(
        tally
            .due(start + crate::sandbox::timings::Timings::production().tally_window())
            .is_empty(),
        "told once"
    );
    assert!(tally.ended().is_empty());
    // Told again at once, as a host it let go of.
    assert_eq!(
        tally.heard(
            a,
            "open",
            start + crate::sandbox::timings::Timings::production().tally_window()
        ),
        [(Some(a.to_owned()), "open", 1)]
    );
}

/// A chat's Seatbelt profile lets it connect to its own proxy's two ports and nowhere else on
/// the network, so no chat reaches another chat's ports (#1664).
#[test]
fn a_chats_profile_reaches_only_its_own_two_ports() {
    let dir = tempfile::tempdir().expect("a dir");
    let (cwd, tmp) = (dir.path().join("chat"), dir.path().join("tmp"));
    std::fs::create_dir_all(&cwd).expect("cwd");
    std::fs::create_dir_all(&tmp).expect("tmp");
    let profile = crate::sandbox::seatbelt::profile(
        &[],
        &crate::sandbox::seatbelt::Own::default(),
        &cwd,
        &tmp,
        &[4040, 4041],
        None,
    )
    .expect("a profile");
    let outbound: Vec<&str> = profile
        .lines()
        .filter(|line| line.contains("network-outbound") && line.contains("remote ip"))
        .collect();
    assert_eq!(
        outbound,
        [
            "(allow network-outbound (remote ip \"localhost:4040\"))",
            "(allow network-outbound (remote ip \"localhost:4041\"))",
        ]
    );
    assert!(!profile.contains("localhost:*"));
}

// ---- the live ask (#1666): held while the person is asked --------------------------------------

/// A proxy whose asks hold for `hold`, and the board the window answers on. `.invalid` never
/// resolves (RFC 2606), so a held connection that is let on is answered 502 by the proxy trying
/// it, and one that is refused 403 without a try: which of the two says what the hold decided.
fn asking(hold: Duration) -> (Proxy, std::sync::Arc<crate::sandbox::asks::Asks>, Heard) {
    let heard = Heard::default();
    let asks = std::sync::Arc::new(crate::sandbox::asks::Asks::timed(
        std::sync::Arc::new(|_| {}),
        hold,
        Duration::from_millis(20),
    ));
    let proxy = Proxy::serving(super::Serving {
        asks: Some(std::sync::Arc::clone(&asks)),
        ..heard.serving(none())
    })
    .expect("a proxy");
    (proxy, asks, heard)
}

fn until_held(asks: &crate::sandbox::asks::Asks) {
    for _ in 0..1000 {
        if asks.holding() == 1 {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the connection was never held");
}

/// **A board scaled ×0.5 asks after its group and blocks after its hold, through a real proxy**
/// (T1.1-01): the ask is told no sooner than the group, the timeout no sooner than the hold, in
/// that order, and the client is refused after both. The wall clock is bounded below only; the
/// waits are bounded above by production's, so a board still holding at production fails.
#[test]
fn a_scaled_board_asks_after_group_and_blocks_after_hold() {
    use crate::sandbox::asks::{Asks, Heard as Said};
    use crate::sandbox::timings::Timings;

    let timings = Timings::scaled(0.5);
    let production = Timings::production();
    let (said, events) = std::sync::mpsc::channel::<(Instant, Said)>();
    let said = std::sync::Mutex::new(said);
    let asks = std::sync::Arc::new(Asks::new(
        std::sync::Arc::new(move |heard| {
            let _ = said.lock().unwrap().send((Instant::now(), heard));
        }),
        &timings,
    ));
    let proxy = Proxy::serving(super::Serving {
        asks: Some(std::sync::Arc::clone(&asks)),
        ..super::Serving::of(none(), &timings)
    })
    .expect("a proxy");

    let began = Instant::now();
    let mut client = TcpStream::connect(("127.0.0.1", proxy.port())).expect("the proxy");
    client
        .set_read_timeout(Some(production.hold() * 2))
        .expect("a timeout");
    let answered = std::thread::spawn(move || {
        let said = status(
            &mut client,
            "CONNECT held.invalid:443 HTTP/1.1\r\nHost: held.invalid:443\r\n\r\n",
        );
        (Instant::now(), said)
    });

    let (asked_at, asked) = events
        .recv_timeout(production.group() * 5)
        .expect("asked within a few groups");
    assert_eq!(asked, Said::Asked(vec!["held.invalid:443".to_owned()]));
    assert!(
        asked_at - began >= timings.group(),
        "asked after the scaled group ({:?}), at {:?}",
        timings.group(),
        asked_at - began
    );
    let (timed_out_at, timed_out) = events
        .recv_timeout(production.hold() - (asked_at - began))
        .expect("timed out before production's hold");
    assert_eq!(timed_out, Said::TimedOut("held.invalid:443".to_owned()));
    assert!(
        timed_out_at - began >= timings.hold(),
        "timed out after the scaled hold ({:?}), at {:?}",
        timings.hold(),
        timed_out_at - began
    );
    let (refused_at, refused) = answered.join().expect("answered");
    assert_eq!(refused, "HTTP/1.1 403 Forbidden");
    assert!(
        asked_at <= timed_out_at && timed_out_at <= refused_at,
        "in that order"
    );
}

#[test]
fn a_held_tunnel_goes_on_the_moment_its_host_is_allowed() {
    let (proxy, asks, heard) = asking(Duration::from_secs(30));
    let mut client = to(&proxy);
    let answered = std::thread::spawn(move || {
        status(
            &mut client,
            "CONNECT held.invalid:443 HTTP/1.1\r\nHost: held.invalid:443\r\n\r\n",
        )
    });
    until_held(&asks);
    asks.allow(
        &crate::sandbox::hosts::Host::parse("held.invalid").unwrap(),
        By::You,
    );
    // Carried: the proxy tried the host, which never resolves.
    assert_eq!(answered.join().unwrap(), "HTTP/1.1 502 Bad Gateway");
    assert!(heard.refused().is_empty(), "no Block for a host let on");
}

#[test]
fn a_held_socks_connect_goes_on_the_moment_its_host_is_allowed() {
    let (proxy, asks, _) = asking(Duration::from_secs(30));
    let mut client = to_socks(&proxy);
    let answered = std::thread::spawn(move || socks_connect(&mut client, "held.invalid", 443));
    until_held(&asks);
    asks.allow(
        &crate::sandbox::hosts::Host::parse("held.invalid").unwrap(),
        By::Chat,
    );
    // Host unreachable: carried, and tried.
    assert_eq!(answered.join().unwrap(), 4);
}

#[test]
fn a_held_connection_nobody_answers_is_refused_recorded_and_told_to_retry_later() {
    let (proxy, asks, heard) = asking(Duration::from_millis(300));
    let mut client = to(&proxy);
    let said = status(
        &mut client,
        "CONNECT held.invalid:443 HTTP/1.1\r\nHost: held.invalid:443\r\n\r\n",
    );
    assert_eq!(said, "HTTP/1.1 403 Forbidden");
    proxy.settled();
    // In the record's tally, as an ask refused; no second Block: the ask's Notice is up.
    assert!(
        heard
            .reached
            .lock()
            .unwrap()
            .iter()
            .any(|(target, by, _)| target.as_deref() == Some("held.invalid:443") && *by == "ask"),
    );
    assert!(heard.refused().is_empty());
    let retry = asks.allow(
        &crate::sandbox::hosts::Host::parse("held.invalid").unwrap(),
        By::You,
    );
    assert_eq!(retry, vec!["held.invalid:443".to_owned()]);
}

/// Keep blocked after an Allow of the same host refuses it again, through both the HTTP and the
/// SOCKS proxy: the later answer wins.
#[test]
fn keep_blocked_after_an_allow_refuses_the_host_through_both_proxies() {
    let (proxy, asks, _) = asking(Duration::from_millis(300));
    let held = crate::sandbox::hosts::Host::parse("held.invalid").unwrap();
    asks.allow(&held, By::Chat);
    // Carried: the proxy tried the host, which never resolves.
    assert_eq!(socks_connect(&mut to_socks(&proxy), "held.invalid", 443), 4);

    asks.keep_blocked(&held);

    let said = status(
        &mut to(&proxy),
        "CONNECT held.invalid:443 HTTP/1.1\r\nHost: held.invalid:443\r\n\r\n",
    );
    assert_eq!(said, "HTTP/1.1 403 Forbidden");
    assert_eq!(socks_connect(&mut to_socks(&proxy), "held.invalid", 443), 2);
}

#[test]
fn without_a_board_an_ask_is_refused_at_once_as_before() {
    let heard = Heard::default();
    let proxy = Proxy::serving(heard.serving(none())).expect("a proxy");
    let mut client = to(&proxy);
    let said = status(
        &mut client,
        "CONNECT held.invalid:443 HTTP/1.1\r\nHost: held.invalid:443\r\n\r\n",
    );
    assert_eq!(said, "HTTP/1.1 403 Forbidden");
    proxy.settled();
    assert_eq!(heard.refused(), vec!["held.invalid:443".to_owned()]);
}

/// A chat's proxy as the app arms it (#1666, #1709): nothing listed when the chat started, and
/// a board that holds an ask for `hold` and lets on at once a host the project's files allow
/// already ([`crate::sandbox::grant::allowed_already`], read from disk at each connection). The board
/// tells what it asks into the list answered.
fn armed_in(
    root: &std::path::Path,
    hold: Duration,
) -> (
    Proxy,
    std::sync::Arc<crate::sandbox::asks::Asks>,
    Heard,
    std::sync::Arc<std::sync::Mutex<Vec<crate::sandbox::asks::Heard>>>,
) {
    let heard = Heard::default();
    let told = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let tell = {
        let told = std::sync::Arc::clone(&told);
        std::sync::Arc::new(move |said| told.lock().unwrap().push(said))
    };
    let root = root.to_path_buf();
    let asks = std::sync::Arc::new(
        crate::sandbox::asks::Asks::timed(tell, hold, Duration::from_millis(20)).knowing(
            std::sync::Arc::new(move |host| {
                crate::sandbox::grant::allowed_already(&root, host).map(By::from)
            }),
        ),
    );
    let proxy = Proxy::serving(super::Serving {
        asks: Some(std::sync::Arc::clone(&asks)),
        ..heard.serving(none())
    })
    .expect("a proxy");
    (proxy, asks, heard, told)
}

/// #1709: a host the project's hosts files allow already, written there after the chat
/// started, offers no Allow and its connection is let on at once: the project's own host
/// (its committed file) and one of yours (this machine's file, confirmed in Settings). A host
/// neither lists is still asked about, so the board was live. Writes a manifest and this
/// machine's file, so it first runs on CI.
#[test]
fn a_host_the_projects_hosts_files_allow_already_is_let_on_at_once_and_never_asked_about() {
    let root = tempfile::tempdir().expect("a project");
    let (proxy, asks, heard, told) = armed_in(root.path(), Duration::from_millis(600));
    // Allowed since the chat started, in the project's two hosts files.
    std::fs::write(
        root.path().join(crate::plane::MANIFEST),
        "[sandbox]\nmode = \"on\"\negress = []\nhosts = [\"team.invalid\"]\n",
    )
    .expect("the project's file");
    std::fs::write(
        crate::names::local_settings(root.path()),
        "[sandbox]\nhosts = [\"mine.invalid\"]\n",
    )
    .expect("this machine's file");
    crate::sandbox::local::confirm_host(root.path(), "mine.invalid").expect("confirmed");

    for host in ["team.invalid", "mine.invalid"] {
        let started = std::time::Instant::now();
        let said = status(
            &mut to(&proxy),
            &format!("CONNECT {host}:443 HTTP/1.1\r\nHost: {host}:443\r\n\r\n"),
        );
        // Carried: the proxy tried the host, which never resolves. Never held its ask's time.
        assert_eq!(said, "HTTP/1.1 502 Bad Gateway", "{host}");
        assert!(
            started.elapsed() < Duration::from_millis(600),
            "{host} was held: {:?}",
            started.elapsed()
        );
    }
    assert_eq!(asks.holding(), 0);
    assert!(told.lock().unwrap().is_empty(), "an Allow was offered");
    assert!(heard.refused().is_empty(), "no Block for a host let on");
    // Carried from now on at the scope that holds each: yours, and everyone's in the project.
    assert_eq!(asks.allows("mine.invalid", 443, &[443]), Some(By::You));
    assert_eq!(asks.allows("team.invalid", 443, &[443]), Some(By::Project));

    // A host neither file lists is held and asked about, as before.
    let said = status(
        &mut to(&proxy),
        "CONNECT other.invalid:443 HTTP/1.1\r\nHost: other.invalid:443\r\n\r\n",
    );
    assert_eq!(said, "HTTP/1.1 403 Forbidden");
    assert!(
        told.lock()
            .unwrap()
            .contains(&crate::sandbox::asks::Heard::Asked(vec![
                "other.invalid:443".to_owned()
            ])),
        "{:?}",
        told.lock().unwrap()
    );
}

/// Keep blocked holds for this chat even for a host the project's hosts list names, through
/// both the HTTP and the SOCKS proxy: the later answer wins. Writes a manifest, so it first runs
/// on CI.
#[test]
fn keep_blocked_holds_for_the_chat_even_for_a_host_the_projects_hosts_list_names() {
    let root = tempfile::tempdir().expect("a project");
    let (proxy, asks, _heard, _told) = armed_in(root.path(), Duration::from_millis(300));
    std::fs::write(
        root.path().join(crate::plane::MANIFEST),
        "[sandbox]\nmode = \"on\"\negress = []\nhosts = [\"team.invalid\"]\n",
    )
    .expect("the project's file");

    asks.keep_blocked(&crate::sandbox::hosts::Host::parse("team.invalid").unwrap());

    let said = status(
        &mut to(&proxy),
        "CONNECT team.invalid:443 HTTP/1.1\r\nHost: team.invalid:443\r\n\r\n",
    );
    assert_eq!(said, "HTTP/1.1 403 Forbidden");
    assert_eq!(socks_connect(&mut to_socks(&proxy), "team.invalid", 443), 2);
    assert_eq!(asks.allows("team.invalid", 443, &[443]), None);
}

// ---- qw384b: a service on this Mac by name, for a client that never proxies this machine -----

/// A Claude Code chat's proxy holding `port` for the chat, as its start compiles it.
fn holding(heard: &Heard, port: u16) -> Proxy {
    Proxy::serving(super::Serving {
        any_port: true,
        ..heard.serving(Reach::of(
            crate::sandbox::localport::reach_entries(port)
                .into_iter()
                .map(|entry| (entry, By::Chat))
                .collect(),
        ))
    })
    .expect("a proxy")
}

#[test]
fn this_mac_by_name_is_tunnelled_to_a_granted_port_and_each_connection_recorded() {
    let (listener, port) = an_echo_server();
    let echoed = echo_once(listener);
    let heard = Heard::default();
    let proxy = holding(&heard, port);
    let mut client = to(&proxy);
    let name = format!("{}:{port}", crate::sandbox::localport::THIS_MAC);
    let said = status(
        &mut client,
        &format!("CONNECT {name} HTTP/1.1\r\nHost: {name}\r\n\r\n"),
    );
    assert_eq!(said, "HTTP/1.1 200 Connection established");
    client.write_all(b"ping").expect("through the tunnel");
    let mut back = [0u8; 4];
    client.read_exact(&mut back).expect("echoed back");
    assert_eq!(&back, b"ping");
    assert_eq!(echoed.join().expect("the server"), b"ping");
    drop(client);
    drop(proxy);
    // Recorded by the name it was reached by, and the layer that granted it.
    assert_eq!(heard.reached(), [(Some(name), "chat", 1)]);
}

#[test]
fn this_mac_by_name_is_refused_on_a_port_not_granted_and_once_withdrawn() {
    let (listener, port) = an_echo_server();
    listener.set_nonblocking(true).expect("nonblocking");
    let heard = Heard::default();
    let proxy = holding(&heard, port);
    let other = format!(
        "{}:{}",
        crate::sandbox::localport::THIS_MAC,
        port.wrapping_add(1).max(1)
    );
    assert_eq!(
        status(
            &mut to(&proxy),
            &format!("CONNECT {other} HTTP/1.1\r\n\r\n")
        ),
        "HTTP/1.1 403 Forbidden"
    );
    proxy.withdraw_port(port);
    let name = format!("{}:{port}", crate::sandbox::localport::THIS_MAC);
    assert_eq!(
        status(&mut to(&proxy), &format!("CONNECT {name} HTTP/1.1\r\n\r\n")),
        "HTTP/1.1 403 Forbidden"
    );
    assert_eq!(
        status(
            &mut to(&proxy),
            &format!("CONNECT {LOOPBACK}:{port} HTTP/1.1\r\n\r\n")
        ),
        "HTTP/1.1 403 Forbidden"
    );
    std::thread::sleep(Duration::from_millis(200));
    assert!(listener.accept().is_err(), "a withdrawn port was reached");
    proxy.settled();
    // Refused as this machine: a Block of a service on this Mac, never a host's ask.
    assert!(heard.local().contains(&name), "{:?}", heard.local());
    assert!(heard.refused().is_empty(), "{:?}", heard.refused());
}

/// #2097 review: a name of this Mac is pinned at connect to this machine's loopback on the port
/// the chat holds, and never looked up, so no second lookup can send it anywhere else; any
/// other name is looked up at connect, as before, and held to the local-address check.
#[test]
fn a_name_of_this_mac_is_pinned_to_loopback_at_connect_and_never_looked_up() {
    let reach = Reach::of(
        crate::sandbox::localport::reach_entries(6443)
            .into_iter()
            .map(|entry| (entry, By::Chat))
            .collect(),
    );
    let asked = std::cell::Cell::new(0);
    // Loopback first, a public address after: what a name rebound between two lookups answers.
    let rebinding = |_: &str, port: u16| {
        asked.set(asked.get() + 1);
        if asked.get() == 1 {
            vec![SocketAddr::from(([127, 0, 0, 1], port))]
        } else {
            vec![SocketAddr::from(([203, 0, 113, 5], port))]
        }
    };
    for name in crate::sandbox::localport::NAMES_OF_THIS_MAC {
        assert_eq!(
            super::addresses(name, 6443, &reach, &[], &rebinding),
            [SocketAddr::from(([127, 0, 0, 1], 6443))],
            "{name}"
        );
    }
    assert_eq!(asked.get(), 0, "a name of this Mac was looked up");
    // Any other name is looked up at connect, and only its addresses a chat may reach are kept.
    asked.set(1);
    assert_eq!(
        super::addresses("evil.example", 6443, &reach, &[], &rebinding),
        [SocketAddr::from(([203, 0, 113, 5], 6443))]
    );
    asked.set(0);
    assert_eq!(
        super::addresses("evil.example", 6443, &Reach::default(), &[], &rebinding),
        Vec::<SocketAddr>::new()
    );
}

/// A chat planned on another machine (#2445): its runner's policy decides every internal
/// address it reaches, at every connect, whatever its reach lists.
#[test]
fn an_internal_address_the_runners_policy_does_not_list_is_never_connected_to() {
    let held = super::connect_held(
        "10.255.255.1",
        443,
        &Reach::anything(),
        &[],
        &|at| crate::sandbox::internal::Internal::default().carries("10.255.255.1", at, Some(&[])),
        crate::sandbox::timings::Timings::production().patience(),
    );

    assert!(matches!(held, super::Connected::OnlyLocal));
}

#[test]
fn a_proxy_for_a_chat_planned_on_another_machine_refuses_an_internal_address() {
    let heard = Heard::default();
    let proxy = Proxy::serving(super::Serving {
        internal: Some(crate::sandbox::internal::Internal::default()),
        ..heard.serving(Reach::anything())
    })
    .expect("a proxy");

    let said = status(&mut to(&proxy), "CONNECT 10.255.255.1:443 HTTP/1.1\r\n\r\n");

    assert_eq!(said, "HTTP/1.1 403 Forbidden");
    assert_eq!(socks_connect(&mut to_socks(&proxy), "10.255.255.1", 443), 2);
    proxy.settled();
    assert_eq!(heard.local(), ["10.255.255.1:443"], "told once");
}

/// A proxy for a chat planned on another machine, whose plan left out the services on
/// `left_out` of this machine (#2510), on an echo server's port, and its board.
fn leaving_out(
    left_out: Vec<u16>,
    port: u16,
) -> (Proxy, std::sync::Arc<crate::sandbox::asks::Asks>, Heard) {
    let heard = Heard::default();
    let asks = std::sync::Arc::new(crate::sandbox::asks::Asks::timed(
        std::sync::Arc::new(|_| {}),
        Duration::from_secs(30),
        Duration::from_millis(20),
    ));
    let proxy = Proxy::serving(super::Serving {
        asks: Some(std::sync::Arc::clone(&asks)),
        left_out,
        ..heard_on(&heard, none(), port)
    })
    .expect("a proxy");
    (proxy, asks, heard)
}

/// A tunnel to `localhost` on `port` through `proxy`, answered on a thread of its own, and the
/// client it was asked on.
fn tunnel_to_localhost(proxy: &Proxy, port: u16) -> (TcpStream, std::thread::JoinHandle<String>) {
    let client = to(proxy);
    let mut asking = client.try_clone().expect("a clone");
    let answered = std::thread::spawn(move || {
        status(
            &mut asking,
            &format!("CONNECT localhost:{port} HTTP/1.1\r\nHost: localhost:{port}\r\n\r\n"),
        )
    });
    (client, answered)
}

/// #2510: a service of this machine left out of a chat's plan is held and asked about, by its
/// loopback address whichever name the chat used, and reached the moment it is allowed.
#[test]
fn a_service_left_out_is_held_and_reached_once_it_is_allowed() {
    let (listener, port) = an_echo_server();
    let echoed = echo_once(listener);
    let (proxy, asks, heard) = leaving_out(vec![port], port);
    let (mut client, answered) = tunnel_to_localhost(&proxy, port);
    until_held(&asks);
    assert_eq!(
        asks.asked(),
        [exactly(port)],
        "asked by its loopback address"
    );

    asks.allow_left_out(port);

    assert_eq!(
        answered.join().unwrap(),
        "HTTP/1.1 200 Connection established"
    );
    client.write_all(b"ping").expect("through the tunnel");
    assert_eq!(echoed.join().expect("the server"), b"ping");
    assert!(heard.local().is_empty(), "no Block for a service let on");
}

/// #2510: the person's no to a service left out ends its hold at once, and it is not reached.
#[test]
fn a_service_left_out_kept_blocked_is_refused_at_once() {
    let (listener, port) = an_echo_server();
    listener.set_nonblocking(true).expect("nonblocking");
    let (proxy, asks, _) = leaving_out(vec![port], port);
    let (_client, answered) = tunnel_to_localhost(&proxy, port);
    until_held(&asks);

    asks.keep_left_out_blocked(port);

    assert_eq!(answered.join().unwrap(), "HTTP/1.1 403 Forbidden");
    std::thread::sleep(Duration::from_millis(200));
    assert!(listener.accept().is_err(), "the proxy reached this machine");
}

/// #2510: a port of this machine the chat's plan did not leave out is refused at once as this
/// machine, never asked about.
#[test]
fn a_port_of_this_machine_not_left_out_is_refused_at_once_and_never_asked_about() {
    let (listener, port) = an_echo_server();
    listener.set_nonblocking(true).expect("nonblocking");
    let (proxy, asks, heard) = leaving_out(vec![port.wrapping_add(1).max(1)], port);

    let said = status(
        &mut to(&proxy),
        &format!("CONNECT 127.0.0.1:{port} HTTP/1.1\r\n\r\n"),
    );

    assert_eq!(said, "HTTP/1.1 403 Forbidden");
    assert!(asks.asked().is_empty(), "never asked about");
    std::thread::sleep(Duration::from_millis(200));
    assert!(listener.accept().is_err(), "the proxy reached this machine");
    proxy.settled();
    assert_eq!(heard.local(), [exactly(port)]);
}

/// #2510: a service left out is refused at once, not asked about, where the proxy asks nobody.
#[test]
fn a_service_left_out_is_refused_where_the_proxy_asks_nobody() {
    let (listener, port) = an_echo_server();
    listener.set_nonblocking(true).expect("nonblocking");
    let heard = Heard::default();
    let proxy = Proxy::serving(super::Serving {
        left_out: vec![port],
        ..heard_on(&heard, none(), port)
    })
    .expect("a proxy");

    let said = status(
        &mut to(&proxy),
        &format!("CONNECT 127.0.0.1:{port} HTTP/1.1\r\n\r\n"),
    );

    assert_eq!(said, "HTTP/1.1 403 Forbidden");
    std::thread::sleep(Duration::from_millis(200));
    assert!(listener.accept().is_err(), "the proxy reached this machine");
}

/// R-290 (Q154, Q240): a held connection nobody answered is a block from then on, so the chat
/// is told it is one and that running the command again asks again, never that an ask stays
/// with the person. The host is named whole, then `: `, as the post-tool detector reads it.
#[test]
fn a_timed_out_hold_tells_the_chat_it_is_a_block_and_a_retry_asks_again() {
    let said = super::held_said("api.example.com", 443, super::GaveUp::TimedOut);
    assert_eq!(
        said,
        "purlis's sandbox does not allow api.example.com:443: nobody answered in time; this \
         is now a block. Run the command again to ask again."
    );
}

/// The host and port `head` names, as the proxy reads it before judging it: `None` for a `400`.
fn read_as(head: &str) -> Option<(String, u16)> {
    super::Request::parse(head).map(|request| (request.host, request.port))
}

#[test]
fn a_host_no_url_client_sends_is_refused_before_it_is_judged() {
    // Found by the differential fuzz target (T1.1-47): each was read as a host no URL parser
    // reads, so `*.github.com` matched a name curl and Node would never have asked for. The
    // name dialled is the one judged, so none reached another host, but none is a host either.
    for head in [
        "CONNECT 1.2.3.4\t.github.com:443 HTTP/1.1\r\n\r\n",
        "CONNECT evil.test\0.github.com:443 HTTP/1.1\r\n\r\n",
        "CONNECT evil.test@x.example.com:443 HTTP/1.1\r\n\r\n",
        "CONNECT evil.test%2f.github.com:443 HTTP/1.1\r\n\r\n",
        "CONNECT ::1:443 HTTP/1.1\r\n\r\n",
        "CONNECT [evil.test]:443 HTTP/1.1\r\n\r\n",
        "GET http://evil.test?.github.com/ HTTP/1.1\r\nHost: evil.test?.github.com\r\n\r\n",
        "GET http://evil.test#.github.com/ HTTP/1.1\r\nHost: evil.test#.github.com\r\n\r\n",
        "GET http://evil.test\\.github.com/ HTTP/1.1\r\nHost: evil.test\\.github.com\r\n\r\n",
        "GET http://[evil.test]/ HTTP/1.1\r\nHost: [evil.test]\r\n\r\n",
        // An empty label: `a..` was judged as one site and written back as another
        // (`fuzz_browser_reach_request_head`).
        "CONNECT a.github.com..:443 HTTP/1.1\r\n\r\n",
        "CONNECT a..github.com:443 HTTP/1.1\r\n\r\n",
        "CONNECT .github.com:443 HTTP/1.1\r\n\r\n",
        // Port 0, which no site is on (`fuzz_browser_reach_request_head`).
        "CONNECT github.com:0 HTTP/1.1\r\n\r\n",
        "GET http://example.com:0/ HTTP/1.1\r\nHost: example.com:0\r\n\r\n",
    ] {
        assert_eq!(read_as(head), None, "{head:?}");
    }
}

#[test]
fn a_host_that_ends_in_a_number_is_refused_unless_it_is_an_ipv4_address() {
    // `0x7f.1` and `2130706433` are 127.0.0.1 to curl, to Node and to the resolver (WHATWG's
    // "ends in a number"); the proxy read them as names.
    for head in [
        "CONNECT 0x7f.1:443 HTTP/1.1\r\n\r\n",
        // Hex in either case (`differential_host_parse_against_curl_and_node`).
        "CONNECT 0X7F000001:443 HTTP/1.1\r\n\r\n",
        "CONNECT 2130706433:443 HTTP/1.1\r\n\r\n",
        "CONNECT 127.1:443 HTTP/1.1\r\n\r\n",
        "CONNECT a.github.com.1:443 HTTP/1.1\r\n\r\n",
        "GET http://0x7f.1/ HTTP/1.1\r\nHost: 0x7f.1\r\n\r\n",
    ] {
        assert_eq!(read_as(head), None, "{head:?}");
    }
    assert_eq!(
        read_as("CONNECT 127.0.0.1:443 HTTP/1.1\r\n\r\n"),
        Some(("127.0.0.1".to_owned(), 443))
    );
}

#[test]
fn a_host_a_client_sends_is_read_as_it_sends_it() {
    for (head, host, port) in [
        ("CONNECT github.com:443 HTTP/1.1\r\n\r\n", "github.com", 443),
        (
            "CONNECT GitHub.com.:443 HTTP/1.1\r\n\r\n",
            "GitHub.com.",
            443,
        ),
        ("CONNECT [::1]:8443 HTTP/1.1\r\n\r\n", "::1", 8443),
        (
            "CONNECT _dmarc.example.com:443 HTTP/1.1\r\n\r\n",
            "_dmarc.example.com",
            443,
        ),
        (
            "CONNECT xn--nxasmq6b.com:443 HTTP/1.1\r\n\r\n",
            "xn--nxasmq6b.com",
            443,
        ),
        (
            "GET http://[::1]/x HTTP/1.1\r\nHost: [::1]\r\n\r\n",
            "::1",
            80,
        ),
        (
            "GET http://example.com:8080/x HTTP/1.1\r\nHost: example.com:8080\r\n\r\n",
            "example.com",
            8080,
        ),
    ] {
        assert_eq!(read_as(head), Some((host.to_owned(), port)), "{head:?}");
    }
}

/// A SOCKS client's bytes in memory.
struct Sent<'a>(&'a [u8]);

impl super::SocksClient for Sent<'_> {
    fn fill(&mut self, buf: &mut [u8], _deadline: std::time::Instant) -> Option<()> {
        let (now, rest) = self.0.split_at_checked(buf.len())?;
        buf.copy_from_slice(now);
        self.0 = rest;
        Some(())
    }

    fn send(&mut self, _bytes: &[u8]) -> std::io::Result<()> {
        Ok(())
    }
}

/// What the proxy's SOCKS port reads of a `CONNECT` to the name `name` on 443.
fn socks_reads(name: &[u8]) -> Option<Result<(String, u16), u8>> {
    let mut bytes = vec![5, 1, 0, 5, 1, 0, 3, u8::try_from(name.len()).unwrap()];
    bytes.extend_from_slice(name);
    bytes.extend_from_slice(&443u16.to_be_bytes());
    super::socks_request(
        &mut Sent(&bytes),
        std::time::Instant::now() + Duration::from_secs(5),
    )
}

#[test]
fn a_socks_name_no_url_client_sends_is_refused() {
    for name in [
        &b"evil.test@x.example.com"[..],
        b"evil.test/.github.com",
        b"0x7f.1",
        b"2130706433",
        b"::1",
    ] {
        assert_eq!(
            socks_reads(name),
            Some(Err(super::reply::ADDRESS_NOT_SUPPORTED)),
            "{:?}",
            String::from_utf8_lossy(name)
        );
    }
    assert_eq!(
        socks_reads(b"github.com"),
        Some(Ok(("github.com".to_owned(), 443)))
    );
}

// ---- The Q308 follow-up, item 5: the `network` family ----------------------------------------

/// A proxy whose project's `[policy]` does not enforce `network`, and what it was told.
fn lifting() -> (Proxy, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
    let told = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let proxy = Proxy::serving(super::Serving {
        network: Some({
            let told = std::sync::Arc::clone(&told);
            std::sync::Arc::new(move |host: &str, port: u16| {
                told.lock().unwrap().push(super::host_and_port(host, port));
            })
        }),
        ..super::Serving::of(none(), &crate::sandbox::timings::Timings::production())
    })
    .expect("a proxy");
    (proxy, told)
}

#[test]
fn with_network_not_enforced_a_host_nothing_lists_is_carried_and_told_once() {
    let (proxy, told) = lifting();
    // Tried, so answered 502: `.invalid` never resolves. Refused would be 403, with no try.
    for _ in 0..2 {
        let said = status(
            &mut to(&proxy),
            "CONNECT unlisted.invalid:443 HTTP/1.1\r\nHost: unlisted.invalid:443\r\n\r\n",
        );
        assert_eq!(said, "HTTP/1.1 502 Bad Gateway");
    }
    assert_eq!(*told.lock().unwrap(), ["unlisted.invalid:443"]);
    // Enforced, as before: refused without a try.
    let enforced = Proxy::serving(super::Serving::of(
        none(),
        &crate::sandbox::timings::Timings::production(),
    ))
    .expect("a proxy");
    let said = status(
        &mut to(&enforced),
        "CONNECT unlisted.invalid:443 HTTP/1.1\r\nHost: unlisted.invalid:443\r\n\r\n",
    );
    assert_eq!(said, "HTTP/1.1 403 Forbidden");
}

#[test]
fn with_network_not_enforced_this_machine_is_still_refused() {
    let (listener, port) = an_echo_server();
    listener.set_nonblocking(true).expect("nonblocking");
    let (proxy, told) = lifting();
    let said = status(
        &mut to(&proxy),
        &format!("CONNECT 127.0.0.1:{port} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"),
    );
    assert_eq!(said, "HTTP/1.1 403 Forbidden");
    std::thread::sleep(Duration::from_millis(200));
    assert!(listener.accept().is_err(), "the proxy reached this machine");
    assert!(told.lock().unwrap().is_empty());
}

/// A proxy that lifts `network` over `reach`, with `serving`'s other parts, and what it was told.
fn lifting_with(
    reach: Reach,
    serving: impl FnOnce(super::Serving) -> super::Serving,
) -> (Proxy, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
    let told = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let proxy = Proxy::serving(serving(super::Serving {
        network: Some({
            let told = std::sync::Arc::clone(&told);
            std::sync::Arc::new(move |host: &str, port: u16| {
                told.lock().unwrap().push(super::host_and_port(host, port));
            })
        }),
        ..super::Serving::of(reach, &crate::sandbox::timings::Timings::production())
    }))
    .expect("a proxy");
    (proxy, told)
}

/// A link-local or cloud metadata address is never carried by a lift of `network`: refused as
/// this machine is, before any ask, and never told as lifted.
#[test]
fn with_network_not_enforced_a_metadata_address_is_still_refused() {
    let (proxy, told) = lifting();
    for target in [
        "169.254.169.254:80",
        "[fd00:ec2::254]:80",
        "169.254.1.1:443",
    ] {
        let said = status(
            &mut to(&proxy),
            &format!("CONNECT {target} HTTP/1.1\r\nHost: {target}\r\n\r\n"),
        );
        assert_eq!(said, "HTTP/1.1 403 Forbidden", "{target}");
    }
    let told = told.lock().unwrap().clone();
    assert!(told.is_empty(), "{told:?}");
}

/// A host an administrator's policy pins as never allowed is refused under a lift of `network`,
/// as it is with the family enforced.
#[test]
fn with_network_not_enforced_a_host_policy_pins_as_never_allowed_is_still_refused() {
    let never = crate::sandbox::hosts::Host::parse("never.invalid").expect("a host");
    let (proxy, told) = lifting_with(none().never(vec![never]), |serving| serving);
    for target in ["never.invalid:443", "never.invalid:8443"] {
        let said = status(
            &mut to(&proxy),
            &format!("CONNECT {target} HTTP/1.1\r\nHost: {target}\r\n\r\n"),
        );
        assert_eq!(said, "HTTP/1.1 403 Forbidden", "{target}");
    }
    let told = told.lock().unwrap().clone();
    assert!(told.is_empty(), "{told:?}");
}

/// **Keep blocked holds in every mode** (Q308b; the review of #7105, blocker 2): under `team`,
/// whose `network` logs, a host the person kept blocked from its Notice is refused on the next
/// attempt, and never told as lifted; another host is still carried.
#[test]
fn with_network_not_enforced_a_host_kept_blocked_is_refused_on_the_next_attempt() {
    use crate::enforcement::{Family, Mode, Template};
    assert_eq!(Template::Team.mode(Family::Network), Mode::Log);
    let asks = std::sync::Arc::new(crate::sandbox::asks::Asks::timed(
        std::sync::Arc::new(|_| {}),
        Duration::from_millis(300),
        Duration::from_millis(20),
    ));
    let (proxy, told) = lifting_with(none(), |serving| super::Serving {
        asks: Some(std::sync::Arc::clone(&asks)),
        ..serving
    });
    let connect = |target: &str| {
        status(
            &mut to(&proxy),
            &format!("CONNECT {target} HTTP/1.1\r\nHost: {target}\r\n\r\n"),
        )
    };
    // Lifted, so tried: `.invalid` never resolves.
    assert_eq!(connect("kept.invalid:443"), "HTTP/1.1 502 Bad Gateway");
    asks.keep_blocked(&crate::sandbox::hosts::Host::parse("kept.invalid").expect("a host"));
    assert_eq!(connect("kept.invalid:443"), "HTTP/1.1 403 Forbidden");
    assert_eq!(socks_connect(&mut to_socks(&proxy), "kept.invalid", 443), 2);
    assert_eq!(connect("other.invalid:443"), "HTTP/1.1 502 Bad Gateway");
    assert_eq!(
        *told.lock().unwrap(),
        ["kept.invalid:443", "other.invalid:443"]
    );
}

/// A confined extension's proxy carries only what its question names: a lift of `network` never
/// reaches it.
#[test]
fn with_network_not_enforced_a_confined_proxy_still_refuses_a_host_nothing_lists() {
    // One of its questions is being answered, so it is not quiet: what it refuses, it refuses
    // for what the question names.
    let (proxy, told) = lifting_with(none(), |serving| super::Serving {
        network: serving.network,
        asking: Some(std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(1))),
        ..super::Serving::confined(
            Vec::new(),
            std::sync::Arc::new(super::ProviderAddresses::of(Vec::new())),
            &crate::sandbox::timings::Timings::production(),
        )
    });
    let said = status(
        &mut to(&proxy),
        "CONNECT unlisted.invalid:443 HTTP/1.1\r\nHost: unlisted.invalid:443\r\n\r\n",
    );
    assert_eq!(said, "HTTP/1.1 403 Forbidden");
    assert!(told.lock().unwrap().is_empty());
}

/// A proxy whose layer lists `127.0.0.1:port` exactly, with `denied` as its forge hosts: the one
/// way to show a listed host is refused is a host this machine's own server answers for.
fn forging(heard: &Heard, port: u16, denied: &[&str]) -> Proxy {
    Proxy::serving(super::Serving {
        tunnel_ports: vec![port],
        plain_ports: vec![port],
        forge_denied: denied.iter().map(|host| (*host).to_owned()).collect(),
        ..heard.serving(Reach::of(vec![(exactly(port), By::You)]))
    })
    .expect("a proxy")
}

#[test]
fn a_forge_host_is_refused_as_a_tunnel_even_where_a_layer_lists_it() {
    let (listener, port) = an_echo_server();
    listener.set_nonblocking(true).expect("nonblocking");
    let heard = Heard::default();
    let proxy = forging(&heard, port, &[LOOPBACK]);
    let mut client = to(&proxy);
    let said = status(
        &mut client,
        &format!("CONNECT 127.0.0.1:{port} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"),
    );
    assert_eq!(said, "HTTP/1.1 403 Forbidden");
    std::thread::sleep(Duration::from_millis(200));
    assert!(
        listener.accept().is_err(),
        "the proxy connected to a forge host it denied"
    );
    proxy.settled();
    // Counted in the record as refused, never as carried.
    assert_eq!(heard.reached(), [(Some(exactly(port)), "refused", 1)]);
}

#[test]
fn a_forge_host_is_refused_as_a_plain_request_and_over_socks_too() {
    let (listener, port) = an_echo_server();
    listener.set_nonblocking(true).expect("nonblocking");
    let heard = Heard::default();
    let proxy = forging(&heard, port, &["127.0.0.1"]);
    let mut plain = to(&proxy);
    let said = status(
        &mut plain,
        &format!("GET http://127.0.0.1:{port}/ HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"),
    );
    assert_eq!(said, "HTTP/1.1 403 Forbidden");
    // SOCKS's own word for it: not allowed by the ruleset.
    assert_eq!(socks_connect(&mut to_socks(&proxy), LOOPBACK, port), 2);
    std::thread::sleep(Duration::from_millis(200));
    assert!(
        listener.accept().is_err(),
        "a denied forge host was connected to"
    );
}

#[test]
fn a_host_that_is_not_a_forge_is_still_tunnelled_where_forge_hosts_are_denied() {
    let (listener, port) = an_echo_server();
    let echoed = echo_once(listener);
    let heard = Heard::default();
    // A forge host elsewhere is denied; this server's is not one.
    let proxy = forging(
        &heard,
        port,
        &["github.com", "gitlab.com", "git.example.org"],
    );
    let mut client = to(&proxy);
    let said = status(
        &mut client,
        &format!("CONNECT 127.0.0.1:{port} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"),
    );
    assert_eq!(said, "HTTP/1.1 200 Connection established");
    client.write_all(b"ping").expect("through the tunnel");
    let mut back = [0u8; 4];
    client.read_exact(&mut back).expect("echoed back");
    assert_eq!(&back, b"ping");
    assert_eq!(echoed.join().expect("the server"), b"ping");
}

#[test]
fn a_denied_forge_host_is_matched_by_name_as_a_host_is_listed_whatever_its_case() {
    let heard = Heard::default();
    let proxy = Proxy::serving(super::Serving {
        forge_denied: vec!["github.com".to_owned()],
        ..heard.serving(Reach::open(vec!["github.com".to_owned()]))
    })
    .expect("a proxy");
    for host in ["github.com", "GitHub.COM", "github.com."] {
        let mut client = to(&proxy);
        let said = status(
            &mut client,
            &format!("CONNECT {host}:443 HTTP/1.1\r\nHost: {host}:443\r\n\r\n"),
        );
        assert_eq!(said, "HTTP/1.1 403 Forbidden", "{host}");
    }
    // Its answer tells the chat where a forge is reached, in words it can act on.
    let refusal = super::refusal_said(
        "github.com",
        443,
        &crate::sandbox::reach::Decision::Refused(crate::sandbox::reach::Refused::ForgeRoute),
    );
    assert_eq!(
        refusal,
        "purlis's sandbox does not allow github.com:443: a forge is reached only through purlis. \
         Use gh, glab or git, which go through it; for a release, `gh release download`, or the \
         release-assets.githubusercontent.com address the release redirects to"
    );
}

/// A proxy that lists every forge name a chat might be allowed elsewhere, denying the forge hosts
/// of a recorded GHES host as the chat's does ([`crate::forgewire::denied_hosts`]); nothing is
/// looked up for addresses unless `resolves` says what a forge host resolves to.
fn forge_proxy(heard: &Heard, resolves: &'static [(&'static str, &'static str)]) -> Proxy {
    let denied = crate::forgewire::denied_hosts(&[crate::forgewire::Repo::new(
        "ghe.corp.example",
        "o",
        "r",
        crate::forgewire::ForgeKind::GitHub,
    )
    .expect("a repo")]);
    let listed: Vec<String> = [
        "github.com",
        "*.github.com",
        "*.githubusercontent.com",
        "gitlab.com",
        "*.gitlab.com",
        "ghe.corp.example",
        "*.ghe.corp.example",
        "140.82.112.3",
        "172.65.251.78",
        "[2a0a:a440::1]",
    ]
    .iter()
    .map(|host| (*host).to_owned())
    .collect();
    Proxy::serving(super::Serving {
        forge_denied: denied,
        forge_resolver: Some(std::sync::Arc::new(move |name: &str| {
            resolves
                .iter()
                .filter(|(host, _)| *host == name)
                .map(|(_, at)| at.parse().expect("an address"))
                .collect()
        })),
        ..heard.serving(Reach::open(listed))
    })
    .expect("a proxy")
}

fn connect_status(proxy: &Proxy, target: &str) -> String {
    status(
        &mut to(proxy),
        &format!("CONNECT {target} HTTP/1.1\r\nHost: {target}\r\n\r\n"),
    )
}

#[test]
fn every_subdomain_of_a_forge_host_is_refused_even_where_a_layer_lists_it() {
    let heard = Heard::default();
    let proxy = forge_proxy(&heard, &[]);
    for host in [
        "evil.github.com",
        "a.b.github.com",
        "x.githubusercontent.com",
        "foo.gitlab.com",
        "api.ghe.corp.example",
        "ghe.corp.example",
        // Not tunnelled either: only the three download-only hosts are.
        "ssh.github.com",
        "altssh.gitlab.com",
        "gist.github.com",
        "raw.githubusercontent.com",
        "uploads.github.com",
        "raw.ghe.corp.example",
        "uploads.ghe.corp.example",
    ] {
        assert_eq!(
            connect_status(&proxy, &format!("{host}:443")),
            "HTTP/1.1 403 Forbidden",
            "{host}"
        );
    }
}

#[test]
fn an_address_literal_a_forge_is_at_is_refused_as_a_tunnel_and_over_socks() {
    let heard = Heard::default();
    // A forge host that resolves to an address no snapshot lists.
    let proxy = forge_proxy(&heard, &[("gitlab.com", "172.65.251.78")]);
    for literal in ["140.82.112.3", "172.65.251.78", "[2a0a:a440::1]"] {
        assert_eq!(
            connect_status(&proxy, &format!("{literal}:443")),
            "HTTP/1.1 403 Forbidden",
            "{literal}"
        );
    }
    assert_eq!(socks_connect(&mut to_socks(&proxy), "140.82.112.3", 443), 2);
}

#[test]
fn port_22_is_refused_to_every_forge_name_the_ssh_over_443_hosts_included() {
    let heard = Heard::default();
    let proxy = forge_proxy(&heard, &[]);
    for host in [
        "github.com",
        "ssh.github.com",
        "gitlab.com",
        "altssh.gitlab.com",
        "ghe.corp.example",
        "x.ghe.corp.example",
    ] {
        assert_eq!(
            connect_status(&proxy, &format!("{host}:22")),
            "HTTP/1.1 403 Forbidden",
            "{host}:22"
        );
    }
    assert_eq!(socks_connect(&mut to_socks(&proxy), "github.com", 22), 2);
}

#[test]
fn a_name_a_layer_lists_that_resolves_to_a_forge_address_is_never_connected_to() {
    // This machine's own server stands for the forge: a forge host resolves to it, and a name
    // that is no forge's is listed exactly, so only the address check can stop the connection.
    let (listener, port) = an_echo_server();
    listener.set_nonblocking(true).expect("nonblocking");
    let heard = Heard::default();
    let proxy = Proxy::serving(super::Serving {
        tunnel_ports: vec![port],
        plain_ports: vec![port],
        forge_denied: vec!["forge.invalid".to_owned()],
        forge_resolver: Some(std::sync::Arc::new(|_| vec![LOOPBACK.parse().unwrap()])),
        ..heard.serving(Reach::of(vec![(exactly(port), By::You)]))
    })
    .expect("a proxy");
    let said = connect_status(&proxy, &format!("{LOOPBACK}:{port}"));
    assert_eq!(said, "HTTP/1.1 403 Forbidden");
    std::thread::sleep(Duration::from_millis(200));
    assert!(listener.accept().is_err(), "connected to a forge's address");
}

/// A TLS record holding a ClientHello naming `name` (none where `None`), carrying an encrypted
/// ClientHello (ECH) where `ech`, as a client writes one.
fn client_hello(name: Option<&str>, ech: bool) -> Vec<u8> {
    let mut extensions = Vec::new();
    if let Some(name) = name {
        let name = name.as_bytes();
        let mut list = Vec::new();
        list.extend(u16::try_from(3 + name.len()).unwrap().to_be_bytes());
        list.push(0);
        list.extend(u16::try_from(name.len()).unwrap().to_be_bytes());
        list.extend(name);
        extensions.extend(0u16.to_be_bytes());
        extensions.extend(u16::try_from(list.len()).unwrap().to_be_bytes());
        extensions.extend(list);
    }
    if ech {
        extensions.extend(0xfe0du16.to_be_bytes());
        extensions.extend(4u16.to_be_bytes());
        extensions.extend([0, 0, 1, 0]);
    }
    let mut hello = vec![3, 3];
    hello.extend([7u8; 32]);
    hello.push(0);
    hello.extend(2u16.to_be_bytes());
    hello.extend([0x13, 0x01]);
    hello.extend([1, 0]);
    hello.extend(u16::try_from(extensions.len()).unwrap().to_be_bytes());
    hello.extend(extensions);
    let mut handshake = vec![1, 0];
    handshake.extend(u16::try_from(hello.len()).unwrap().to_be_bytes());
    handshake.extend(hello);
    let mut record = vec![0x16, 3, 1];
    record.extend(u16::try_from(handshake.len()).unwrap().to_be_bytes());
    record.extend(handshake);
    record
}

#[test]
fn a_hello_is_read_for_what_it_says_of_its_server() {
    use super::{Hello, hello_of};
    assert_eq!(
        hello_of(&client_hello(Some("github.com"), false)),
        Hello::Named("github.com".into())
    );
    assert_eq!(hello_of(&client_hello(None, false)), Hello::NoName);
    assert_eq!(
        hello_of(&client_hello(Some("a.example"), true)),
        Hello::Ech(Some("a.example".into())),
        "the outer name is kept beside the encrypted hello"
    );
    assert_eq!(hello_of(&client_hello(None, true)), Hello::Ech(None));
    assert_eq!(hello_of(b"GET / HTTP/1.1\r\n"), Hello::NotTls);
    assert_eq!(hello_of(b""), Hello::NotTls);
    // A record cut short, or one that holds no whole hello: not read.
    let whole = client_hello(Some("github.com"), false);
    assert_eq!(hello_of(&whole[..whole.len() - 3]), Hello::Unreadable);
    assert_eq!(hello_of(&[0x16, 3, 1]), Hello::Unreadable);
}

#[test]
fn a_record_shaped_first_record_that_is_no_hello_is_unreadable_never_no_tls() {
    use super::{Hello, hello_of};
    // A warning alert, as OpenSSL and BoringSSL skip before a ClientHello.
    assert_eq!(
        hello_of(&[0x15, 3, 1, 0, 2, 1, 0x5a]),
        Hello::Unreadable,
        "an alert"
    );
    for kind in [0x14u8, 0x17, 0x18] {
        for minor in 0..=9u8 {
            assert_eq!(
                hello_of(&[kind, 3, minor, 0, 1, 1]),
                Hello::Unreadable,
                "{kind:#x} 03 {minor:02x}"
            );
        }
    }
    // RFC 8446 says a ClientHello's record version is ignored: the content type alone says TLS.
    for version in [[4u8, 1], [3, 5], [2, 0], [0, 0], [0xff, 0xff]] {
        assert_eq!(
            hello_of(&[0x15, version[0], version[1], 0, 2, 1, 0x5a]),
            Hello::Unreadable,
            "{version:?}"
        );
        let mut odd = client_hello(Some("github.com"), false);
        odd[1..3].copy_from_slice(&version);
        assert_eq!(
            hello_of(&odd),
            Hello::Named("github.com".into()),
            "a hello in a record of version {version:?} is read as one"
        );
    }
    // An SSLv2-compatible hello is unreadable, not no TLS; other first bytes with the high bit
    // are not.
    assert_eq!(hello_of(&[0x80, 0x2e, 1, 3, 1, 0, 0]), Hello::Unreadable);
    assert_eq!(hello_of(&[0x80, 0x2e, 2, 3, 1, 0, 0]), Hello::NotTls);
    // What is no TLS record at all is carried as such.
    assert_eq!(hello_of(&[0x13, 3, 1, 0, 2]), Hello::NotTls);
    assert_eq!(hello_of(&[0x19, 3, 1, 0, 2]), Hello::NotTls);
    assert_eq!(hello_of(b"SSH-2.0-OpenSSH_9.6\r\n"), Hello::NotTls);
}

#[test]
fn a_record_shape_is_known_from_the_content_type_alone() {
    use super::{record_shaped, ssl2_shaped};
    assert_eq!(record_shaped(b""), None);
    for version in [&[][..], &[3], &[2], &[3, 1], &[3, 5], &[4, 1]] {
        let mut bytes = vec![0x15];
        bytes.extend(version);
        assert_eq!(record_shaped(&bytes), Some(true), "{bytes:?}");
    }
    assert_eq!(record_shaped(&[0x13, 3, 1]), Some(false));
    assert_eq!(record_shaped(&[0x19, 3, 1]), Some(false));
    assert_eq!(record_shaped(b"S"), Some(false));
    assert_eq!(ssl2_shaped(&[0x80]), None);
    assert_eq!(ssl2_shaped(&[0x80, 0x2e]), None);
    assert_eq!(ssl2_shaped(&[0x80, 0x2e, 1]), Some(true));
    assert_eq!(ssl2_shaped(&[0x80, 0x2e, 2]), Some(false));
    assert_eq!(ssl2_shaped(b"S"), Some(false));
}

/// What a server behind a proxy that denies `github.com` received of a tunnel whose client sent
/// `first` after the `CONNECT`, up to the end of the connection: nothing where it was cut. The
/// server echoes it back, and the client is shown to read what the server did.
fn tunnelled_first(first: &[u8]) -> Vec<u8> {
    let (listener, port) = an_echo_server();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("a connection");
        stream
            .set_read_timeout(Some(Duration::from_secs(15)))
            .expect("a timeout");
        let mut got = Vec::new();
        let _ = stream.read_to_end(&mut got);
        let _ = stream.write_all(&got);
        got
    });
    let heard = Heard::default();
    let proxy = forging(
        &heard,
        port,
        &["github.com", "githubusercontent.com", "gitlab.com"],
    );
    let mut client = to(&proxy);
    let said = status(
        &mut client,
        &format!("CONNECT 127.0.0.1:{port} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"),
    );
    assert_eq!(said, "HTTP/1.1 200 Connection established");
    client.write_all(first).expect("sent");
    let _ = client.shutdown(std::net::Shutdown::Write);
    let mut back = Vec::new();
    let _ = client.read_to_end(&mut back);
    let got = server.join().expect("the server");
    assert_eq!(
        back, got,
        "what the client read back is what the server got"
    );
    got
}

#[test]
fn a_tunnel_whose_sni_names_a_forge_is_cut_before_a_byte_reaches_the_server() {
    // The address is one no list holds (a wildcard name that resolves to a GitHub address that
    // is in no list): the name inside is what holds it.
    for inside in [
        "github.com",
        "API.GitHub.com.",
        "evil.github.com",
        "gitlab.com",
        "objects.githubusercontent.com",
    ] {
        assert!(
            tunnelled_first(&client_hello(Some(inside), false)).is_empty(),
            "{inside}"
        );
    }
}

#[test]
fn a_tunnel_whose_hello_cannot_be_read_is_cut_and_one_that_names_another_host_is_carried() {
    let whole = client_hello(Some("example.org"), false);
    // A record that holds the start of a hello, the rest in another, hides its name from the
    // proxy: not carried.
    assert!(tunnelled_first(&[0x16, 3, 1, 0, 4, 1, 0, 0, 50]).is_empty());
    // The same hello whole, another host's name, no name, and plain bytes, are carried.
    assert_eq!(tunnelled_first(&whole), whole);
    assert_eq!(tunnelled_first(b"ping"), b"ping");
    assert_eq!(
        tunnelled_first(b"SSH-2.0-OpenSSH_9.6\r\n"),
        b"SSH-2.0-OpenSSH_9.6\r\n"
    );
}

#[test]
fn a_tunnel_to_an_address_literal_whose_hello_has_no_name_or_hides_it_is_cut() {
    // 127.0.0.1 is the tunnel's address literal: nothing else names its server.
    assert!(tunnelled_first(&client_hello(None, false)).is_empty());
    assert!(tunnelled_first(&client_hello(Some("cover.example"), true)).is_empty());
}

#[test]
fn a_forge_sni_beside_an_ech_extension_is_cut() {
    // The outer name is what a server that does not speak ECH serves: it is not dropped. (Here
    // the tunnel is to an address literal, which is cut either way; `forgedeny`'s own test holds
    // the named-host case.)
    for inside in ["github.com", "API.GitHub.com.", "gitlab.com"] {
        assert!(
            tunnelled_first(&client_hello(Some(inside), true)).is_empty(),
            "{inside}"
        );
    }
}

#[test]
fn a_hello_in_a_record_of_an_unusual_version_is_read_not_spliced() {
    for version in [[3u8, 5], [4, 1], [2, 0]] {
        let mut hello = client_hello(Some("github.com"), false);
        hello[1..3].copy_from_slice(&version);
        assert!(tunnelled_first(&hello).is_empty(), "{version:?}");
        let mut hello = client_hello(Some("example.org"), false);
        hello[1..3].copy_from_slice(&version);
        assert_eq!(tunnelled_first(&hello), hello, "{version:?}");
    }
    // An SSLv2-compatible hello on a tunnel that is not exempt.
    assert!(tunnelled_first(&[0x80, 0x2e, 1, 3, 1, 0, 0, 0, 0]).is_empty());
}

#[test]
fn a_warning_alert_before_the_hello_does_not_skip_the_pin() {
    let mut alerted = vec![0x15, 3, 1, 0, 2, 1, 0x5a];
    alerted.extend(client_hello(Some("api.github.com"), false));
    assert!(tunnelled_first(&alerted).is_empty());
    // Whichever record starts it, and whichever name the hello after says.
    let mut other = vec![0x14, 3, 3, 0, 1, 1];
    other.extend(client_hello(Some("example.org"), false));
    assert!(tunnelled_first(&other).is_empty());
}

/// A `git ls-remote` of a forge repo through `proxy` with `extra` set, and what it said.
#[cfg(unix)]
fn git_says(proxy: &Proxy, home: &std::path::Path, extra: &[(&str, &str)]) -> (bool, String) {
    let repo = home.join("clone");
    // A new clone each time: the cases share one home.
    let _ = std::fs::remove_dir_all(&repo);
    std::fs::create_dir_all(&repo).expect("a folder");
    let git = |args: &[&str]| {
        let out = crate::forklock::output(
            std::process::Command::new("git")
                .args(args)
                .current_dir(&repo)
                .env_clear()
                .env("PATH", "/usr/bin:/bin:/usr/local/bin:/opt/homebrew/bin")
                .env("HOME", home)
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .env("GIT_CONFIG_NOSYSTEM", "1"),
        )
        .expect("git ran");
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    };
    git(&["init", "-q"]);
    git(&["remote", "add", "origin", "https://github.com/o/r.git"]);
    let mut command = std::process::Command::new("git");
    command
        .args(["ls-remote", "origin"])
        .current_dir(&repo)
        .env_clear()
        .env("PATH", "/usr/bin:/bin:/usr/local/bin:/opt/homebrew/bin")
        .env("HOME", home)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("HTTPS_PROXY", format!("http://127.0.0.1:{}", proxy.port()));
    for (name, value) in extra {
        command.env(name, value);
    }
    let out = crate::forklock::output(&mut command).expect("git ran");
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[cfg(unix)]
#[test]
fn a_chats_own_git_meets_the_denial_whatever_it_sets_for_itself() {
    use std::os::unix::fs::PermissionsExt;
    let heard = Heard::default();
    let proxy = forge_proxy(&heard, &[]);
    let home = tempfile::tempdir().unwrap();
    // An askpass that answers with a password: git would send it to the forge if it got there.
    let askpass = home.path().join("askpass");
    std::fs::write(&askpass, "#!/bin/sh\necho leaked\n").unwrap();
    std::fs::set_permissions(&askpass, std::fs::Permissions::from_mode(0o755)).unwrap();
    // A helper reached through `includeIf`, which an empty `credential.helper` pair never sees
    // before it, and a config that names no proxy.
    std::fs::write(
        home.path().join("helper.inc"),
        "[credential]\n\thelper = !echo password=leaked\n",
    )
    .unwrap();
    std::fs::write(
        home.path().join(".gitconfig"),
        format!(
            "[includeIf \"hasconfig:remote.*.url:https://github.com/**\"]\n\tpath = {}\n",
            home.path().join("helper.inc").display()
        ),
    )
    .unwrap();
    let askpass = askpass.to_str().unwrap().to_owned();
    for (what, extra) in [
        ("nothing", vec![]),
        ("GIT_ASKPASS", vec![("GIT_ASKPASS", askpass.as_str())]),
        ("GIT_CONFIG_COUNT=0", vec![("GIT_CONFIG_COUNT", "0")]),
        ("GH_CONFIG_DIR", vec![("GH_CONFIG_DIR", "/nowhere")]),
        (
            "a token of its own",
            vec![("GH_TOKEN", "ghp_x"), ("GITHUB_TOKEN", "ghp_x")],
        ),
    ] {
        let (ok, said) = git_says(&proxy, home.path(), &extra);
        assert!(!ok, "{what}: reached a forge");
        assert!(
            said.contains("403"),
            "{what}: refused by something other than the proxy: {said}"
        );
    }
}

#[test]
fn the_door_answer_is_given_to_the_chat_without_the_proof_that_is_for_the_egress_proxy() {
    let head =
        b"HTTP/1.1 200 Connection Established\r\nPurlis-Door: abc123\r\nX-Other: kept\r\n\r\nafter";
    let shown = super::without_header(head, super::handoff::REPLY_HEADER);
    assert_eq!(
        String::from_utf8_lossy(&shown),
        "HTTP/1.1 200 Connection Established\r\nX-Other: kept\r\n\r\nafter"
    );
    // Whatever its case, and a head without it is as it was.
    let lower = b"HTTP/1.1 200 OK\r\npurlis-door: x\r\n\r\n";
    assert_eq!(
        String::from_utf8_lossy(&super::without_header(lower, super::handoff::REPLY_HEADER)),
        "HTTP/1.1 200 OK\r\n\r\n"
    );
    let plain = b"HTTP/1.1 403 Forbidden\r\n\r\n";
    assert_eq!(
        super::without_header(plain, super::handoff::REPLY_HEADER),
        plain
    );
}

#[test]
fn a_forge_host_policy_pins_is_refused_for_the_route_and_its_door_is_never_dialled() {
    // A door that notes every connection it is given.
    let door = std::net::TcpListener::bind("127.0.0.1:0").expect("a door");
    let addr = door.local_addr().expect("its address");
    door.set_nonblocking(true).expect("nonblocking");
    let heard = Heard::default();
    let proxy = Proxy::serving(super::Serving {
        forge_route: Some(super::ForgeRoute {
            addr,
            hosts: vec!["github.com".to_owned()],
            handoff: super::handoff::Secret::random().expect("a secret"),
        }),
        ..heard.serving(Reach::open(vec!["github.com".to_owned()]).never(vec![
            crate::sandbox::hosts::Host::parse("github.com").expect("a host"),
        ]))
    })
    .expect("a proxy");
    let mut client = to(&proxy);
    let said = status(
        &mut client,
        "CONNECT github.com:443 HTTP/1.1\r\nHost: github.com:443\r\n\r\n",
    );
    assert_eq!(said, "HTTP/1.1 403 Forbidden");
    assert!(
        door.accept().is_err(),
        "the door was dialled for a host policy pins"
    );
    let said = super::refusal_said(
        "github.com",
        443,
        &crate::sandbox::reach::Decision::Refused(crate::sandbox::reach::Refused::Policy),
    );
    assert!(
        said.contains("administrator's policy pins it as never allowed"),
        "{said}"
    );
}

#[test]
fn a_pin_on_a_forge_covers_every_name_the_route_serves_for_it_and_its_door_is_never_dialled() {
    // github.com pinned covers the API host; a server and a GitLab are pinned by their one host.
    for (pinned, served) in [
        ("github.com", "api.github.com"),
        ("github.com", "github.com"),
        ("ghe.corp.example", "ghe.corp.example"),
        ("gitlab.example", "gitlab.example"),
    ] {
        let door = std::net::TcpListener::bind("127.0.0.1:0").expect("a door");
        let addr = door.local_addr().expect("its address");
        door.set_nonblocking(true).expect("nonblocking");
        let heard = Heard::default();
        let proxy = Proxy::serving(super::Serving {
            forge_route: Some(super::ForgeRoute {
                addr,
                hosts: vec![served.to_owned()],
                handoff: super::handoff::Secret::random().expect("a secret"),
            }),
            ..heard.serving(Reach::open(vec![served.to_owned()]).never(vec![
                crate::sandbox::hosts::Host::parse(pinned).expect("a host"),
            ]))
        })
        .expect("a proxy");
        let mut client = to(&proxy);
        let said = status(
            &mut client,
            &format!("CONNECT {served}:443 HTTP/1.1\r\nHost: {served}:443\r\n\r\n"),
        );
        assert_eq!(
            said, "HTTP/1.1 403 Forbidden",
            "{pinned} pinned, {served} asked"
        );
        assert!(
            door.accept().is_err(),
            "the door was dialled for {served} with {pinned} pinned"
        );
    }
}
