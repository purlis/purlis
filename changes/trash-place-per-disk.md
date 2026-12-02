### Security

- **No chat reads or writes the trash a removed branch folder waits in.** Each removal gets a
  trash place on its folder's own disk, in the app's state or the project's state folder, which
  purlis makes and checks itself, and every chat's sandbox now denies both by their fixed paths,
  on macOS and on Linux. A branch folder with another disk mounted inside it is kept (A3a,
  #8146).
