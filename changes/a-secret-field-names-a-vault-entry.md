### Changed

- **A field that needs a secret picks a vault entry.** A private skill source's sign-in and a
  Docker machine's TLS key list your vaults' entries, with *New secret…* last, which keeps a new
  value in a vault and picks it. A pasted secret is refused with a link to the vault (#3186).
