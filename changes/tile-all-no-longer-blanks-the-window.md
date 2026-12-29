### Fixed

- **Tile all no longer leaves the window blank.** Pressing it over a split tab could take the whole
  window down. So could its Undo, dropping a pane under or beside another, and closing a pane, when
  the change turned a split and moved its sizes at once. Each now draws every pane at its size
  (#10932).
