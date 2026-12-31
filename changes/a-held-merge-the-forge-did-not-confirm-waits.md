### Fixed

- **A held merge whose outcome the forge didn't confirm is no longer put away as a conflict.**
  When the forge gave no answer, failed on its own side, or answered without naming a merge or a
  queue entry, the Ask could be put away saying nothing was done, though the request might have
  merged or been queued. Now the Ask waits, and the press says the forge didn't say whether it
  was done, so you check the request on the forge before pressing again. A GitLab merge request
  GitLab is merging (`locked`) is never read as conflicting.
- **One press of a held merge is answered once in its Chat log.** Opening View changes or
  asking again while the press was at the forge could retire the Ask as well, so the Chat log and
  the chat were told twice. Such a re-read now says the press is still running, and the press
  alone answers the Ask.

### Changed

- **A chat whose held merge you put in a merge queue is told its place there**, where the forge
  names it: GitHub does, GitLab's merge train does not.
