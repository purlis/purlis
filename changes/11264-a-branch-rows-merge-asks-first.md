### Changed

- **Merge on a branch's row asks first.** The menu, the command palette, the chat's Branch row and
  the head of a focused branch now ask what a task's **Merge…** asks: the branch, where it goes and
  how many commits. It warns when a chat is still open in the branch's folder, says so instead of
  asking when files there aren't committed, and merges nothing if the branch moved after you were
  asked: after that refusal, or a task's, the question shows what would land now and waits for a
  new yes (#11264).
