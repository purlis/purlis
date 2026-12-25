### Added

- **A chat on a machine you reach over SSH runs the tools its project declares.** Where a repository
  has a `mise.toml` or `.tool-versions` and the machine has mise, the first use of a declared tool
  installs that version inside the chat's sandbox, and the project's later chats reuse it. A download
  from a host your project does not allow is asked about as any other: a Node install asks for
  `nodejs.org`. Without mise there, the chat says so and uses the machine's own tools. It needs the
  full sandbox with Package registries on (#10270).
