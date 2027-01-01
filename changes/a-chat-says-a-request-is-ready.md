### Added

- **A chat can say that a pull request or merge request is ready, or not ready, at the commit it
  looked at.** It calls the new `vouch` tool. purlis records what it said only for the request's
  head as it is now, and only from a chat above the one that pushed it or in another lineage. A
  chat that may not vouch is told why, and who can. Each vouch is posted on the request as a new
  comment that names the chat, the commit and what it said. A summary that holds a secret, a private
  path, a line break or a bot's command is refused. Nothing is merged, and purlis never reads the
  comment back (#10645, #10648).
