### Changed

- With `guards.merge` at `log` or `off`, a chat now merges without you only a pull request whose
  head it pushed itself, or a task it dispatched did, and only at the commit the forge has now.
  Until now that held only where the forge deletes the branch once merged. A merge of anyone
  else's head, or of a branch that moved since the push purlis recorded, waits for you, and the
  chat is told why. This applies to chats already running from their next merge (#10651).
- A task you dispatched from a chat's tab is no longer that chat's to merge, or to push to once it
  has ended (#10651).
