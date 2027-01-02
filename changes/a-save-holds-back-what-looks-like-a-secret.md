### Changed

- **A save holds back a file that looks like it holds a secret, and saves the rest.** One flagged
  file no longer stops everyone's work from being saved. The save commits and pushes the others,
  and names each file it held back by path, line and kind. A held file stays as it is on disk, and
  automatic saves go on without it. A secret already in a commit still stops the push, and a save
  whose own message holds a key is refused before anything is staged (#10576).
