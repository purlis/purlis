### Fixed

- **The app's log says when a sandboxed chat says it read a vault itself.** When the app was
  running but had not yet set up what takes a chat's `purlis secret exec`, the chat read the vault
  in its own process, where its sandbox can deny the vault's storage, and the app's log had no line
  for it. The chat now tells the app, which logs it as the chat's claim: the chat, the vault, those
  of the key names the vault holds (with a count of any others, never named) and whether the
  chat's persona may use that vault. An app older than this refuses the line, and when no app is
  running there is still no line; #9961 follows that (#9897).
