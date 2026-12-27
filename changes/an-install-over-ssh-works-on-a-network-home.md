### Fixed

- **Installing purlis over SSH no longer depends on a network drive's file locks.** On a machine whose
  home folder is on one (NFS), the install could be refused when it came to put purlis's plugin
  there (#10496).
