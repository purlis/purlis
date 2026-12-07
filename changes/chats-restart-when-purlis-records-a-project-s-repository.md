### Security

- **No chat can write a project's repository, even one made after the chat started.** Every
  sandboxed chat is kept from the `.git` at the project's folder whether or not it was there
  when the chat started, so the repository Publish makes, or one you make yourself, is never
  one a chat wrote. Record this repository and Publish are refused while a chat kept running
  from before the window opened runs, naming it; its notice offers Restart chats. A program a
  chat left running keeps its sandbox, and restarting purlis does not end it: if one may be,
  end it yourself, or log out or restart the computer, before you publish.
  Record this repository refuses a `.git` that is a file or a link, and its notice says so
  in place of offering the press.
- **A chat can no longer `git init` at the project's folder.** Making a `.git` there, in any
  spelling on macOS, or renaming a folder onto it, is refused, as is writing in one made later
  from outside the chat. A command purlis runs for a chat with a vault's secret is held the same
  way.
- **A `.git` at the project's folder that is a link has what it leads to held too.** A chat
  writes neither the link nor the repository it names.
- **Publish makes a repository only of the empty folder it made.** It checks that nothing was
  put in that folder before git fills it, that the repository holds only what `git init`
  writes, its config exactly the keys `git init` writes, and that the config is unchanged right
  before the commit and the push, which names the new repository's address itself. A failed or
  refused Publish takes the folder away again, so Retry works.
- **A project inside a repository purlis did not record says so.** Where a .git stands between
  the project's folder and the repository it is in, or that repository is not one purlis
  recorded, the project's notice says why it runs as strict and what to do.
