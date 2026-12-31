### Changed

- **Every button in the window shows that its press was taken.** A sandbox block's Allow, a Secret
  ask's Fill, a save, a memory, a vault's token, a discarded change: the button you press turns a
  mark while it works, keeps the keyboard and takes no second press, and only that one does. The
  buttons beside it are off meanwhile. Short buttons such as Save are no wider than their word
  (#10789).

### Fixed

- **A press that never reached purlis says so** in Pool setup, on a repo's locks and in a sandbox
  block's kubectl choice, and can be pressed again, where the button could stay at work for ever
  (#10789).
