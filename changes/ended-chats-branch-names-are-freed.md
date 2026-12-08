### Fixed

- A branch name is no longer held for good by a chat that has closed. Once the forge no longer
  lists the branch, as after a merge that deletes it, purlis frees the name and another chat can
  push it. A chat that is still open keeps its names.
