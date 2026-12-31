### Fixed

- **A chat can clear its finished tasks while the machine is busy, and after a restart.**
  `purlis dispatch close` read every dispatch the project had kept to clear one task, so on a busy
  machine it failed with "the purlis app did not answer within 30 seconds". It now reads only that
  task's records. A task that finished before purlis restarted can be closed too: the chat's list
  gives the number it had (#10458).
