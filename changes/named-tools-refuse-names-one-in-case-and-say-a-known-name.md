### Security

- **Two tool names of one persona that differ only in case, such as `Curl` and `curl`, are both
  refused.** Their shims would be one file on macOS, so the tool you allowed might not be the one
  that runs. Each refusal names the other tool.
- **A named tool that takes the name of a program purlis knows now says so beside its Allow.**
  For example, `git = { program = "curl", … }` makes every `git` in that persona's chats run curl.
  It stays allowed, since you declared it, and its line still says `git (runs curl)`. A pool's
  Ask for the tool, and its Always allow in Settings, now say this sentence too, as they say the
  sentence about a general-purpose program.
