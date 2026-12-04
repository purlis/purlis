### Fixed

- **A hibernated chat's branch folder is kept while purlis is still putting its chats back.**
  Before the window had put back the chats from its last session, the Repos view's sweep could
  offer to remove a folder that a hibernated chat stood in, if no claim named that folder. The
  sweep now reads the record of what was open and keeps every folder a chat in it stands in. A
  record it cannot read keeps every folder until the chats are back (#8974).
