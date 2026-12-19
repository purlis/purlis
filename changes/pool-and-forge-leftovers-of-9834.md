### Fixed

- **A chat refused for want of a sign-in is told that request's own reason** (#9840): a request
  that names two repos, or two requests at once, no longer pass on another repo's reason or lose
  it to a repo that was served.
- **Forgetting an open project takes away its tools' Allows on pools that hold for this run
  only** (#9840), and re-pointing a project with Locate leaves none under the folder it was at.
- **An Always allow on a pool that was not kept, or holds for this run only, is recorded as such
  however long keeping took** (#9840).
