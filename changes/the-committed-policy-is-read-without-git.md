### Changed

- **The project's committed policy is read without starting git.** The app reads the project's
  `HEAD` and the manifest committed there itself, so working out the sandbox levels a person may
  pick, and every other read of the policy in force, starts no program in a repository it can
  read that way (#8068). Where it cannot (a repository another user owns, a `.git` link purlis
  does not follow, a repository configuration it reads strictly and cannot take, a repository
  extension it does not know, a folder whose path below the repository's top is not plain
  ASCII or that is inside the git directory, a commit or file it cannot read), it asks git as
  before, and a `HEAD` git cannot read is still enforced in full.
