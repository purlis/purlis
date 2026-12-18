### Changed

- **A persona's action on a workspace can't have a label that starts with "Explain".** It read as
  purlis's own "Explain this repo". An action that has one is left out of the menu, with a
  warning that names its file; give it another label (#9770).

### Fixed

- **The First task tab finds its repo under `repos/`.** It took `repos` for the workspace, so it
  offered no tour of the repo and lost the chats it had started before (#9770).
