### Fixed

- **A login no longer fails because a blank page was still changing.** Before purlis clears a site
  for a login, it holds the browser's other pages still. If the browser engine refused that for a
  moment on a page purlis had just made blank, the login stopped with nothing filled. purlis now
  asks again, and closes a blank page that keeps refusing (#10088).
