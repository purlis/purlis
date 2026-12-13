### Fixed

- **A sandboxed chat's compile cache lasts a whole build.** On a busy machine, a chat's
  `cargo build` failed partway through with "Operation not permitted" from sccache. sccache's
  server stops after ten minutes without a new compile, and one long crate is enough to trigger
  that. The next compile then tried to start a server the sandbox refuses. The chat's own server
  now waits two hours before it stops (#9560).
