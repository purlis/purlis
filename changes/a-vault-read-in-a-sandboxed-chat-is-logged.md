### Fixed

- **The app's log says when a sandboxed chat says it read a vault itself.** When the app was
  running but did not take a chat's `purlis secret exec` (an older app, or one still starting),
  the chat read the vault in its own process, where its sandbox can deny the vault's storage, and
  the app's log had no line for it. The chat now tells the app, which logs it as the chat's claim:
  the chat, the vault, the key names (never a value) and whether the chat's persona may use that
  vault. When no app is running there is still no line; #9961 follows that (#9897).
