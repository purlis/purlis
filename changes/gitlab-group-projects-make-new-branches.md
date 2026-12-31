### Fixed

- **A chat in a GitLab project inside a group can make a new branch again.** Before it pushes a
  branch no rule of the project's covers, purlis now reads the protected branch rules of the
  project's group and of each group above it, and lets the push through where none of them
  covers the name, as it does in a project of your own and on GitHub. A name a group rule covers
  is refused as protected. Where GitLab does not show a group's rules to your sign-in (a tier or
  an edition without them, or a role below the one they need), a new branch name is still
  refused (#10084).

### Security

- **A GitLab branch vouches for the pipeline file only where developers can neither push to it
  nor merge into it.** The pipeline-file hold now also requires the branch's own developer push
  and merge flags, so a branch whose flags say developers may push or merge no longer vouches.
  Whether GitLab works these flags out from a group's rules too is unconfirmed (#8842): the
  hold's own read of every group's rules is what keeps a group rule from vouching (#10084).

### Changed

- **After this upgrade, each GitLab repo with a `*` protected tag rule reads "not locked" once.**
  The lock now names tags with a `/` in their name as a gap, because purlis has not seen GitLab
  confirm that `*` covers them. Accept the gap in the repo's lock to read it locked again
  (#10046, #10084).
