### Fixed

- **`purlis doctor --fix persona-agents` no longer moves a child persona's chats.** It rewrote
  a persona's `model:` to `profile:` even where a persona that `extends:` it names its own
  `model:`, which the child then lost to the inherited `profile:` line. It now leaves the
  parent's line, and says which child holds it, until that child names its profile (#9731).
