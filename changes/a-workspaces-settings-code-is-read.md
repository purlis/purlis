### Changed

- **A workspace's `settings.code` is read, and is no longer one line saying it is not.** Its
  `from_forge: false` will keep the workspace's code on the link once purlis can fetch history
  from the forge. A key in it that this purlis does not know is a line for that key alone, and a
  save keeps it. Every code send still goes over the link (#9361).
