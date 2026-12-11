// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! git's pkt-line framing (`gitprotocol-common`), as much of it as the forge reads and writes:
//! the wants in a fetch, an `ERR` answer, and a sideband line put into a pack's answer.

/// Each packet of `bytes` as `(start, end)` of its whole frame, length prefix included, up to
/// the first frame that does not parse. A flush, delimiter or response-end packet is a frame of
/// four bytes.
fn frames(bytes: &[u8]) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(prefix) = bytes.get(at..at + 4) {
        let Some(length) = std::str::from_utf8(prefix)
            .ok()
            .and_then(|hex| usize::from_str_radix(hex, 16).ok())
        else {
            break;
        };
        let end = if length < 4 { at + 4 } else { at + length };
        if end > bytes.len() {
            break;
        }
        found.push((at, end));
        at = end;
    }
    found
}

/// Every oid a fetch request asks for: its `want <oid>` lines, in protocol v0 and v2 alike.
pub(crate) fn wants(request: &[u8]) -> Vec<String> {
    frames(request)
        .into_iter()
        .filter_map(|(start, end)| request.get(start + 4..end))
        .filter_map(|payload| payload.strip_prefix(b"want "))
        .filter_map(|rest| {
            let oid = rest.get(..40)?;
            oid.iter()
                .all(u8::is_ascii_hexdigit)
                .then(|| String::from_utf8_lossy(oid).into_owned())
        })
        .collect()
}

/// One packet holding `payload`.
pub(crate) fn packet(payload: &[u8]) -> Vec<u8> {
    let mut framed = format!("{:04x}", payload.len() + 4).into_bytes();
    framed.extend_from_slice(payload);
    framed
}

/// The answer an upload-pack gives a want it does not serve.
pub(crate) fn not_our_ref(oid: &str) -> Vec<u8> {
    packet(format!("ERR upload-pack: not our ref {oid}\n").as_bytes())
}

/// `answer` with `text` sent on sideband 2, where a client prints it as `remote: <text>`, just
/// before the pack's first packet on band 1. An answer with no band-1 packet is left as it is.
pub(crate) fn with_sideband_text(answer: &[u8], text: &str) -> Vec<u8> {
    let first_pack = frames(answer)
        .into_iter()
        .find(|&(start, end)| end > start + 4 && answer[start + 4] == 1);
    let Some((start, _)) = first_pack else {
        return answer.to_vec();
    };
    let mut line = vec![2];
    line.extend_from_slice(text.as_bytes());
    line.push(b'\n');
    let mut out = answer[..start].to_vec();
    out.extend(packet(&line));
    out.extend_from_slice(&answer[start..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wants_are_read_from_v0_and_v2_requests() {
        let oid = "a".repeat(40);
        let mut v2 = packet(b"command=fetch\n");
        v2.extend(b"0001");
        v2.extend(packet(format!("want {oid}\n").as_bytes()));
        v2.extend(b"0000");
        assert_eq!(wants(&v2), vec![oid.clone()]);
        let v0 = packet(format!("want {oid} multi_ack side-band-64k\n").as_bytes());
        assert_eq!(wants(&v0), vec![oid]);
    }

    #[test]
    fn sideband_text_goes_before_the_first_pack_packet() {
        let mut answer = packet(b"packfile\n");
        answer.extend(packet(b"\x01PACK"));
        let put = with_sideband_text(&answer, "hello");
        let mut want = packet(b"packfile\n");
        want.extend(packet(b"\x02hello\n"));
        want.extend(packet(b"\x01PACK"));
        assert_eq!(put, want);
    }
}
