### Fixed

- **A chat on a pool's runner keeps showing its screen after its pool moves to a new runner.** When a
  link was made again after an update, the window could ask the new runner for a chat that runs on
  the old one. Its pane was then empty, saying "this session host holds no program", or the chat
  went quiet with nothing said. The window now keeps links that are still open, and reaches each
  chat on its own runner. Where it can't, the pane names the pool and says the link ended or is
  down (#10915).
- **A follow-up to a task on a pool is no longer listed as delivered while it waits for the link.**
  The list says the link to the pool's runner is down (#10915).
- **`purlis pool status` counts the links your chats run over.** It said "not linked now" for a pool
  with a chat running on it (#10915).
- **A chat whose runner's session host started again without it is told it ended.** It stayed
  "Working" with an empty pane, and follow-ups to it were listed as delivered (#10915).
- **The app's log says when the link to a pool's runner goes down, comes back, or is let go of with
  chats on it.** It said nothing before (#10915).
