### Changed

- **When your disk stays low, purlis clears the caches of projects you have not used for a month.**
  It clears build outputs first. If the disk is still low, the downloaded packages and compiled
  crates of a project go, the longest unused first, until there is room again. A project with a chat
  open keeps its caches, and so does one a chat was started in within the last 30 days. A project
  that lost them downloads and compiles again in its next chat. The same happens on your runners
  (#10751).
- **A project's shared compile cache has a stated size limit** of 10 GiB, for all of its personas
  together (#10751). Each persona has 2 GiB at least, so a project with more than five may
  hold more. It applies where `compile-cache = "sccache"` is on.
