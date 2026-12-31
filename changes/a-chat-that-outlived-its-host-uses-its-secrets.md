### Fixed

- **A chat that outlived a restart of its session host can use `purlis secret exec` again**, with
  the tools and limits it was started with. Where purlis can't restore all of them, it still asks
  you to restart the chat (#10464).
