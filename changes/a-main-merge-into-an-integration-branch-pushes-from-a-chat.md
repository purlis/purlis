### Fixed

- **A chat can push a merge of `main` into a protected integration branch** such as
  `m75-policy`, so the person no longer pushes it by hand. The CI-file hold no longer counts a
  workflow the merge carries unchanged from `main`, or from one branch the forge protects that it
  merged, as that branch is on the forge now. A workflow the merge changes itself, one taken from a
  branch the forge does not protect, or workflows mixed from two branches are still held (#8588,
  #8715).
