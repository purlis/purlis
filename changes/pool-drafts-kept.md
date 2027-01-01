### Changed

- **A pool being set up is kept in a file of its own**, apart from what your pools have proved, so a
  file that can't be read costs that setup alone: Pool setup names it, and you can set up another
  pool. The setup you have under way is moved the first time this version reads it. Go back to an
  older purlis and it shows no setup under way; your pools stay as they are.
  Pool setup's files are denied to chats, reading and writing, as `runners.json` is.
- **An address with a password in it is refused when you type it in pool setup.** Purlis never saves
  a password there, and now it says so at once.
