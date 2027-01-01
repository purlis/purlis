### Changed

- **A repo you added from a folder on your machine before repos became full copies now becomes one
  too.** purlis does it once for each, in the background, while no chat or git works in the repo.
  Your branches, stashes and uncommitted work stay as they are, and the folder it came from is
  only read. It takes the repo's size on disk again, so it waits where that would leave little
  room. A repo is left as it is where purlis is not certain that it added it from that folder,
  where it reads files from another folder through git's `alternates` (keep that folder), or
  where that folder is gone. The event log has one line for each. This is on macOS and Linux.
