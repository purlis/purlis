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
fn only_a_fenced_build_can_name_the_fixture_forges_address() {
    // `fenced` is the feature only a test build turns on (`crate::fence`), and
    // `tools/release-features.mjs` fails a shipping build that resolves it. So the constructor is
    // compiled under it alone, and a build without it cannot name it at all.
    let source = include_str!("../fetchaddress.rs");
    let constructors: Vec<usize> = source
        .match_indices("fn fixture(")
        .map(|(at, _)| at)
        .collect();
    assert_eq!(
        constructors.len(),
        1,
        "one constructor of the fixture's address"
    );
    let above: Vec<&str> = source[..constructors[0]]
        .lines()
        .rev()
        .skip(1)
        .map(str::trim)
        .take_while(|line| line.starts_with("#[") || line.starts_with("///"))
        .collect();
    assert!(
        above.contains(&"#[cfg(feature = \"fenced\")]"),
        "`fixture` is compiled in a fenced build only: {above:?}"
    );
    // And the one place an address is given a CA is that constructor's body.
    let body_end = source[constructors[0]..]
        .find("\n    }\n")
        .map(|at| constructors[0] + at)
        .expect("the constructor's end");
    assert_eq!(
        source.matches("ca: Some(").count(),
        1,
        "one place gives a CA"
    );
    let given = source.find("ca: Some(").unwrap();
    assert!(
        (constructors[0]..body_end).contains(&given),
        "only the fixture's constructor gives an address a CA"
    );
}

#[test]
fn a_test_build_makes_the_fixture_forges_address_with_its_ca() {
    let ca = ca();
    let url = "https://localhost:8443/acme/app.git";
    let made = FetchAddress::fixture(url, &ca).expect("a test build makes it");
    assert_eq!(made.url(), url);
    assert_eq!(made.host(), "localhost");
    assert_eq!(made.ca(), Some(ca.as_str()));
}

#[test]
fn the_fixture_forges_address_holds_what_every_fetch_address_holds() {
    let ca = ca();
    let refused = |url: &str| FetchAddress::fixture(url, &ca).unwrap_err();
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
        FetchAddress::fixture("https://localhost/a.git", "not a pem"),
        Err(Refused::NotACertificate)
    );
}
