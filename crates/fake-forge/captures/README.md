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
  GitLab's `gl…-` prefixes and runner token, and the others purlis knows), a JWT, a signed query
  string or a credential in a query (an S3 signature, a `sig`, `token`, `code`,
  `client_secret`, `password` or `key` parameter), a URL with a password, a credential header,
  any string under a key that names a secret (`…token`, `…secret`, `…password`; as a JSON
  field, at any depth under it as a `value` or `plaintext`, or in text as a JSON, Python or YAML
  key), and an e-mail address that names somebody. It reads each value as it is, URL-decoded,
  unescaped, base64-decoded (wrapped lines joined) and hex-decoded, and inside a JSON string, and
  refuses what is still encoded past four layers. The nightly also refuses its own token's value,
  or any twelve characters of it.

**What the check cannot see.** A private repository's name, a login and an IP address have no
shape to refuse: only a step's projection keeps them out. A step that keeps its whole body (a
raw `gh api` step, a GraphQL answer) carries all of them, so the fixture repositories the
nightly runs against must hold nothing secret, and the reviewer of a capture reads it for them.

Nor does the check look for an e-mail address in a decoding that does not read as text (fewer
than three in four of its characters printable): random bytes, a SHA or a binary file's base64
hold an `@` between letters by chance, so that rule would refuse noise. Such a decoding is held
to every other rule, so an address hidden inside mostly-binary bytes (a binary file that also
holds somebody's address) passes, and the reviewer reads a binary step's capture for it.

A duplicate key is refused only in a document the check parses (a capture's file, or a string
that is JSON as a whole). In text that is not wholly JSON (a log line holding a JSON fragment)
nothing is parsed, so nothing is hidden: every value in it, each copy of a key included, is
read as the text it is.

A refused capture is scrubbed, never let through: the check is not relaxed to make a file pass.
