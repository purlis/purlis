### Changed

- **Fewer words are taken for secrets.** A link to a page whose name is `sk-` and words, a private
  key's header quoted in a document, a plain word or a colour after `token` or `secret`, and a
  placeholder such as `UNVERIFIED` no longer stop a save, a commit, a push, a handoff or a session
  record. Real keys are found as before, and a plain word after `password` still is (#10574).
- **An allowlist entry for a private key names that key.** In `.purlis-scan-allow.toml`, a
  private key's fingerprint is now made from the key itself, not from its header line, so one
  entry never lets another key through. An entry made from the header line no longer matches
  (#10574).
