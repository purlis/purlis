### Fixed

- **The app's log says when a sandboxed chat reads a vault itself.** When no app answered a
  chat's `purlis secret exec` or `purlis secret list`, the chat read the vault in its own process,
  where its sandbox can deny the vault's storage, and the app's log had no line for it. The chat
  now tells the app, which logs the chat, the vault and the key names, never a value (#9897).
