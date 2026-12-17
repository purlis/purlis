### Security

- **The guards read a command substitution after an escaped character, and the credential
  guard reads a script handed to a shell** (#9631). A substitution whose word holds an escaped
  character before it is now read as the command it runs, wherever one with none is; and an SSH
  URL, an SSH override, a signing flag or an `ssh` to a forge inside `sh -c`, `eval`, a
  here-string or a substitution in double quotes is refused as it is written plainly.
