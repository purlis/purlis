### Added

- **A local log of every forge write.** Each write the window, a `purlis` command, a trigger or a
  chat makes to GitHub or GitLab, refused or not, is listed in `forge-writes.jsonl` in this
  machine's purlis folder: who asked, which repo, what, when, and what came of it, never a body
  or a token. A chat can neither read nor write it. A held act the person pressed (a tag, a
  release, a CI-file push, a fork) and signing setup's key and test commit are listed as the
  window's. purlis's own git pushes and its token and sign-in calls are not listed here: the
  network log lists them.

### Security

- **purlis no longer comments on a public repo on its own.** A comment that nothing at the
  keyboard asked for is refused when the repo is public, and the refusal is logged. This covers
  comments only: a crash report and a plane-save request are not refused.
