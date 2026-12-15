### Security

- **No chat reaches the folder a runner keeps code in on its way into a project.** A runner's
  `code-store` folder, in purlis's data home, which will hold what an interrupted send brought
  and what a forge fetch downloads, is denied to every chat, reading and writing, from before the
  folder exists. It counts as purlis's own, so a runner that kept something there can still go
  (#9354).
