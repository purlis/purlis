### Fixed

- **A Linux machine that runs chats without Docker now runs Claude Code chats.** It refused each
  one, because purlis's plugin was not installed there. Each version of purlis now brings its own,
  verified with it (#10416).
- **A pool stops saying that sandbox rules are off once its machine's kernel is updated.** It went
  on saying so until purlis itself was next updated there (#10424).
- **A sign-in or a link to another machine no longer keeps chats without the sandbox from
  starting.** One started at the same moment as a git could hold that git's lock until it ended
  (#10445).
