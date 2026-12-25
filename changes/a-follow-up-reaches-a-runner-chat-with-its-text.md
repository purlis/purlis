### Fixed

- **A follow-up sent to a chat on a pool's runner arrives with its text.** The text of a
  `dispatch_tell` waited on your machine, where the runner's chat could not read it, so the chat
  was told only that a message had come. So did an answer sent after the chat had stopped waiting on
  its question. The chat now asks purlis for the text as its turn begins, and `dispatch_tell` and
  `dispatch_answer` say so when purlis can't tell that the text will arrive. New chats on a
  pool get this once you press **Update runner** on its page. Chats already running stay on the old
  runner, without it (#9718).
