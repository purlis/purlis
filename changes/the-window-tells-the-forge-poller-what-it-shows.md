### Fixed

- **purlis reads your forge again while its window is shown.** The window never said what it
  showed, so the merge watch and the Work view's item cache read nothing at all. They now read
  every five minutes while a project is in front, every fifteen while the window shows anything
  else, and nothing while every window is hidden. Offline, the item cache keeps what it last read
  and when, and `purlis doctor` shows each account's `forge budget` once purlis has polled it.
