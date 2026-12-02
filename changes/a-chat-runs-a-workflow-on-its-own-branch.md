### Changed

- **A chat can run a workflow you list, on its own branch.** GitHub's workflow dispatch
  (`gh workflow run stories.yml --ref BRANCH`) is carried from a chat only for a workflow named in
  your project's settings (`[workflow_dispatch]`, by file name, per repo), and only on a branch
  the chat pushed, at the tip it pushed, or one you pushed for it from its own branch folder.
  Nothing is listed by default, a workflow added to the list waits for your Accept in the
  window, and one you drop is refused at once, in chats already running too. List only workflows
  that already run on pull requests or pushes: a dispatched workflow runs the branch's code with
  that workflow's secrets and permissions. A workflow not on the list, one named by its number,
  the default branch, a protected branch, a fork's, a tag or a commit are still refused, and the
  refusal says which. Changing a workflow file still needs you, and GitLab's pipeline trigger is
  not carried (#8381).
