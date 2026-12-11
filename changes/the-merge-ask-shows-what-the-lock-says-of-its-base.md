### Changed

- **A merge ask now says a ruleset protects its base only where the repo's lock covers that
  branch.** The ask and the lock are read from the same answer, so the two never disagree. That
  answer is an active ruleset that restricts updates and deletions (and, for a base other than
  the default branch, creations too), or a GitLab protected branch.
  A branch gated only by review or check rules, or only by classic branch protection, now shows
  as unprotected. Where the lock cannot be read, for example because your sign-in is not shown a
  ruleset's bypass list, the ask says so and does not guess.
