### Fixed

- **A window showing another project can't change this project's vaults.** Making or deleting a
  vault, changing, renaming, deleting or marking a secret, and changing how a vault signs in are
  refused unless the window shows the project or is one of its tab windows, as adding a secret
  is. A vault is no longer made over a session link either (#10329).
