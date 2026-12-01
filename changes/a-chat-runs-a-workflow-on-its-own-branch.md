### Changed

- **A chat can run an existing workflow on its own branch.** GitHub's workflow dispatch
  (`gh workflow run WORKFLOW --ref BRANCH`) is carried from a chat when the branch is one the chat
  pushed, at the tip it pushed, or one you pushed for it from its own branch folder. On the
  default branch, a protected branch, a fork's, a tag or a commit, it's still refused, and the
  refusal says which. Changing a workflow file still needs you, and GitLab's pipeline trigger is
  not carried (#8381).
