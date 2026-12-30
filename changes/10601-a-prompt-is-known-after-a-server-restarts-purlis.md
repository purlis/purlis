### Fixed

- **A chat on your server takes messages from your phone after purlis was started again there**, for
  an update for example, if its prompt is known to be empty (#10601). You had to send it a line
  yourself first, and in Claude Code and Codex chats even that did not help. A sandboxed chat takes
  them once a turn of its own has ended after the restart. A key typed in the moment
  purlis stops is refused, and you are told that it was not typed.
