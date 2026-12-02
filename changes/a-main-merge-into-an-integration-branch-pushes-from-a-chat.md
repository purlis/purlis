### Fixed

- **A chat can push a merge of `main` into an integration branch** such as `m75-policy`, so the
  person no longer pushes it by hand. The CI-file hold no longer counts a workflow the merge
  carries unchanged from `main`, or from one branch it merged whose rules stop a direct push, as
  that branch is on the forge now. On GitHub that is a ruleset requiring a pull request or
  restricting updates (or classic protection requiring reviews or restricting pushes); on GitLab a
  rule of the branch's own name letting only maintainers or no one push. Set one on each
  integration branch: a branch protected only by a pattern such as `~ALL` or `release/*`, or only
  against deletion, vouches for nothing. A workflow the merge changes itself, or workflows mixed
  from two branches, are still held (#8588, #8715, #8728).
