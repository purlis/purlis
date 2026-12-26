### Fixed

- **A branch on a runner no longer loses its history after a refused send of code.** What a refused
  send left on the runner could be taken for a commit with its history there, and the branch sent
  next was joined to it. `git log` on the runner then failed. Such a commit now stays recorded as
  the end of what the runner holds, and no branch is moved onto one (#10463).
- **A chat waiting to send a branch to a runner stops with the send it waits on, where that send
  runs out of the pool's Longest code send.** Before, it could begin the same code again and run out
  the same way. Chats that can go on from what that send left still do (#10463, #10440).
