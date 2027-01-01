### Changed

- **With `guards.merge` at `log` or `off`, a chat now merges without you only a head another chat
  vouched for.** The *ready* must be for that exact commit and the base the request has now, from a
  chat above the one that pushed it or in another lineage, and that chat must still be open.
  Without one the merge is refused, you are not asked, and the chat is told who can vouch. A *not
  ready* refuses it until a new head is pushed. This applies to chats already running from their
  next merge (#10660).
- **A chat you started yourself still asks you to merge its own head when no chat vouched for it**,
  since no chat above it can, and the ask says so (#10661).
