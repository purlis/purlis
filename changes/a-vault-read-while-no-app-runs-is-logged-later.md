### Security

- **A vault read a sandboxed chat makes while the app is closed now reaches the app's log.** A
  sandboxed chat whose `purlis secret exec` no app took reads the vault in its own process. When
  no app was running, nothing was logged. The chat now keeps that line in a folder of its own, and
  the app writes it in its log when it next opens the project or hears from the chat. The line is
  worded as what the chat reported. It names the vault and only the key names the vault holds, never
  a value. For a vault the chat's persona may not use, or one such as 1Password, whose names only
  its own program lists, it says how many keys were read. The chat's sandbox opens that one folder
  and nothing else: a chat cannot list, read or write another chat's folder, and `purlis` keeps at
  most 32 such lines for each chat. A chat in Claude Code's own sandbox keeps a line only on Claude
  Code 2.1.357, the one purlis was tested on, and not where its project gives it so many sandbox
  rules that its commands might not start, which `purlis doctor` says (#9961).
