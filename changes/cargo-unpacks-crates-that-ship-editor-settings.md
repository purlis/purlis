### Fixed

- **A sandboxed chat on a runner builds Rust again when a crate ships a `.vscode` folder.** The
  chat's sandbox refused that name everywhere, so cargo could not unpack crates such as `bit-vec`
  and every build stopped with "Permission denied". Such names are now written where cargo unpacks
  crates and git dependencies in the project's own cache, for every chat purlis wraps itself (each
  chat on a runner, and Codex and opencode). They are still refused in your project and its branch
  folders (#10320).
