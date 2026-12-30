### Added

- **A pool makes room before it takes your code or starts a chat.** When its disk is almost full, or
  the code would not fit, its runner first clears the build outputs of ended and unused chats, and
  the start says *Making room on* the pool. Your branches, changes, conversations and sign-ins stay.
  If there is still no room, the start stops before anything is sent, and one Notice says how much is
  free and what holds the rest, with **Open pool** (#10752). The pool's runner must be on this
  version.
