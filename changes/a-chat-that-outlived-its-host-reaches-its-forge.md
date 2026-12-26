### Fixed

- **A chat that outlived a restart of its session host reaches GitHub or GitLab again**, through
  the route it had: your desktop's, or the machine's own token for the project. If that route can't
  be opened again, it stays closed until you restart the chat. Once a chat ends, no folder of its
  route is left on the machine (#10465).
