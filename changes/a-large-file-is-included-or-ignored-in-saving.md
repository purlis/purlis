### Added

- **Include and Ignore on a new file over 10 MB.** Saving shows the file with its size. **Include**
  saves it as it is, unchecked, and is off for a file GitHub would refuse. **Ignore** adds it to the
  project's `.gitignore` and saves that. A chat has no way to press either (#10580).

### Changed

- **Saving says when a held file keeps every save on this machine.** Where an incoming commit
  changes a file that is held back, the title bar says **Saves not shared** and names the file, and
  the file's Notice is red and says what waits. Notices has one entry for it (#10580).
- **Save, then update** is gone from Saving where Save itself brings the incoming commits in: a
  project that pushes, or one with no mode set. **Update** stays for a project with nothing to
  save (#10580).
