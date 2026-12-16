// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The address a runner's host fetches code from a forge at, checked before git sees it.
//!
//! A forge fetch trusts the runner image's certificate store only (D6 "How git runs"): no
//! production path adds a CA. The one extra CA is the fixture forge's (`crates/fixture-forge`),
//! a `git http-backend` behind https with a CA of its own that tests stand up on this machine's
//! loopback. Its address, the only [`FetchAddress`] that carries a CA, is built by
//! `FetchAddress::fixture`, which is compiled under the `fenced` feature alone: the feature only
//! a test build turns on ([`crate::fence`]), which `tools/release-features.mjs` fails a shipping
//! build for resolving. A build a person runs cannot name it.
//!
//! What every address holds, whoever builds it: `https`, a host that is a name and never an IP
//! literal, no user or password in it, no query and no fragment, and a path to a repository.

use std::fmt;

/// A forge repository's address that has passed the checks this module names, with the CA that
/// may vouch for it where it is the fixture forge's.
#[derive(Clone, PartialEq, Eq)]
pub struct FetchAddress {
    url: url::Url,
    /// The fixture forge's CA, PEM; `None` for every address but the fixture forge's.
    ca: Option<String>,
}

/// Why an address was not made.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Refused {
    /// The text is not a URL.
    #[error("not an address: {0}")]
    NotAnAddress(String),
    /// A scheme other than `https`.
    #[error("only https is fetched from, not {0}")]
    NotHttps(String),
    /// The host is an IP literal, or missing.
    #[error("the host must be a name")]
    HostNotAName,
    /// A user or a password in the address.
    #[error("an address carries no user or password")]
    Userinfo,
    /// A query or a fragment.
    #[error("an address carries no query or fragment")]
    QueryOrFragment,
    /// No repository path.
    #[error("the address names no repository")]
    NoRepository,
    /// The CA given is not one PEM certificate.
    #[error("the CA is not a PEM certificate")]
    NotACertificate,
}

impl FetchAddress {
    /// **A forge repository's address, as a runner's host fetches from it** (#9362): one that
    /// holds what every address holds, vouched for by the runner image's certificate store
    /// alone. No production path names any other authority.
    pub fn new(url: &str) -> Result<FetchAddress, Refused> {
        Ok(FetchAddress {
            url: checked(url)?,
            ca: None,
        })
    }

    /// The fixture forge's address at `url`, vouched for by `ca_pem`: in a fenced (test) build
    /// only.
    #[cfg(feature = "fenced")]
    pub fn fixture(url: &str, ca_pem: &str) -> Result<FetchAddress, Refused> {
        use rustls::pki_types::CertificateDer;
        use rustls::pki_types::pem::PemObject as _;

        let url = checked(url)?;
        if CertificateDer::pem_slice_iter(ca_pem.as_bytes())
            .collect::<Result<Vec<_>, _>>()
            .map_or(true, |certs| certs.len() != 1)
        {
            return Err(Refused::NotACertificate);
        }
        Ok(FetchAddress {
            url,
            ca: Some(ca_pem.to_string()),
        })
    }

    /// The address, as git is given it.
    pub fn url(&self) -> &str {
        self.url.as_str()
    }

    /// The host's name.
    pub fn host(&self) -> &str {
        self.url.host_str().unwrap_or_default()
    }

    /// The CA that vouches for this address beside the image's store, PEM: the fixture forge's,
    /// and nothing for any other address.
    pub fn ca(&self) -> Option<&str> {
        self.ca.as_deref()
    }
}

impl fmt::Debug for FetchAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FetchAddress")
            .field("url", &self.url.as_str())
            .field("ca", &self.ca.is_some())
            .finish()
    }
}

/// `text` as a URL that holds what every [`FetchAddress`] holds.
fn checked(text: &str) -> Result<url::Url, Refused> {
    let url = url::Url::parse(text).map_err(|why| Refused::NotAnAddress(why.to_string()))?;
    if url.scheme() != "https" {
        return Err(Refused::NotHttps(url.scheme().to_string()));
    }
    if !matches!(url.host(), Some(url::Host::Domain(_))) {
        return Err(Refused::HostNotAName);
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(Refused::Userinfo);
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err(Refused::QueryOrFragment);
    }
    if url.path().trim_matches('/').is_empty() {
        return Err(Refused::NoRepository);
    }
    Ok(url)
}

#[cfg(test)]
mod tests;
