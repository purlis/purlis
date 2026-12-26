### Fixed

- **A chat is told when you answer its ask to push a branch.** When you pressed **Allow** or **Keep
  blocked** on *Let this chat push it*, the ask left the window but the chat never heard, so it
  went on asking for a press you had already made. It now hears your answer on its next turn, with
  the branch's name and whether it may push again, and a chat that was waiting carries on by itself
  (#10516).
