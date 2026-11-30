### Fixed

- **A chat pushes on after you approve its CI-file push.** Your press publishes the push as one
  commit on the branch's base with the tip's files, which the chat's clone never had, so its next
  push was refused, and so was an update of its pull request by the chat that dispatched it: only
  a force push from your own terminal got out. After the press, purlis now checks that the
  published commit has exactly the files you approved, on the tip's history, then records it as
  the chat's own tip and moves the chat's branch to it, keeping its working tree. Where the files
  differ, or the chat committed again since it asked, nothing is moved and the press says why
  (#8273, #8305, #8306, #8309).
