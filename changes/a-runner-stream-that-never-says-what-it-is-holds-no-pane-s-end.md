### Fixed

- **A runner's pane ends on time even when the runner stalls on another pane.** A runner that
  started sending a pane and never said which one it was could keep every other pane from that
  runner from showing it had ended, for 30 seconds each. The desktop now stops waiting for the
  runner to say after 30 seconds, and no other pane waits on it after that (#8539).
