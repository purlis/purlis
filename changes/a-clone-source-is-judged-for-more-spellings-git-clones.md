### Fixed

- **More ways of naming a folder to `git clone` are checked as git reads them** (#9161). A
  `file://` URL with a host such as `localhost`, or with `%` escapes, is checked against the
  repository it names, and `-b` with a name that a branch and a tag share is checked against the
  branch. A bare repository holding an empty `.git` folder, a repository beside a bundle file of
  its name, and a `gitdir:` link file are no longer refused as unreadable.
