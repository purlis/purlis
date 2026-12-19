### Changed

- **A chat starts on a remote pool sooner in a big repository.** The first send of a clone to a
  runner carries the branch's tip and its files, not the whole history, and a runner that fetches
  from the forge brings only the tip the first time too. The runner holds that code as a shallow
  clone, and its commits still come home. A send cut off partway still resumes from its last
  byte. A runner on an older build is sent the whole history, as before.

### Fixed

- **The log says why a commit made on a remote runner did not come home.** Each fetch back that
  is skipped or brings nothing now logs its reason, and each one that brings commits says which
  clone they reached.
