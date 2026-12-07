### Security

- **A chat opens a pull request only from a branch it owns, and a merge it makes deletes no
  other chat's branch.** Through its forge route, a chat could open a pull request or merge
  request from any branch of its repo, merge it where `guards.merge` lets merges through, let
  the forge delete that branch, and push the name again as its own, dropping the owner's record
  and any fast-forward-only Allow. Now a pull request from a branch the chat did not push, and
  that the person did not let it push, is refused, with the way through the person. A merge the
  route would let through is held for the person instead wherever the forge may delete a head
  that neither the chat nor an ended task it dispatched directly pushed itself: GitHub's "Automatically delete head branches", GitLab's delete
  source branch flags, or a head whose state the forge does not give. GitLab's delete source
  branch flag is taken only on a branch the chat pushed itself (#7848).
