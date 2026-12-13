### Fixed

- **A request queued again stays protected.** If you queued a request again while purlis was
  reading that it had left its merge queue, purlis no longer lets go of the new entry, so chats
  still can't change its base.
- **A request you queue on the forge right after Don't merge is protected at once.** When a chat
  tries to change its base, purlis now checks the forge immediately instead of waiting up to
  30 seconds for its next look.
- **A dismissed "Merge queue not read" notice comes back when a chat is refused for its
  request**, so Stop waiting, which the chat asks you for, is there to press.
- **"Lock changed" still shows when the request's head moved at the same time.**
