### Fixed

- **A chat can push a merge of `main` into an integration branch** such as `m75-policy`, so the
  person no longer pushes it by hand. The CI-file hold no longer counts a workflow the merge
  carries unchanged from `main`, or from one branch it merged whose rules stop a direct push, as
  that branch is on the forge now. On GitHub those are rulesets that require a pull request (or
  restrict updates) **and** restrict creations, or classic protection that restricts who can push
  **and** blocks creations; on GitLab a rule of the branch's own name letting only maintainers or
  no one push and merge (and unprotect, where the plan has it), and no wildcard rule that also
  matches it. Set them on each integration branch,
  such as `m75-policy` and `phase-1-proven`. Rules that require pull requests but let the branch
  be created vouch for nothing, a `~ALL` or `release/*` pattern's included, and so does protection
  against deletion alone. A workflow the merge changes itself, or workflows mixed
  from two branches, are still held (#8588, #8715, #8728, #8737).
