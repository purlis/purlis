### Fixed

- **A chat's first start in a branch folder on a remote pool sends that branch's tip alone.** It
  used to send the clone as it is checked out here first, often a `main` left far behind, so the
  runner wrote a second whole tree and took far longer to start (#10018).
