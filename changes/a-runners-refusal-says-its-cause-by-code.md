### Changed

- **A runner and its relay say why a send of code was refused by a code of its own.** A runner
  with no room for the code now says how many bytes it needs and how many are free, and one whose
  copy of the base commit is missing says which commits, where before every such failure, a send
  that came short and one that ran out of time all read as "not started". The desktop's relay
  likewise says apart a runner link that is down and being linked again from one that stopped
  (the runner gone, its machine's host key changed, or its machine refusing). A runner or relay
  says these only to a window that knows them, so an older one reads the same sentences as
  before. What the window does with each cause lands with the retries that follow.
