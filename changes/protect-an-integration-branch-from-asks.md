### Added

- **Protect an integration branch with one press.** When a chat's push of a merge of `main` into
  an integration branch is held because that branch's own CI files count as the push's, its ask
  in Asks offers *Protect this branch*. purlis then makes a GitHub ruleset on that exact branch
  with your own sign-in: a pull request required, creations, deletions and force-pushes
  restricted, and no one allowed past it. The ask goes, nothing is pushed, and the chat is told
  to push again, which now goes through with no ask. Settings › You › Accounts › Protected branches lists the branches you protected,
  and Remove deletes a branch's ruleset. Where GitHub refuses that, the branch stays listed and
  *Forget it here* takes it off the list without touching GitHub. No chat can make, list or
  remove one (#8747).
