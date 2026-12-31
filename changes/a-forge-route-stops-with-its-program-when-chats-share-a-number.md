### Fixed

- **A chat's forge route stops with its program even when another opening chat has the same
  session number.** Two chats, such as one in each of two projects, can be given the same number
  while they open. If a program with that number ended before both had opened, purlis stopped the
  route of only the first to finish opening, which could be the wrong one. It now stops the route
  of every chat that was given the number by then (#10376).
