### Added

- **A chat on a machine you reach over SSH runs the tools its project declares.** Where a repository
  has a `mise.toml` or `.tool-versions` and the machine has mise, the first use of a declared tool
  installs that version, and no other tool, inside the chat's sandbox. The project's later chats of
  the same persona reuse it; each persona installs its own, so one never runs what another's chat
  could have changed. A download from a host your project does not allow is asked about as any other:
  a Node install asks for `nodejs.org`. Without mise there, or where an install fails, the chat says
  so and uses the machine's own tools. On a Mac you reach over SSH the tools are not installed,
  and the chat says so. A tool you declare while a chat is open is found once the chat is started
  again. It needs the full sandbox with Package registries on. Rust is left to the machine's own
  rustup, and a tool mise downloads from GitHub cannot be installed in a chat that reaches GitHub
  through your sign-in. A version pinned only in `mise.lock` is not used: pin it in `mise.toml`
  (#10270).

### Security

- **A sandboxed chat can no longer write the files that declare a project's tools**: `mise.toml` and
  mise's other config names, such as `.mise.local.toml`, `mise.production.toml`, `.mise/` and
  `.config/mise/`, and `.tool-versions`, in any folder, on any machine. mise runs what they say, so a
  chat could have changed what another chat, or you, runs next. They are held as `.envrc` is, and in a
  `node_modules` too, so a chat can't install an npm package that ships one (#10270, #10543).
- **On a Mac, a chat in the basic sandbox can no longer write the folder of any project's package
  caches.** It is given none, as on Linux, and purlis now keeps programs there that chats run
  (#10270).
