### Changed

- **What a paired device may read of a chat now goes by whose words the chat was given.** purlis keeps, by
  ids alone, which chats each chat's values reached. As those values make room for others, a paired device
  reads nothing of those chats, for as long as they can be brought back. For values from before a restart that
  is fewer chats than until now, as every chat from before counted. For values since the start it is more, as
  none did. A chat that is open is the last to be affected.
- **On Linux and Windows, restarting purlis now keeps some chats from a paired device**: those that had a value
  told to them, and those that were given their words. So a chat that hands out tasks is kept from it too once
  such a task has reported to it, and so is each task it briefs later. purlis does not keep over a restart there
  what it masks, so it can no longer mask such a value. On macOS it does, and a restart changes nothing.
