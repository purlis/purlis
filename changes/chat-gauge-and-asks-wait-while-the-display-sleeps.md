### Changed

- **A window you are away from reads less, and comes back sooner.** While the display sleeps or
  the screen is locked, a chat's gauge and the window's asks wait, and are read once when the
  window is drawn again, however busy its chats were meanwhile. The gauge waits while the window
  is hidden too. The Dock badge still updates while the window is hidden (minimised, behind
  another window or on another desktop), since the Dock is in sight then (#8063).
