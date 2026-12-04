### Security

- **purlis records a project's repository only once no chat can write it.** A chat's sandbox
  keeps it from writing the project's repository only where that repository was there when the
  chat started. Publish now makes the repository's folder first, restarts each chat of the
  project that started before it (at its next pause), and fills and records the repository only
  once every chat holds it; a chat that does not come back within two minutes stops Publish,
  which takes the folder away again and names the chat. Record this repository is refused while
  such a chat runs: its notice offers Restart chats first. A chat whose start began before the
  repository appeared is refused and started again with it held.
- **Publish makes a repository only of the empty folder it made.** It checks that nothing was
  put in that folder before git fills it, that the repository's config holds exactly what
  `git init` writes, and that the config is unchanged right before the commit and the push. A
  failed or refused start takes the folder away again, so Retry works.
- **A project inside a repository purlis did not record says so.** Where a .git stands between
  the project's folder and the repository it is in, or that repository is not one purlis
  recorded, the project's notice says why it runs as strict and what to do.
