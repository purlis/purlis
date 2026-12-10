### Security

- **A chat can't change the base of a pull or merge request while a merge ask waits on it.**
  The forge route refuses the edit on GitHub and GitLab, by REST and GraphQL, and tells the chat
  why: you withdraw the ask with Don't merge first, or the chat asks again once it's settled.
  Your Merge press also reads the base again just before it merges, and merges nothing if it
  moved. If a request still merges into another base than the one you were asked about, purlis
  tells you where it merged. A request whose base changed no longer shows its head as viewed.
