### Fixed

- **A chat with no forge access says why, and what fixes it.** A chat started without a route to
  the forge used to get `gh`'s own advice to log in, which a chat can never do. Its `gh` now says
  what is missing (no sign-in, clones not trusted, or clones not confirmed), what to do (sign in
  under Settings › You › Accounts, or press Trust these clones in Asks), and that the chat then
  has to start again. A refused push or update in such a chat names the same cause. Trust these
  clones now says that chats already running get GitHub access only once they start again.
