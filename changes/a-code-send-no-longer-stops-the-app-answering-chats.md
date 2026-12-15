### Fixed

- **A large code send to a runner no longer stops purlis answering chats.** While the window sent
  a project's code to a runner, a chat's `purlis dispatch`, `dispatch_close`, `worktree_remove` and
  list calls waited for the whole send and failed with "the purlis app did not answer within 30
  seconds". The send now takes turns with other sends only, and everything else is answered as it
  is when nothing is sent (#9612).
