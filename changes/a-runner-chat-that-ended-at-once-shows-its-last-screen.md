### Fixed

- **A chat on a runner that ended as its pane opened shows its last screen.** Now and then the
  desktop dropped the view of a program that had already ended on a Docker or cluster runner, and
  its pane waited for a screen that never came; it also could miss that the view had ended
  (#8488).
