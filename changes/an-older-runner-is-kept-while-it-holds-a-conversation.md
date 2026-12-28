### Changed

- **An older runner is kept while it holds a chat's conversation.** After a pool moved to a new
  runner, the older one was removed minutes after its last chat ended, and a closed chat's
  conversation went with it. purlis now looks for conversations first and keeps the runner until you
  bring them back or discard them in Devices. Its sign-ins stay with it until then, so a chat on the
  new runner may ask you to sign in (#10737).
