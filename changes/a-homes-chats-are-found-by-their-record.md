### Fixed

- **A chat a project's home started is found wherever purlis looks a chat up.** Its commits carry its
  trailers, a clone is not moved into `repos/` while it is open in that workspace, and the browser
  answer you gave it is kept, also before a window has opened the project (part of #10618).
