### Security

- **Chats restart when purlis records a project's repository.** A chat's sandbox keeps it from
  writing the project's repository only where that repository was there when the chat started.
  When Publish makes the project's folder a repository or takes that back, or you press Record
  this repository, every chat of the project running then restarts on its conversation, as it
  does after a sandbox Allow, and the project runs as strict, with a notice, until each of them
  has restarted.
- **Publish makes a repository only of the empty folder it made.** It checks that nothing was
  put in that folder before git fills it, and that the repository's config holds no setting that
  sends git to another work tree, hooks folder or config file. A failed or refused start takes
  the folder away again, so Retry works.
- **A project inside a repository purlis did not record says so.** Where a .git stands between
  the project's folder and the repository it is in, or that repository is not one purlis
  recorded, the project's notice says why it runs as strict and what to do.
