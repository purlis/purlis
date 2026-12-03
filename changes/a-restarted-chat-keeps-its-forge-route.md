### Fixed

- **A chat restarted after purlis restarts gets its forge route back.** purlis put a running chat
  back and restarted it so its `gh` and `git push` could reach the forge again. When that
  route could not be made, for example because many chats restarted at once, the chat was
  started with no forge access and stayed that way. Now purlis tries once more. If the route
  still cannot be made, the chat keeps running as it was and says why it was not restarted. A
  restart for anything else, such as one you ask for, a grant taken back or an account signed
  out, still happens at once, without a route if none can be made.
