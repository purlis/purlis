### Fixed

- A project that saves through a pull request brings the remote's commits in while chats' session
  records, todos and memories are still unsaved, instead of leaving its request in conflict. Where
  a file you changed is in the way, the Saving view names it and says what to do, and
  `purlis save --pull` says the save brings the commits in. purlis keeps a copy of those files
  while it moves, and gives their lines back if it is stopped part-way.
