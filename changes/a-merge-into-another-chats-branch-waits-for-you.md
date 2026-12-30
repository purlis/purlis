### Changed

- **With `guards.merge` at `log` or `off`, a chat's merge into a branch another chat pushed now waits
  for you**, and says which chat owns that base branch, whoever vouched for the head. Until now it
  went through, so a chat could change a branch another one was working on. A merge into the default
  branch or any other protected branch follows the rules it did. This applies to chats already running
  from their next merge (#10663).
