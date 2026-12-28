### Security

- **What a restarted session host reads of its chats cannot have changed meanwhile.** On a Linux
  machine without Docker, what purlis keeps in memory for the next host is sealed as it is written.
  A chat whose kept state is not sealed is ended instead of taken back (#10495).
