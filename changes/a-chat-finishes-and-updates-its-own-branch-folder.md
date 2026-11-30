### Fixed

- **A sandboxed chat can finish, give up and update its own branch folder.** `purlis worktree
  done` and `abandon` are written by the app for a chat, as `commit` and `push` are, so they no
  longer fail with "could not write the piece log"; only the chat that holds the folder, or any
  chat where none does, can declare it (#8357). A pull request whose branch you pushed from your
  own terminal can be brought up to date by the chat that holds it, where the chat cut it under
  a name no remote had and its folder has exactly the commit the forge has; the
  `worktree_update` tool takes the folder's repo and piece, for a chat that started outside it;
  and a refused `git fetch` or `git merge` there names `purlis worktree update --merge` (#8356).
  A chat's plain `purlis worktree update` of a branch already pushed merges its base in instead
  of rebasing, so its pull request never needs a force-push (#8369).
