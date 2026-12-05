### Fixed

- **A held merge whose pull request was closed without merging no longer counts against its
  chat.** A chat may have three merges waiting on you. The watch now puts away an ask whose
  request was closed, as it already did for one merged or queued another way, and the chat's
  Chat log says why. The chat's next merge is asked instead of refused. Works on GitHub and
  GitLab (#8659).
