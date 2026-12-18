// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use tokio::io::duplex;

use super::*;

const KEY: &str = "dGhlIHNhbXBsZSBub25jZQ==";

fn a_request(more: &str) -> String {
    format!(
        "GET {PATH} HTTP/1.1\r\nHost: 192.0.2.7:47810\r\nUpgrade: websocket\r\n\
         Connection: keep-alive, Upgrade\r\nSec-WebSocket-Version: 13\r\n\
         Sec-WebSocket-Key: {KEY}\r\n{more}\r\n"
    )
}

fn for_a_phone() -> String {
    a_request("Sec-WebSocket-Protocol: purlis-phone.1\r\n")
}

/// The first line the route answers `request` with.
async fn answered(request: &str, allows: Result<(), NotUpgraded>) -> String {
    let (near, mut far) = duplex(64 * 1024);
    far.write_all(request.as_bytes()).await.unwrap();
    let _ = upgraded(near, |_| allows).await;
    let mut said = vec![0u8; 1024];
    let read = far.read(&mut said).await.unwrap();
    let said = String::from_utf8_lossy(&said[..read]).into_owned();
    said.lines().next().unwrap_or_default().to_owned()
}

const REFUSED: &str = "HTTP/1.1 400 Bad Request";

#[test]
fn a_key_is_answered_as_the_standard_says() {
    // RFC 6455 §1.3's own example.
    assert_eq!(accept(KEY), "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=");
}

#[tokio::test]
async fn a_request_for_a_phone_link_is_upgraded() {
    assert_eq!(
        answered(&for_a_phone(), Ok(())).await,
        "HTTP/1.1 101 Switching Protocols"
    );
}

/// A browser's page, which names the site it is from.
#[tokio::test]
async fn an_upgrade_with_an_origin_header_is_refused() {
    for (host, origin) in [
        ("192.0.2.7:47810", "https://example.com"),
        ("192.0.2.7:47810", "http://192.0.2.8:47810"),
        ("192.0.2.7:47810", "null"),
        ("example.com:47810", "http://example.com:47810"),
    ] {
        let request = a_request(&format!(
            "Sec-WebSocket-Protocol: purlis-phone.1\r\nOrigin: {origin}\r\n"
        ))
        .replace("192.0.2.7:47810", host);
        assert_eq!(answered(&request, Ok(())).await, REFUSED, "{origin}");
    }
}

/// As a phone's system may ask: with the home itself as its origin, and an extension offered.
#[tokio::test]
async fn an_upgrade_from_the_home_itself_that_offers_an_extension_is_upgraded_without_it() {
    for host in ["192.0.2.7:47810", "purlis-abc.local:47810"] {
        let request = a_request(&format!(
            "Sec-WebSocket-Protocol: purlis-phone.1\r\nOrigin: http://{host}\r\n\
             Sec-WebSocket-Extensions: permessage-deflate; client_max_window_bits\r\n"
        ))
        .replace("Host: 192.0.2.7:47810", &format!("Host: {host}"));
        let (near, mut far) = duplex(64 * 1024);
        far.write_all(request.as_bytes()).await.unwrap();
        drop(upgraded(near, |_| Ok(())).await.unwrap());
        let mut said = String::new();
        far.read_to_string(&mut said).await.unwrap();

        assert!(said.starts_with("HTTP/1.1 101 "), "{host}: {said}");
        assert!(!said.to_ascii_lowercase().contains("extensions"), "{said}");
    }
}

#[tokio::test]
async fn an_upgrade_with_an_unknown_subprotocol_is_refused() {
    for more in [
        "Sec-WebSocket-Protocol: purlis-phone.2\r\n",
        "Sec-WebSocket-Protocol: purlis-phone.1, purlis-pair.1\r\n",
        "Sec-WebSocket-Protocol: purlis-phone.1\r\nSec-WebSocket-Protocol: purlis-pair.1\r\n",
        "",
    ] {
        assert_eq!(answered(&a_request(more), Ok(())).await, REFUSED, "{more}");
    }
}

#[tokio::test]
async fn a_request_for_another_path_or_with_a_body_is_refused() {
    let another = for_a_phone().replace(PATH, "/");
    let with_a_body =
        a_request("Sec-WebSocket-Protocol: purlis-phone.1\r\nContent-Length: 2\r\n") + "hi";
    let more_behind = for_a_phone() + "hi";
    for request in [another, with_a_body, more_behind] {
        assert_eq!(answered(&request, Ok(())).await, REFUSED, "{request}");
    }
}

#[tokio::test]
async fn an_oversized_upgrade_is_refused() {
    let long = format!(
        "Sec-WebSocket-Protocol: purlis-phone.1\r\nX-Long: {}\r\n",
        "x".repeat(MOST_UPGRADE_BYTES)
    );
    assert_eq!(answered(&a_request(&long), Ok(())).await, REFUSED);
}

#[tokio::test]
async fn a_pairing_request_the_route_does_not_allow_now_is_told_why_by_its_status() {
    let request = a_request("Sec-WebSocket-Protocol: purlis-pair.1\r\n");
    for (not, status) in [
        (NotUpgraded::NoCode, "HTTP/1.1 403 Forbidden"),
        (NotUpgraded::CodeUsed, "HTTP/1.1 409 Conflict"),
        (NotUpgraded::CodeExpired, "HTTP/1.1 410 Gone"),
    ] {
        assert_eq!(answered(&request, Err(not)).await, status);
    }
}

