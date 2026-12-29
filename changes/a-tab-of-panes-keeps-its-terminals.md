### Fixed

- **Coming back to a tab of several panes starts none of its chats' terminals again.** Going to
  another tab and back used to start each pane's terminal again and send its history again. The
  tab you just left now keeps all its panes' terminals, however many it has, and shows them as
  they are now. A pane you close lets go of its terminal at once (#8820).
