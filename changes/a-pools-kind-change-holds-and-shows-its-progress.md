### Fixed

- **A pool changed to build code runs its chats on the image that builds code.** Changing what a
  pool runs could take minutes with nothing said, and an Update runner pressed meanwhile put the
  pool back on the image with no build tools, while Settings › Pools still showed *Runs chats and
  builds code*. Now the pool's row says where the change has got to (getting the image, making the
  runner, then done or why not), also after Settings is closed and opened again. Update runner and
  a second change wait until it ends, and an update keeps what the pool runs. A pool left on the
  wrong image is moved to its own at the next look for updates (#10241).
