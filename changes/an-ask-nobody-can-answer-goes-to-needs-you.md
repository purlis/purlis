### Changed

- **A merge asked for by a chat nobody is at goes to needs-you.** A task's or runner's merge
  is no longer held in Asks for a person who isn't watching. The chat is refused at once, and
  the request waits in needs-you as one item per rule, request and workspace. Deny or dismiss it
  with `purlis inbox`. When the person answers, the chat is told at its next turn. The
  cool-off after repeated Don't allows, and the needs-you caps, now follow the project's
  `asks.cool-off-*` and `asks.needs-you-*` limits.
