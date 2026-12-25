### Fixed

- **A follow-up sent to a chat on a pool's runner arrives with its text.** The text of a
  `dispatch_tell` waited on your machine, where the runner's chat could not read it, so the chat
  was told only that a message had come. It now asks purlis for the text as its turn begins, and
  `dispatch_tell` says so when purlis can't tell that the text will arrive. A pool's runner gets
  this once you press **Update runner** on its page (#9718).
