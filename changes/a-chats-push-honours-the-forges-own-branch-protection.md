### Security

- **A chat no longer pushes to a branch the forge itself protects.** Before a chat's push makes or
  moves a branch, its forge route now asks GitHub (rulesets and branch protection) or GitLab
  (protected branches) whether a rule covers it, and refuses the push if one does, as it already
  did for the branches purlis protects. If the rules can't be read, the push is refused too, and
  the chat is told to try again or ask you to push. GitLab shows its rules only to a Maintainer,
  so under a sign-in below that a chat pushes to branches that exist and aren't protected, but
  makes no new one: make the branch yourself and let the chat push it, or sign in as a
  Maintainer.
