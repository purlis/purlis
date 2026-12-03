### Fixed

- **A chat's first finished turn shows in Updates › Mine even when its read came early.** A chat
  seen working before the window first read its finishes is now asked again a moment later, as
  every other chat is. A chat waiting on you mid-turn is read at most twice more, however close
  together other chats end, and a chat starting is read for nothing more (#8092).
