### Added

- **A project's home starts chats on a profile with a key.** Where `purlis serve` is the home of a
  project, a chat started there gets its profile's API key or cloud credentials from that machine's
  own vaults, with no window open. If the key can't be read, the chat isn't started, and purlis says
  which profile and key it was. A server with no desktop session has no keyring to read yet
  (part of #10618).

### Fixed

- **A chat's number is not used again after a home restarts.** `purlis serve` now keeps the last
  number it gave, so a chat you closed and a new one never share a number (part of #10618).
