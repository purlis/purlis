### Changed

- **A new file over 10 MB is held back, not saved unread.** A save names it with its size and saves
  everything else. A file the project already has still saves when it grows past 10 MB, and is named
  as unread, as before (#10577).
