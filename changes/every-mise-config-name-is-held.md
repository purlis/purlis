### Changed

- **Package registries now includes `nodejs.org`**, where mise downloads Node, so a chat's first
  install of the Node a project declares no longer asks you (#10543).

### Security

- **A sandboxed chat can no longer write any file or folder that mise reads its settings from**: a
  whole `mise/` folder, `miserc.toml`, `mise-tasks/` and `.mise-tasks/` join the names already held, wherever they are, and no folder
  can be moved into place as one. When a package ships such a file, its install fails in a chat. The
  chat and the notice now say why, and that you can run the install in your own terminal (#10543).
