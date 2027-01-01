// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **One POST over purlis's own HTTPS client**, for what this machine sends after the person's yes:
//! a report to the Report intake ([`crate::report::intake`]), and Usage data. It carries bytes and
//! brings a status back, and knows no service. Its caller lists the call in the network log, under
//! its own feature.

use std::time::Duration;

/// The client: it follows no redirect, and gives up after 5 seconds.
pub(crate) struct Client {
    agent: ureq::Agent,
}

impl Default for Client {
    fn default() -> Self {
        let agent = ureq::Agent::config_builder()
            // A refusal is an answer: the caller reads it.
            .http_status_as_error(false)
            .max_redirects(0)
            // Short, for a caller that cannot wait: a crash report is sent from a panicking process.
            .timeout_global(Some(Duration::from_secs(5)))
            .user_agent(concat!("purlis/", env!("CARGO_PKG_VERSION")))
            .tls_config(crate::tlsroute::ureq_tls())
            .build()
            .new_agent();
        Client { agent }
    }
}

impl Client {
    /// The HTTP status `url` answered with, or why no answer came.
    pub(crate) fn post(
        &self,
        url: &str,
        headers: &[(String, String)],
        body: &[u8],
    ) -> Result<u16, ureq::Error> {
        let mut sent = self.agent.post(url);
        for (name, value) in headers {
            sent = sent.header(name, value);
        }
        Ok(sent.send(body)?.status().as_u16())
    }
}
