### Fixed

- **A chat on your server takes messages from your phone after systemd restarted the same version of
  purlis there**, if its prompt is known to be empty (#10601). You had to send it a line
  yourself first, and in Claude Code and Codex chats even that did not help. A sandboxed chat takes
  them once a turn of its own has ended, or its session has started anew, after the restart. An
  update is no such restart: the new version starts beside the old one and takes over none of its
  chats. A key typed in the moment purlis stops is refused, and you are told that it was not typed.
- **A paste that has begun counts as words in the prompt until it has ended** (#10601).
