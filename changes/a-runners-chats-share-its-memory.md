### Added

- **Chats on one runner share its memory fairly.** When a runner runs short, purlis ends the
  largest process of the chat furthest over its share, and never touches a chat within its share.
  The chat and its pane both say which process it was, how much it used, the chat's share and what
  the runner has. When the system ends one itself, they say so, and that it is not known whose it
  was (#10429).
