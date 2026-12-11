// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;

/// A CA certificate, as the fixture forge makes one.
fn ca() -> String {
    let key = rcgen::KeyPair::generate().unwrap();
    let mut params = rcgen::CertificateParams::new(Vec::<String>::new()).unwrap();
    params.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
    params.self_signed(&key).unwrap().pem()
}

#[test]
fn a_build_that_is_not_a_test_build_cannot_build_the_fixture_forges_address() {
    let ca = ca();
    let url = "https://localhost:8443/acme/app.git";
    assert_eq!(fixture_in(false, url, &ca), Err(Refused::NotATestBuild));
    let made = fixture_in(true, url, &ca).expect("a test build makes it");
    assert_eq!(made.url(), url);
    assert_eq!(made.host(), "localhost");
    assert_eq!(made.ca(), Some(ca.as_str()));
}

#[test]
fn this_test_build_is_a_test_build_so_the_public_constructor_answers() {
    // The other half of the gate: `fixture` holds `FENCED`, which every test build turns on.
    assert!(crate::fence::FENCED);
    assert!(FetchAddress::fixture("https://localhost:1/a.git", &ca()).is_ok());
}

#[test]
fn the_fixture_forges_address_holds_what_every_fetch_address_holds() {
    let ca = ca();
    let refused = |url: &str| fixture_in(true, url, &ca).unwrap_err();
    assert!(matches!(
        refused("http://localhost/a.git"),
        Refused::NotHttps(_)
    ));
    assert!(matches!(refused("file:///tmp/a.git"), Refused::NotHttps(_)));
    assert!(matches!(
        refused("ssh://git@localhost/a.git"),
        Refused::NotHttps(_)
    ));
    assert_eq!(refused("https://127.0.0.1/a.git"), Refused::HostNotAName);
    assert_eq!(refused("https://[::1]/a.git"), Refused::HostNotAName);
    assert_eq!(refused("https://x:y@localhost/a.git"), Refused::Userinfo);
    assert_eq!(refused("https://x@localhost/a.git"), Refused::Userinfo);
    assert_eq!(
        refused("https://localhost/a.git?x=1"),
        Refused::QueryOrFragment
    );
    assert_eq!(
        refused("https://localhost/a.git#x"),
        Refused::QueryOrFragment
    );
    assert_eq!(refused("https://localhost/"), Refused::NoRepository);
    assert!(matches!(refused("not a url"), Refused::NotAnAddress(_)));
    assert_eq!(
        fixture_in(true, "https://localhost/a.git", "not a pem"),
        Err(Refused::NotACertificate)
    );
}
