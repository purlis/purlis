### Changed

- **Push and Merge say what they wait for.** While a change is pushed, its dialog says whether it
  waits for git or for the forge, by name, and a held merge's buttons say they are checking,
  merging or enqueueing on the forge. A press that takes a second or more is written to the slow
  log with how long each of its steps took (#10977).

### Fixed

- **A change's Push no longer starts git for chats it doesn't push.** It read the clone of every
  open chat linked to an issue, twice, before pushing (#10977).
- **The keyboard stays in the title bar when Save or Update goes.** Once nothing was left to save
  or bring in, the button you pressed went and took the keyboard with it. It now goes to the
  project's saving state beside it (#10977).