#[tokio::test]
async fn what_one_end_writes_the_other_reads_whole() {
    let (near, far) = duplex(1024);
    let home = tokio::spawn(upgraded(near, |_| Ok(())));
    let mut phone = asked(far, "192.0.2.7", Purpose::Pairing).await.unwrap();
    let (purpose, mut home) = home.await.unwrap().unwrap();
    assert_eq!(purpose, Purpose::Pairing);

    let long: Vec<u8> = (0..200_000u32).map(|one| one as u8).collect();
    let sent = long.clone();
    let writing = tokio::spawn(async move {
        phone.write_all(&sent).await.unwrap();
        phone.flush().await.unwrap();
        let mut back = [0u8; 3];
        phone.read_exact(&mut back).await.unwrap();
        back
    });
    let mut heard = vec![0u8; long.len()];
    home.read_exact(&mut heard).await.unwrap();
    assert!(heard == long);
    home.write_all(b"yes").await.unwrap();
    home.flush().await.unwrap();
    assert_eq!(&writing.await.unwrap(), b"yes");
}

/// What the home makes of the raw bytes a client sent after its upgrade.
async fn read_of(raw: &[u8]) -> io::Result<Vec<u8>> {
    let (near, mut far) = duplex(256 * 1024);
    far.write_all(raw).await.unwrap();
    far.shutdown().await.unwrap();
    let mut heard = Vec::new();
    Stream::over(near, Role::Home)
        .read_to_end(&mut heard)
        .await
        .map(|_| heard)
}

#[tokio::test]
async fn a_text_or_fragmented_message_ends_the_connection() {
    // A whole binary message of two bytes, masked with nothing.
    assert_eq!(
        read_of(&[0x82, 0x82, 0, 0, 0, 0, b'h', b'i'])
            .await
            .unwrap(),
        b"hi"
    );
    for (what, first) in [
        ("text", 0x81),
        ("the first part of a message", 0x02),
        ("a later part", 0x80),
        ("a ping in parts", 0x09),
        ("a compressed message", 0xc2),
    ] {
        let ended = read_of(&[first, 0x82, 0, 0, 0, 0, b'h', b'i']).await;
        assert!(ended.is_err(), "{what}");
    }
    let unmasked = read_of(&[0x82, 0x02, b'h', b'i']).await;
    assert!(unmasked.is_err());
}

#[tokio::test]
async fn a_message_larger_than_a_frame_of_the_link_ends_the_connection_unread() {
    let too_long = (MOST_MESSAGE_BYTES as u64 + 1).to_be_bytes();
    let mut raw = vec![0x82, 0xff];
    raw.extend_from_slice(&too_long);
    raw.extend_from_slice(&[0, 0, 0, 0]);
    assert!(read_of(&raw).await.is_err());
}

#[tokio::test]
async fn a_ping_is_answered_with_what_it_carried_and_the_link_goes_on() {
    let (near, mut far) = duplex(1024);
    let mut home = Stream::over(near, Role::Home);
    // A message, a ping, an answer to nothing, and a message.
    far.write_all(&[0x82, 0x81, 0, 0, 0, 0, b'h'])
        .await
        .unwrap();
    far.write_all(&[0x89, 0x82, 1, 1, 1, 1, b'a' ^ 1, b'b' ^ 1])
        .await
        .unwrap();
    far.write_all(&[0x8a, 0x80, 0, 0, 0, 0]).await.unwrap();
    far.write_all(&[0x82, 0x81, 0, 0, 0, 0, b'i'])
        .await
        .unwrap();

    let mut heard = [0u8; 2];
    home.read_exact(&mut heard).await.unwrap();
    assert_eq!(&heard, b"hi");
    home.write_all(b"yes").await.unwrap();
    home.flush().await.unwrap();

    let mut said = [0u8; 9];
    far.read_exact(&mut said).await.unwrap();
    // Unmasked, and whole, before what the home says next.
    assert_eq!(said, [0x8a, 2, b'a', b'b', 0x82, 3, b'y', b'e', b's']);
}

#[tokio::test]
async fn a_ping_to_an_end_that_writes_nothing_is_answered_as_it_reads() {
    let (near, mut far) = duplex(1024);
    let reading = tokio::spawn(async move {
        let mut home = Stream::over(near, Role::Home);
        let mut heard = [0u8; 1];
        home.read_exact(&mut heard).await
    });
    far.write_all(&[0x89, 0x80, 0, 0, 0, 0]).await.unwrap();

    let mut said = [0u8; 2];
    far.read_exact(&mut said).await.unwrap();

    assert_eq!(said, [0x8a, 0]);
    reading.abort();
}

#[tokio::test]
async fn a_ping_longer_than_the_standard_allows_ends_the_connection() {
    let mut raw = vec![0x89, 0xfe, 0, 126, 0, 0, 0, 0];
    raw.extend_from_slice(&[0; 126]);
    assert!(read_of(&raw).await.is_err());
}
