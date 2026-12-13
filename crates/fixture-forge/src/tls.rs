// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The forge's own CA, made fresh for each forge, and the certificate it serves under.

use std::sync::Arc;
use std::time::SystemTime;

use rcgen::{
    BasicConstraints, CertificateParams, CertifiedIssuer, DnType, ExtendedKeyUsagePurpose, IsCa,
    KeyPair, KeyUsagePurpose,
};
use rustls::ServerConfig;
use rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};

/// A CA nobody else trusts, and the server configuration of a certificate it signed for `names`.
pub(crate) struct Tls {
    /// The CA's certificate, PEM: what a client trusts to reach this forge, and nothing else.
    pub(crate) ca_pem: String,
    pub(crate) server: Arc<ServerConfig>,
}

/// A fresh CA and a certificate for `names`, each valid from a day before now to thirty days
/// after it ([`validity`]).
pub(crate) fn make(names: &[String]) -> Tls {
    let (from, to) = validity(SystemTime::now());

    let ca_key = KeyPair::generate().expect("a key for the CA");
    let mut ca = CertificateParams::new(Vec::<String>::new()).expect("the CA's parameters");
    ca.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    ca.distinguished_name
        .push(DnType::CommonName, "purlis fixture forge CA");
    ca.key_usages = vec![
        KeyUsagePurpose::KeyCertSign,
        KeyUsagePurpose::CrlSign,
        KeyUsagePurpose::DigitalSignature,
    ];
    (ca.not_before, ca.not_after) = (from, to);
    let ca = CertifiedIssuer::self_signed(ca, ca_key).expect("the CA's certificate");

    let key = KeyPair::generate().expect("a key for the forge");
    let mut leaf = CertificateParams::new(names.to_vec()).expect("the forge's parameters");
    leaf.distinguished_name.push(
        DnType::CommonName,
        names.first().map_or("localhost", String::as_str),
    );
    leaf.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
    leaf.key_usages = vec![
        KeyUsagePurpose::DigitalSignature,
        KeyUsagePurpose::KeyEncipherment,
    ];
    (leaf.not_before, leaf.not_after) = (from, to);
    let leaf = leaf.signed_by(&key, &ca).expect("the forge's certificate");

    let server = ServerConfig::builder_with_provider(Arc::new(ring_provider()))
        .with_safe_default_protocol_versions()
        .expect("the default TLS versions")
        .with_no_client_auth()
        .with_single_cert(
            vec![leaf.der().clone(), ca.der().clone()],
            PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key.serialize_der())),
        )
        .expect("the forge's certificate and key");
    Tls {
        ca_pem: ca.pem(),
        server: Arc::new(server),
    }
}

/// When a certificate made at `now` is valid: from a day before it, for clocks a little apart,
/// to thirty days after it, well inside the 825 days some TLS stacks allow a server's certificate,
/// and longer than any forge a test stands up lives.
fn validity(now: SystemTime) -> (time::OffsetDateTime, time::OffsetDateTime) {
    let now = time::OffsetDateTime::from(now);
    (
        now - time::Duration::days(1),
        now + time::Duration::days(30),
    )
}

/// The `ring` provider, as purlis-core's `tlsroute` takes it: rustls 0.23.48 deprecates it for
/// having no post-quantum key exchange, and a test's forge has no need of one.
#[expect(deprecated)]
pub fn ring_provider() -> rustls::crypto::CryptoProvider {
    rustls::crypto::ring::default_provider()
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    use super::validity;

    #[test]
    fn a_certificate_is_valid_around_now_whenever_now_is_even_at_a_year_s_turn() {
        // 2027-12-31T23:30:00Z, and an hour later in 2028: a year counted in average-length years
        // from 1970 runs 1h33m behind the calendar here, and ended a certificate at midnight.
        for at in [1_830_295_800, 1_830_299_400, 1_798_761_600] {
            let now = UNIX_EPOCH + Duration::from_secs(at);
            let (from, to) = validity(now);
            let now = time::OffsetDateTime::from(now);
            assert!(from < now && now < to, "{from} .. {to} holds {now}");
            assert!(to - now >= time::Duration::days(29), "it lasts the test");
        }
        let (from, to) = validity(SystemTime::now());
        assert!(
            to - from <= time::Duration::days(825),
            "within what TLS stacks allow"
        );
    }
}
