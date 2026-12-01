### Fixed

- **A chat whose runner was left behind on another Docker engine says so after a launch.** A plain
  chat put back at a launch with its pool's runner left behind said its conversation went with
  the runner, though it is still in that runner's home volume. Its pane's notice now says
  **Runner left behind** and names that volume, and so does the pane where its terminal would be,
  at that launch and every one after, and a restart asked of it is refused in those words. A chat
  left behind while it was open no longer offers Resume, Restart chat or a move either, since
  nothing here can resume it (#8509).
