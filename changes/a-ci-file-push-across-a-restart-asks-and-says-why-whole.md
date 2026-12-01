### Fixed

- **A push that changes CI files is asked even before you allow CI files.** It used to be refused
  outright, with nothing shown in the window, when the sign-in that allows CI files was missing
  or the keychain could not be read just after a restart. Now the Ask waits in Asks with
  **Allow CI files** on it, and nothing is pushed until that sign-in is made and you press. A
  keychain that does not answer is said as that, never as a sign-in you have not made. When
  purlis restarts while such Asks wait, each chat that asked is told its Ask was lost and to push
  again. A refusal too long for git's `[remote rejected]` line is printed whole above it, as a
  `remote:` line.
