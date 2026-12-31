### Added

- **purlis makes room by itself when the disk is almost full.** Below the disk's floor (15 GB on a
  disk of 1 TB, 2 GB on one of 20 GB) it clears the build outputs of branch folders no chat has
  worked in for an hour: first those whose commits reached their base, then the longest unused. It
  stops as soon as there is room again. The folders, their branches and your changes stay, and a chat
  in a cleared folder is told that its next build is a full one (#8207).
