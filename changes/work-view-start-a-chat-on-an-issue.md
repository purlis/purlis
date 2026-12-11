### Added

- **Start a chat on an issue from the Work view.** An open issue's row offers **Start a chat on
  this**: pick the persona and harness as for any new chat, and the chat starts in the
  workspace's clone of the issue's repo, on a branch named after the issue (`12-fix-the-login-page`),
  linked to it. Its request, pushed from the window, says `Closes #12`, so merging it closes the
  issue; the Push question names that line before you confirm, and only a chat working in a
  clone of the issue's own repo adds it. Each chat on an item's row now shows what it's doing:
  running, needs you, its pull or merge request open, and CI failing.
