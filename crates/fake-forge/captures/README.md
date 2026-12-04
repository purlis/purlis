# Captures

What the real forge answered, one file per scenario: `<forge>/<scenario>.json`
(spec-verified-forge §4.1). A capture lands only as a reviewed pull request, written by bless
(`CHARTER_FORGE_BLESS=1`, A7c) from the nightly's transcript.

**Every file here passes the scrubber** (`fake_forge::scrub`, #8836), and the PR test
`no_capture_client_capture_or_contract_recording_holds_a_secret` fails on any that does not:

- A capture holds `captured` (date, host, run id, the forge's API version) and its `steps`, each
  a status, the headers `Content-Type`, `Link`, `Location` and `X-OAuth-Scopes` only, and the
  body's declared projection. Any other field, header or file here is refused.
- The check refuses a token's shape (`ghp_`, `gho_`, `ghu_`, `ghs_`, `ghr_`, `github_pat_`,
  `glpat-` and the others purlis knows), a signed query string (an S3 signature, a `sig` or a
  `token` parameter), a credential header, and an e-mail address that is not a `noreply` one, read as it
  is, URL-decoded, base64-decoded and inside a JSON string. The nightly also refuses its own
  token's value.

A refused capture is scrubbed, never let through: the check is not relaxed to make a file pass.
