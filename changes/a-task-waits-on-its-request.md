### Added

- **A task waits on the request it opened.** A task that reports `done` while its pull or merge
  request is open no longer ends there. It sleeps, and `dispatch_tell` from the chat that asked, or
  from an open chat above it, wakes it as the same chat to fix the request, as often as needed. It
  ends once the request merges or closes, and the chat that asked is told. It waits through a
  restart of purlis. At most 16 tasks of one lineage wait at once. A task on a runner, or on a
  harness other than Claude Code, still ends at its report, and the chat that asked is told to send a
  fix as a new task on its branch. So does a task that reported it was blocked and that you then took
  over, by typing in it or resuming it: it stays open as your chat.
- **A task that waits on its request says so.** It has Waiting's mark in the Chats list, and its card
  reads "waiting on request 12". It stays out of "Finished" until the request ends. Its report is in
  the Inbox as soon as it is sent. Closing the task says who can still merge the request. Closing the
  chat that asked for it, or the project, says how many such tasks close too.
