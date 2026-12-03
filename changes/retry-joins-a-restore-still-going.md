### Fixed

- **Retry on a project still restoring its chats says how far the restore has got.** A press
  used to do nothing visible and put the row back to "Loading…". It now joins the restore,
  keeps its "Still loading…" time, and says, for example, "Still restoring: 3 of 12 chats back".
  A Retry after a restore that came back short starts the missing chats through the same gate
  as a launch, a few at a time with every other project's (#8409).
