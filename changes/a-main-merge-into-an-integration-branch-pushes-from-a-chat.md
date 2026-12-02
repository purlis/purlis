### Fixed

- **A chat can push a merge of `main` into an integration branch** such as `m75-policy`, so the
  person no longer pushes it by hand. The CI-file hold no longer counts a workflow the merge
  carries unchanged from `main`, or from an integration branch it merged as that branch is on
  the forge now. A workflow the merge changes itself is still held (#8588).
