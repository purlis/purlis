### Fixed

- **A preference that could not be saved is saved with your next change.** When a write of the
  layout file failed, the change it carried was left out of every later one, so the next launch
  had the old value. It now goes with the next change, and the message in the Inbox stays until it is saved.
  A change that cannot be saved three times in a row is no longer tried with every later one, so
  the rest of your changes are still saved, and the Inbox names the setting purlis stopped trying
  to save.
- **Two windows changing the same preference at once end up the same.** Each used to show what
  the other had chosen, or keep its own. Every window now shows the change that was saved last, also after a retry of its own failed, and
  a text size you are still adjusting is no longer replaced by another window's.
