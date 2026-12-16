### Added

- **A pool's new runner starts with the old one's code.** After an update, as the old runner is
  removed, the branches of your workspaces' repositories are copied to the new one on the Docker
  host, so the next chat sends only what changed. Where the old runner could not be asked what it
  holds, the first chat on the new one says its code is sent whole this time (#9359).
