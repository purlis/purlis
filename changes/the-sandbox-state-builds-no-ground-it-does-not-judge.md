### Changed

- **The project's sandbox state reads faster where there is nothing to judge.** Settings' count
  of the folders every chat may write, and the project's own list of what it expects, each built
  everything the sandbox denies a chat (and the folders on your `PATH`) on every read, only to
  judge a folder you let chats write or a socket the project expects against it. Where there is
  none of either, they now build nothing, and the answer is the same; where there is, it is
  judged in full as before (#8323). A chat's start skips the same work where it has no folder to
  judge.
