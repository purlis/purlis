### Fixed

- A window that notes many browsers on a runner no longer makes another window's runner browsers
  end after a crash: the desktop's host shares the notes it keeps between windows, and a window
  past its share lets go of its own oldest.
