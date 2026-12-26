### Fixed

- **`purlis worktree update` and `push` keep working in a chat that has been open for days.** macOS
  clears temporary files nothing touched for three days, and it took the certificate file the git
  purlis runs for a chat trusts its forge route by, so each run failed with "error setting
  certificate verify locations". purlis now puts the file back before each use, and `forge route`
  in the doctor names a chat whose file it could not put back (#10387).
