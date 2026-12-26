### Added

- **`purlis doctor` names a record of vouches purlis can't read.** It says which file and line,
  and that merges that need a vouch are held. `purlis doctor --fix set-vouches-aside`, or the
  row's Fix button, moves the file aside so chats can vouch again. It drops every recorded vouch,
  so it runs only by name, and never from inside a chat (#10504).
