### Fixed

- **A GitHub failure that quotes another status is read as a failure.** When a proxy or GitHub
  answered an error such as a 502 whose text mentioned a 404 or a 403, purlis could take it as
  "that repo is already deleted", "the GitHub App is not installed there" or "this branch is not
  protected". purlis now reads only the status the answer itself ended with, and a 404 with none
  of GitHub's words is an error too (#10393).
